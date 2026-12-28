//! Finding the effects and resources in the binders. That takes seconds, because the binders have to be decompressed whole:
//! up to hundreds of MB in Elden Ring.

mod adding;

pub use adding::index_binder;

use super::binders::{classify, read_order, FileKind, SfxReader};
use super::changes::open_doc;
use super::entry::{sorted, BinderRef, FxEntry, LoadState, RecordState, ResourceList};
use super::loading::failure;
use super::resources::{ResourceFiles, StoredResource};
use super::{fxr3_stem, text, FxBank, GameFormat, IndexState, Packed, ResourceIndex, ResourceKind};
use parking_lot::{Condvar, Mutex};
use sb_containers::ReadOptions;
use sb_contract::event::{Cause, DocChanged};
use sb_contract::{AppError, ChangedIds, DocId, ErrorCode, Event, Project, Result, TaskContext, VanillaStatus};
use sb_project::project_model::{
    containers_game, read_options, AliasType, FileEntry, FileKind as ListKind, ProjectModel,
};
use sb_project::vfs::{FileSystem, Text, VfsPath};
use sb_settings::Settings;
use std::collections::{BTreeMap, HashMap};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;

/// How many bytes of binders may be in memory at a time. A single larger one is read alone.
const MEMORY: usize = 768 << 20;

/// Finds the effects of the project and puts them in the bank, which must be [loaded](super::load). Does nothing if they
/// are there already. The progress is in binders. One that can't be read is in the log, and the others are used. If none
/// can be read, the bank keeps the reason in its [`IndexState`]. After a cancellation it is as before the first try.
pub fn index(cx: &TaskContext) -> Result<()> {
    let begin = |project: &mut Project| {
        let bank = project.parts.get_mut::<FxBank>()?;
        if bank.is_indexed() {
            return Ok(None);
        }
        bank.index = IndexState::Unread;
        Ok(Some(bank.format.clone()))
    };
    let Some(format) = cx.edit(begin)? else { return Ok(()) };
    let found = catch_unwind(AssertUnwindSafe(|| cx.read(Source::of)?.index(cx)));
    let error = match &found {
        Ok(Ok(())) => return Ok(()),
        Ok(Err(error)) => error.clone(),
        Err(_) => AppError::internal("The search for effects crashed"),
    };
    if error.code != ErrorCode::Cancelled {
        // The first error counts, not one of a project that was closed meanwhile
        let _ = cx.edit(|project| {
            let bank = project.parts.get_mut::<FxBank>()?;
            if !bank.is_indexed() && Arc::ptr_eq(&bank.format, &format) {
                bank.index = IndexState::Failed(error);
                announce(project, project.next_version(), Vec::new());
            }
            Ok(())
        });
    }
    found.unwrap_or_else(|panic| resume_unwind(panic))
}

/// Tells everyone that effects were found or not. Links to effects ask again after any such event, also without documents.
fn announce(project: &Project, version: u32, docs: Vec<DocId>) {
    let changed = DocChanged { project: project.id, cause: Cause::Replace, version, docs, ids: ChangedIds::All };
    project.emit(Event::DocChanged(changed));
}

/// What reading needs, so that it holds no lock.
struct Source {
    model: ProjectModel,
    format: Arc<GameFormat>,
    options: ReadOptions,
    text: Text,
}

impl Source {
    fn of(project: &Project) -> Result<Self> {
        let bank = project.parts.get::<FxBank>()?;
        let model = project.parts.get::<ProjectModel>()?.clone();
        let game = containers_game(model.descriptor.project_type)?;
        let options = read_options(game, &project.shared.get::<Settings>());
        Ok(Self { model, format: bank.format.clone(), options, text: bank.text.clone() })
    }

    fn index(&self, cx: &TaskContext) -> Result<()> {
        let binders = read_order(self.model.locator.list(ListKind::Effects), self.format.is_ffx());
        let found = self.read_all(&binders, cx)?;
        // Some may be damaged. All of them means something else, such as a library that is missing, and not that the
        // project has no effects
        let failed = found.iter().find_map(|binder| binder.error.clone());
        if let Some(error) = failed.filter(|_| found.iter().all(|binder| !binder.is_open)) {
            return Err(error);
        }
        let found = Found::merge(found, &self.format);
        let count = found.effects.len();
        let mut found = Some(found);
        let is_placed = cx.edit(|project| {
            let bank = project.parts.get::<FxBank>()?;
            // It was loaded again meanwhile, or another task was faster
            if bank.is_indexed() || !Arc::ptr_eq(&bank.format, &self.format) {
                return Ok(false);
            }
            let found = found.take().ok_or_else(|| AppError::internal("Effects were found twice"))?;
            let version = project.next_version();
            place(project, found, &binders)?;
            // With all of them, which nobody can have open yet
            announce(project, version, Vec::new());
            Ok(true)
        })?;
        if is_placed {
            tracing::info!("{}", (self.text)("FX_Data_Indexed", &[&count.to_string(), &binders.len().to_string()]));
        }
        Ok(())
    }

    /// In the order of the binders, whichever is ready first.
    fn read_all(&self, binders: &[FileEntry], cx: &TaskContext) -> Result<Vec<InBinder>> {
        let threads = thread::available_parallelism().map_or(1, usize::from).clamp(1, 8).min(binders.len());
        let gate = Gate::new(MEMORY);
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let run = || -> Result<Vec<(usize, InBinder)>> {
            let mut found = Vec::new();
            while let Some((index, binder)) =
                Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, binders.get(i)?)))
            {
                cx.check()?;
                found.push((index, self.read_or_log(binder, &gate)));
                cx.progress(done.fetch_add(1, Ordering::Relaxed) + 1, binders.len())?;
            }
            Ok(found)
        };
        let mut found = thread::scope(|scope| {
            let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
            let mut found = run();
            for other in others {
                let more = other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                found = found.and_then(|mut found| {
                    found.extend(more?);
                    Ok(found)
                });
            }
            found
        })?;
        found.sort_unstable_by_key(|(index, _)| *index);
        Ok(found.into_iter().map(|(_, found)| found).collect())
    }

    fn read_or_log(&self, binder: &FileEntry, gate: &Gate) -> InBinder {
        self.read(binder, gate).unwrap_or_else(|error| {
            self.log(&binder.path, &error);
            InBinder { error: Some(self.failed(&binder.path, error)), ..InBinder::new(binder.clone()) }
        })
    }

    fn failed(&self, binder: &VfsPath, error: AppError) -> AppError {
        failure((self.text)("FX_Data_Failed_Index_Binder", &[binder.as_str()]), error)
    }

    fn log(&self, binder: &VfsPath, error: &AppError) {
        let message = (self.text)("FX_Data_Failed_Index_Binder", &[binder.as_str()]);
        tracing::error!("{message}: {error} {}", error.details.as_deref().unwrap_or_default());
    }

    fn read(&self, binder: &FileEntry, gate: &Gate) -> Result<InBinder> {
        let files = &self.model.files;
        // Only a binder that the project has can differ from the game's
        let game = match files.project().exists(&binder.path) {
            true => self.read_game_copies(&binder.path, gate),
            false => GameCopies::Same,
        };
        let mut found = InBinder::new(binder.clone());
        // The lists have files that some versions of a game don't
        let Some((data, _pass)) = gate.read(files.fs(), &binder.path)? else { return Ok(found) };
        let reader = SfxReader::open(data, self.format.is_ffx(), &self.options)?;
        found.is_open = true;
        for file in reader.files() {
            let name: Arc<str> = file.name.as_deref().unwrap_or_default().into();
            let mut resource = |kind, key| {
                let leaf = text::fold(text::file_name(&name));
                found
                    .resource_files
                    .entry(leaf)
                    .and_modify(|known| known.digest = None)
                    .or_insert_with(|| StoredResource::new(name.clone(), reader.read(file).ok().as_deref()));
                found.resources.push((kind, key, name.clone()));
            };
            match classify(&name, self.format.extension()) {
                FileKind::EffectTable => found.has_table = true,
                FileKind::ResourceList(stem) => match reader.read(file) {
                    Ok(content) => {
                        let key = text::fold(text::file_name(&name));
                        found
                            .resource_files
                            .entry(key)
                            .and_modify(|known| known.digest = None)
                            .or_insert_with(|| StoredResource::new(name, Some(&content)));
                        found.lists.insert(text::fold(&stem), (*content).into());
                    }
                    Err(error) => self.log(&binder.path, &error.into()),
                },
                FileKind::Texture(key) => resource(ResourceKind::Texture, key),
                FileKind::Model(key) => resource(ResourceKind::Model, key),
                FileKind::Animation(key) => resource(ResourceKind::Animation, key),
                FileKind::Effect(id) => match reader.read(file) {
                    Ok(bytes) => {
                        let content = Packed::new(&bytes);
                        let (vanilla, vanilla_packed) = game.compare(&name, &content);
                        found.effects.push(FoundEffect { id, name, content, vanilla, vanilla_packed });
                    }
                    // The others in the binder may still be good
                    Err(error) => self.log(&binder.path, &error.into()),
                },
                FileKind::Other => {}
            }
        }
        Ok(found)
    }

    fn read_game_copies(&self, path: &VfsPath, gate: &Gate) -> GameCopies {
        let read = || -> Result<HashMap<String, Packed>> {
            let mut copies = HashMap::new();
            let Some((data, _pass)) = gate.read(self.model.files.vanilla(), path)? else { return Ok(copies) };
            let reader = SfxReader::open(data, self.format.is_ffx(), &self.options)?;
            for file in reader.files() {
                let name = file.name.as_deref().unwrap_or_default();
                if text::ends_with(name, self.format.extension()) {
                    copies.insert(text::fold(name), Packed::new(&reader.read(file)?));
                }
            }
            Ok(copies)
        };
        read().map_or_else(
            |error| {
                self.log(path, &error);
                GameCopies::Unknown
            },
            GameCopies::Effects,
        )
    }
}

/// The game's copy of a binder, to compare with.
enum GameCopies {
    /// The project doesn't have the binder, so it is the game's.
    Same,
    /// By their names in upper case.
    Effects(HashMap<String, Packed>),
    /// It can't be read.
    Unknown,
}

impl GameCopies {
    fn compare(&self, name: &str, content: &Packed) -> (VanillaStatus, Option<Packed>) {
        let copies = match self {
            Self::Same => return (VanillaStatus::Unchanged, None),
            Self::Unknown => return (VanillaStatus::NoVanilla, None),
            Self::Effects(copies) => copies,
        };
        match copies.get(&text::fold(name)) {
            None => (VanillaStatus::Added, None),
            Some(copy) if copy == content => (VanillaStatus::Unchanged, None),
            Some(copy) => (VanillaStatus::Modified, Some(copy.clone())),
        }
    }
}

/// What a binder has.
struct InBinder {
    binder: FileEntry,
    effects: Vec<FoundEffect>,
    /// With the name in the index and the full one.
    resources: Vec<(ResourceKind, String, Arc<str>)>,
    resource_files: ResourceFiles,
    /// By the stem of the effect in upper case.
    lists: HashMap<String, Arc<[u8]>>,
    has_table: bool,
    /// It is there and could be read, but for single files.
    is_open: bool,
    /// Why it couldn't be read.
    error: Option<AppError>,
}

struct FoundEffect {
    id: i32,
    name: Arc<str>,
    content: Packed,
    vanilla: VanillaStatus,
    vanilla_packed: Option<Packed>,
}

impl InBinder {
    fn new(binder: FileEntry) -> Self {
        Self {
            binder,
            effects: Vec::new(),
            resources: Vec::new(),
            resource_files: ResourceFiles::new(),
            lists: HashMap::new(),
            has_table: false,
            is_open: false,
            error: None,
        }
    }
}

/// What all binders have together.
#[derive(Default)]
struct Found {
    /// The versions of each effect.
    effects: BTreeMap<i32, Vec<NewVersion>>,
    textures: ResourceIndex,
    models: ResourceIndex,
    animations: ResourceIndex,
    resource_files: HashMap<String, ResourceFiles>,
    table_binders: Vec<FileEntry>,
}

struct NewVersion {
    stem: String,
    binders: Vec<BinderRef>,
    content: Packed,
    vanilla: VanillaStatus,
    vanilla_packed: Option<Packed>,
    resource_list: Option<Arc<[u8]>>,
}

impl Found {
    fn merge(binders: Vec<InBinder>, format: &GameFormat) -> Self {
        let mut found = Self::default();
        // A dictionary entry without a readable binder must not mask its first real index later.
        for InBinder { binder, effects, resources, resource_files, lists, has_table, .. } in
            binders.into_iter().filter(|entry| entry.is_open)
        {
            found.resource_files.insert(binder.path.key().to_owned(), resource_files);
            if has_table {
                found.table_binders.push(binder.clone());
            }
            for (kind, key, name) in resources {
                let index = match kind {
                    ResourceKind::Texture => &mut found.textures,
                    ResourceKind::Model => &mut found.models,
                    ResourceKind::Animation => &mut found.animations,
                };
                index.add(&key, BinderRef { binder: binder.clone(), name });
            }
            for effect in effects {
                let versions = found.effects.entry(effect.id).or_default();
                // The newer games have the same effect under an id everywhere. In the older ones its content tells
                let known = versions.iter_mut().find(|known| !format.is_ffx() || known.content == effect.content);
                let place = BinderRef { binder: binder.clone(), name: effect.name.clone() };
                let version = match known {
                    Some(version) => {
                        version.binders.push(place);
                        version
                    }
                    None => {
                        versions.push(NewVersion::new(effect, place, format));
                        let Some(new) = versions.last_mut() else { continue };
                        new
                    }
                };
                if version.resource_list.is_none() && !format.is_ffx() {
                    version.resource_list = lists.get(&text::fold(&version.stem)).cloned();
                }
            }
        }
        found
    }
}

impl NewVersion {
    fn new(effect: FoundEffect, place: BinderRef, format: &GameFormat) -> Self {
        let stem = if format.is_ffx() { text::file_stem(&effect.name).to_owned() } else { fxr3_stem(effect.id) };
        Self {
            stem,
            binders: vec![place],
            content: effect.content,
            vanilla: effect.vanilla,
            vanilla_packed: effect.vanilla_packed,
            resource_list: None,
        }
    }
}

/// Puts everything in the empty bank.
fn place(project: &mut Project, found: Found, binders: &[FileEntry]) -> Result<()> {
    let aliases = aliases(project)?;
    let mut entries = Vec::new();
    for (effect_id, versions) in found.effects {
        entries.extend(open_versions(project, effect_id, versions, aliases.get(&effect_id))?);
    }
    let bank = project.parts.get_mut::<FxBank>()?;
    for entry in entries {
        bank.insert(entry);
    }
    (bank.textures, bank.models, bank.animations) = (found.textures, found.models, found.animations);
    bank.resource_files = found.resource_files;
    bank.table_binders = found.table_binders;
    bank.expect_records();
    bank.binders = binders.to_vec();
    bank.index = IndexState::Done;
    bank.touch();
    bank.touch_resources();
    Ok(())
}

/// The names of the effects by their ids.
fn aliases(project: &Project) -> Result<HashMap<i32, String>> {
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let named = aliases.list(AliasType::Particles).iter();
    Ok(named.filter_map(|alias| Some((text::parse_int(&alias.id)?, alias.name.clone()))).collect())
}

/// Makes the entries of an effect with their documents.
fn open_versions(
    project: &mut Project,
    effect_id: i32,
    versions: Vec<NewVersion>,
    alias: Option<&String>,
) -> Result<Vec<FxEntry>> {
    let mut entries = Vec::with_capacity(versions.len());
    for version in versions {
        let binder = version.binders.first().map(|place| place.binder.name.as_str()).unwrap_or_default();
        // The name of the main version is that of the file, the others say where they are
        let id = match entries.is_empty() {
            true => open_doc(project, &version.stem)?,
            false => open_doc(project, &format!("{} ({binder})", version.stem))?,
        };
        let places = sorted(version.binders);
        entries.push(FxEntry {
            id,
            effect_id,
            stem: version.stem.into(),
            versions: [].into(),
            binders: places.clone(),
            on_disk: places,
            state: LoadState::Unread,
            packed: Some(version.content),
            revision: 0,
            vanilla: version.vanilla,
            vanilla_packed: version.vanilla_packed,
            resource_list: ResourceList { content: version.resource_list, ..ResourceList::default() },
            is_list_replaced: false,
            removed_lists: Default::default(),
            record: RecordState::default(),
            record_requests: 0,
            has_record: false,
            has_lost_record: false,
            replaces_record: false,
            is_uneven: Arc::default(),
            alias: alias.cloned().unwrap_or_default(),
        });
    }
    let ids: Arc<[_]> = entries.iter().map(|entry| entry.id).collect();
    entries.iter_mut().for_each(|entry| entry.versions = ids.clone());
    Ok(entries)
}

impl FxBank {
    /// Puts a version of an effect that the binders have in the bank.
    fn insert(&mut self, entry: FxEntry) {
        if entry.is_main() {
            // A newly indexed binder can reuse an ID whose last edit was undone.
            self.added_records.remove(&entry.effect_id);
            self.effects.insert(entry.effect_id, entry.id);
        }
        self.entries.insert(entry.id, entry);
    }

    /// After new files were found: with tables, every effect may have a record. Not all do, but looking for one costs
    /// nothing.
    fn expect_records(&mut self) {
        if !self.table_binders.is_empty() {
            let mains: Vec<_> = self.effects.values().copied().collect();
            mains.into_iter().for_each(|main| self.set_has_record(main, true));
        }
    }
}

/// Lets binders into memory only as long as there is room.
struct Gate {
    limit: usize,
    used: Mutex<usize>,
    freed: Condvar,
    /// One thread reads at a time, so that no more than one binder is in memory whose size isn't counted yet.
    reading: Mutex<()>,
}

/// The room for one binder.
struct Pass<'a> {
    gate: &'a Gate,
    size: usize,
}

impl Gate {
    fn new(limit: usize) -> Self {
        Self { limit, used: Mutex::new(0), freed: Condvar::new(), reading: Mutex::new(()) }
    }

    /// None if there is no such file. Nobody may ask for a second binder while having a pass.
    fn read(&self, files: &dyn FileSystem, path: &VfsPath) -> Result<Option<(Vec<u8>, Pass<'_>)>> {
        let _turn = self.reading.lock();
        self.freed.wait_while(&mut self.used.lock(), |used| *used > self.limit);
        let Some(data) = files.try_read(path)? else { return Ok(None) };
        let size = data.len() + unpacked_size(&data);
        let mut used = self.used.lock();
        self.freed.wait_while(&mut used, |used| *used > 0 && used.saturating_add(size) > self.limit);
        *used += size;
        Ok(Some((data.to_vec(), Pass { gate: self, size })))
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        *self.gate.used.lock() -= self.size;
        self.gate.freed.notify_all();
    }
}

/// The size that a DCX says it has without its compression, 0 for other files. A damaged one can say anything, so it counts
/// no more than the bytes that can come of it.
fn unpacked_size(data: &[u8]) -> usize {
    let size = data.get(0x1C..0x20).filter(|_| data.starts_with(b"DCX\0"));
    let size = size.map_or(0, |size| u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize);
    size.min(data.len().saturating_mul(1100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_shared_out() {
        let gate = Gate::new(10);
        let take = |size: usize| {
            let mut used = gate.used.lock();
            gate.freed.wait_while(&mut used, |used| *used > 0 && *used + size > gate.limit);
            *used += size;
            Pass { gate: &gate, size }
        };
        let highest = AtomicUsize::new(0);
        thread::scope(|scope| {
            for size in [3, 25, 7, 4, 10, 1, 12, 6] {
                let (take, highest, gate) = (&take, &highest, &gate);
                scope.spawn(move || {
                    let _pass = take(size);
                    let used = *gate.used.lock();
                    if used > gate.limit {
                        assert_eq!(used, size, "a large one is alone");
                    }
                    highest.fetch_max(used, Ordering::Relaxed);
                });
            }
        });
        assert_eq!((*gate.used.lock(), highest.into_inner()), (0, 25));
    }
}
