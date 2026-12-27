//! Finds textures that were asked for but that no loaded container had: `ResourceFallbacks.cs`, and the rounds of
//! `ResourceManager.cs`. Some games keep the textures of a model in a container that nothing else loads.

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::ProjectType;
use sb_core::app_host::crash::guarded;
use sb_project::locators::{choose_container, relative_path, TextureIndex};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

use super::delivery::Message;
use super::load::{Finisher, Load};
use super::manager::Shared;
use super::pool_state::PoolInner;
use super::progress::Busy;
use super::slot::Slot;
use super::{AccessLevel, Container, Kind, LoadOptions, MissingTextures, Pool};

/// New models can ask for textures while others are looked for. After this many rounds it ends, whatever is still missing.
const ROUNDS: u32 = 4;

/// Someone wants all missing textures to be looked for. Others who want so before it begins share it.
pub(super) struct Request {
    pub load: Load,
    rounds: u32,
    finisher: Finisher,
}

#[derive(Default)]
pub(super) struct Requests {
    /// It begins when nothing is loading: only then is it known what is missing
    pub next: Option<Request>,
    is_closed: bool,
}

/// What was loaded for a pool because of missing textures and hasn't brought them
#[derive(Default)]
pub(super) struct Tried {
    /// Containers that a rule named, each with a texture. Only that texture is loaded from it.
    by_rule: HashSet<(VfsPath, String)>,
    /// Containers of the index, which are loaded in full
    by_index: HashSet<VfsPath>,
}

pub(super) struct ToFind {
    pub request: Request,
    pub busy: Busy,
}

pub(super) struct Found {
    request: Request,
    busy: Busy,
    plans: Vec<Plan>,
}

/// What to load into a pool
pub(super) struct Plan {
    pool: Arc<PoolInner>,
    /// SFX binders, and the textures that theirs replace
    pub better: Vec<(VfsPath, Vec<Arc<Slot>>)>,
    pub by_rule: Vec<(VfsPath, Vec<String>)>,
    pub by_index: Vec<VfsPath>,
    /// TPFs named after the one texture in them
    pub loose: Vec<VfsPath>,
}

impl Requests {
    pub fn ask(&mut self) -> Load {
        if self.is_closed {
            return Load::finished();
        }
        let request = self.next.get_or_insert_with(|| {
            let (load, finisher) = Load::start();
            Request { load, rounds: 0, finisher }
        });
        request.load.clone()
    }

    pub fn close(&mut self) -> Option<Request> {
        self.is_closed = true;
        self.next.take()
    }
}

/// On a thread that reads, because it looks for files
pub(super) fn find(shared: &Shared, ToFind { request, busy }: ToFind) {
    let rules = shared.settings.lock().missing_textures;
    let plan = |pool| guarded(|| Plan::new(&shared.project, rules, pool));
    let pools = if shared.is_closing() { Vec::new() } else { shared.pools() };
    let plans = pools.into_iter().filter_map(plan).filter(|plan| plan.len() > 0).collect();
    shared.deliveries.push(Message::Found(Found { request, busy, plans }));
}

impl Found {
    /// On the delivery thread
    pub fn load(self, shared: &Arc<Shared>) {
        let Self { mut request, busy, plans } = self;
        request.rounds += 1;
        let containers: usize = plans.iter().map(Plan::len).sum();
        let loads: Vec<_> = plans.into_iter().map(|plan| plan.load(shared)).collect();
        // Not before the loads have begun, or the next round could begin first
        drop(busy);
        let shared = shared.clone();
        Load::all(loads).when_finished(move || request.next_round(&shared, containers));
    }
}

impl Request {
    /// Looks again as long as there was something to load. The textures may be there now and in need of others, or another container
    /// is tried.
    fn next_round(self, shared: &Shared, containers: usize) {
        if containers == 0 || self.rounds >= ROUNDS {
            return drop(self.finisher);
        }
        let mut requests = shared.missing.lock();
        if requests.is_closed {
            drop(requests);
            return drop(self.finisher);
        }
        if let Some(other) = &requests.next {
            let other = other.load.clone();
            drop(requests);
            return other.when_finished(move || drop(self.finisher));
        }
        requests.next = Some(self);
        drop(requests);
        shared.deliveries.push(Message::Wake);
    }
}

impl Plan {
    pub fn new(project: &ProjectModel, rules: MissingTextures, pool: Arc<PoolInner>) -> Self {
        let mut plan = Self { pool, better: Vec::new(), by_rule: Vec::new(), by_index: Vec::new(), loose: Vec::new() };
        let slots = plan.pool.clone().slots(Kind::Texture);
        {
            // What has brought its texture may be tried again once the texture is unloaded and another model needs it
            let mut tried = plan.pool.tried.lock();
            let mut pool = plan.pool.state.lock();
            tried.by_rule.retain(|(_, name)| !pool.is_loaded(Kind::Texture, name, AccessLevel::Drawing));
        }
        for slot in slots {
            match slot.is_loaded() {
                true => plan.find_better(project, slot),
                false => plan.find(project, rules, &slot.name),
            }
        }
        plan
    }

    /// How many containers there are to load
    pub fn len(&self) -> usize {
        self.better.len() + self.by_rule.len() + self.by_index.len() + self.loose.len()
    }

    /// The textures of effects, called `s12345` in Demon's Souls and Dark Souls, are drawn from the binders of the effects also
    /// where a model has its own: the game always has those binders loaded, and their copy wins. The one of `c2811` in Dark
    /// Souls Remastered is plain magenta.
    fn find_better(&mut self, project: &ProjectModel, slot: Arc<Slot>) {
        if !has_digits_after(&slot.name, "s", 5) {
            return;
        }
        {
            let mut state = slot.state.lock();
            let Some(loaded) = &mut state.loaded else { return };
            let is_from_effects = matches!(&loaded.source.container, container if is_effect_binder(&container.path()));
            // Once for each time it is loaded
            if is_from_effects || std::mem::replace(&mut loaded.sfx_searched, true) {
                return;
            }
        }
        let Some(index) = TextureIndex::of(project.profile.project_type) else { return };
        let holders = index.find(&slot.name).filter(|holder| is_effect_binder(holder.path.as_str()));
        let holders = holders.filter(|holder| project.files.fs().exists(&holder.path));
        if let Some(best) = holders.min_by_key(|holder| (holder.rank, holder.path.as_str().to_ascii_uppercase())) {
            add(&mut self.better, best.path.clone(), slot);
        }
    }

    fn find(&mut self, project: &ProjectModel, rules: MissingTextures, name: &str) {
        let has_files = [
            // Before the index, which only gets a turn when no rule names a container that is still to be loaded
            self.find_loose(project, rules, name),
            self.find_asset(project, rules, name),
            self.find_character(project, rules, name),
        ];
        if has_files.contains(&true) {
            return;
        }
        let mut tried = self.pool.tried.lock();
        let is_present = |path: &VfsPath| self.is_complete(path) || self.by_index.contains(path);
        let container = choose_container(project, name, is_present, |path| tried.by_index.contains(path));
        if let Some(container) = container {
            tried.by_index.insert(container.clone());
            self.by_index.push(container.clone());
        }
    }

    /// Dark Souls, unpacked, has textures as files: those of maps in one folder and those of characters in theirs
    fn find_loose(&mut self, project: &ProjectModel, rules: MissingTextures, name: &str) -> bool {
        if project.profile.project_type != ProjectType::DS1 {
            return false;
        }
        let map = rules.map_pieces.then(|| format!("map/tx/{name}.tpf"));
        let character = character(name).filter(|_| rules.characters).map(|id| format!("chr/{id}/{name}.tpf"));
        let mut has_file = false;
        for path in [map, character].into_iter().flatten() {
            let Ok(path) = VfsPath::new(&path) else { continue };
            if !self.is_complete(&path) && project.files.fs().exists(&path) {
                has_file = true;
                if !self.loose.contains(&path) {
                    self.loose.push(path);
                }
            }
        }
        has_file
    }

    /// The first ten letters of an asset texture name its container. Many models use textures of other assets.
    fn find_asset(&mut self, project: &ProjectModel, rules: MissingTextures, name: &str) -> bool {
        use ProjectType::{AC6, DB, DB_NT, ER, NR};
        if !rules.objects || !matches!(project.profile.project_type, ER | AC6 | NR | DB_NT | DB) {
            return false;
        }
        let Some((id, _)) = name.split_at_checked(10).filter(|_| name.starts_with("aet")) else { return false };
        self.try_rule(project, &format!("aet/{id}/tex"), name)
    }

    /// A character may use the textures of another one: the model is `c2025` and they are called `c2029`
    fn find_character(&mut self, project: &ProjectModel, rules: MissingTextures, name: &str) -> bool {
        match character(name).filter(|_| rules.characters) {
            Some(id) => self.try_rule(project, &format!("chr/{id}/tex"), name),
            None => false,
        }
    }

    /// Whether there is such a container that could still bring the texture
    fn try_rule(&mut self, project: &ProjectModel, virtual_path: &str, name: &str) -> bool {
        let Some(path) = relative_path(project, virtual_path) else { return false };
        // If it is loaded in full, the texture isn't in it
        if self.is_complete(&path) || !project.files.fs().exists(&path) {
            return false;
        }
        let pair = (path, name.to_owned());
        if self.pool.tried.lock().by_rule.contains(&pair) {
            return false;
        }
        add(&mut self.by_rule, pair.0, pair.1);
        true
    }

    fn is_complete(&self, path: &VfsPath) -> bool {
        self.pool.state.lock().is_complete(&Container::from(path))
    }

    /// From now on what a rule named counts as tried, until it has brought its texture
    pub fn has_begun(&self) {
        let pairs = |(path, names): &(VfsPath, Vec<String>)| {
            names.iter().map(|name| (path.clone(), name.clone())).collect::<Vec<_>>()
        };
        self.pool.tried.lock().by_rule.extend(self.by_rule.iter().flat_map(pairs));
    }

    fn load(self, shared: &Arc<Shared>) -> Load {
        self.has_begun();
        let pool = Pool::new(shared.clone(), self.pool.clone());
        let job = Some(shared.settings.lock().missing_textures_job.clone());
        let options = LoadOptions { kinds: Kind::Texture.into(), job, ..Default::default() };
        let mut loads = Vec::new();
        for (container, slots) in self.better {
            self.pool.release_priority(slots.iter());
            let only = Some(slots.iter().map(|slot| &slot.name).collect());
            loads.push(pool.load_container(container, &LoadOptions { only, reload: true, ..options.clone() }));
        }
        for (container, names) in self.by_rule {
            // These containers have the textures of many models, and often a single one is missing
            let only = Some(names.iter().collect());
            loads.push(pool.load_container(container, &LoadOptions { only, ..options.clone() }));
        }
        let by_index = pool.load_containers(&self.by_index, &options);
        by_index.when_finished(move || {
            // Those that were loaded may be loaded again when their textures have been unloaded
            let mut tried = self.pool.tried.lock();
            let pool = self.pool.state.lock();
            for path in self.by_index.iter().filter(|path| pool.is_complete(&Container::from(*path))) {
                tried.by_index.remove(path);
            }
        });
        loads.push(by_index);
        loads.push(pool.load_containers(self.loose, &options));
        Load::all(loads)
    }
}

fn add<T>(all: &mut Vec<(VfsPath, Vec<T>)>, path: VfsPath, item: T) {
    match all.iter_mut().find(|(known, _)| *known == path) {
        Some((_, items)) => items.push(item),
        None => all.push((path, vec![item])),
    }
}

fn is_effect_binder(path: &str) -> bool {
    path.to_ascii_lowercase().contains(".ffxbnd")
}

/// The `c1234` that a texture's name begins with
pub(super) fn character(name: &str) -> Option<&str> {
    has_digits_after(name, "c", 4).then(|| &name[..5])
}

/// Names are in lower case
fn has_digits_after(name: &str, start: &str, count: usize) -> bool {
    let digits = name.strip_prefix(start).and_then(|rest| rest.as_bytes().get(..count));
    digits.is_some_and(|digits| digits.iter().all(u8::is_ascii_digit))
}
