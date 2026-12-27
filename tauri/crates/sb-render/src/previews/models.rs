use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use sb_contract::Shared;
use sb_core::app_host::crash::guarded;
use sb_project::locators::{asset_map_id, models, ResourceDescriptor};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;

use super::kept::Kept;
use super::{Picture, Studio, MODEL_ANGLE};
use crate::flver_model::ModelResource;
use crate::mesh_proxies::{HasMeshes, MeshSource};
use crate::resources::{Kind, Load, LoadOptions, OwnedPool, Resources};
use crate::viewport_host::Card;

/// How many pictures are kept
const LIMIT: usize = 1000;
/// How many models are loaded ahead of the one that is drawn
const AHEAD: usize = 12;
/// A model that takes longer than this to load or to draw has no picture
const LONGEST: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelKind {
    Character,
    /// Also the objects of the older games
    Asset,
    MapPiece,
}

/// A model that a browser lists
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PreviewModel {
    /// Such as `c1234`, in any case
    pub id: String,
    pub kind: ModelKind,
    /// Whose piece it is. Empty for the others.
    pub map: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewState {
    /// It is drawn if it is [shown](ModelPreviews::show)
    Pending,
    /// The number is another one when it was drawn again.
    Ready { number: u32, png: Arc<[u8]> },
    /// Why there is none. It isn't tried again until the pictures are [cleared](ModelPreviews::clear).
    Unavailable(Arc<str>),
}

type Taken = Box<dyn FnOnce(Result<Picture, String>) + Send>;

/// The pictures of the models of a project. They are drawn on a thread of its own, one after another. Dropping this stops it.
/// C#: `ModelPreviewCache`.
pub struct ModelPreviews(Arc<Inner>);

struct Inner {
    state: Mutex<State>,
    wake: Condvar,
}

struct State {
    /// What the browsers show, the first first
    shown: Vec<PreviewModel>,
    /// These go before the browsers
    taken: VecDeque<(PreviewModel, Taken)>,
    ready: Kept<(u32, Arc<[u8]>)>,
    /// How many were drawn
    drawn: u32,
    unavailable: HashMap<String, Arc<str>>,
    /// How often it was cleared
    cleared: u64,
    ended: bool,
}

/// The names of models are the same in any case
fn key(model: &PreviewModel) -> String {
    format!("{}{}", model.map, model.id).to_lowercase()
}

impl ModelPreviews {
    /// `changed` is called on the thread of the previews when one is ready, or turns out to be unavailable.
    pub fn new(
        shared: &Shared,
        card: &Arc<Card>,
        resources: &Arc<Resources>,
        changed: impl Fn(&PreviewModel) + Send + 'static,
    ) -> io::Result<Self> {
        let state = State {
            shown: Vec::new(),
            taken: VecDeque::new(),
            ready: Kept::new(LIMIT),
            drawn: 0,
            unavailable: HashMap::new(),
            cleared: 0,
            ended: false,
        };
        let inner = Arc::new(Inner { state: Mutex::new(state), wake: Condvar::new() });
        let artist = Artist {
            inner: inner.clone(),
            shared: shared.clone(),
            card: card.clone(),
            pool: resources.new_pool("model preview", true),
            studio: None,
            ahead: Vec::new(),
            changed: Box::new(changed),
        };
        std::thread::Builder::new().name("model previews".to_owned()).spawn(move || artist.run())?;
        Ok(Self(inner))
    }

    pub fn get(&self, model: &PreviewModel) -> PreviewState {
        let (state, key) = (self.0.state.lock(), key(model));
        match (state.ready.get(&key), state.unavailable.get(&key)) {
            (Some((number, png)), _) => PreviewState::Ready { number: *number, png: png.clone() },
            (None, Some(reason)) => PreviewState::Unavailable(reason.clone()),
            _ => PreviewState::Pending,
        }
    }

    /// Says what is on the screen, in place of what was before. Those without a picture get one, in this order, and what isn't on
    /// the screen any more is no longer drawn.
    pub fn show(&self, models: Vec<PreviewModel>) {
        self.change(|state| state.shown = models);
    }

    /// Draws a model before all others, for its pixels. They aren't kept. `then` is called once, on the thread of the previews.
    pub fn take(&self, model: PreviewModel, then: impl FnOnce(Result<Picture, String>) + Send + 'static) {
        self.change(|state| state.taken.push_back((model, Box::new(then))));
    }

    /// Forgets all pictures, and what has none, as when models were changed
    pub fn clear(&self) {
        self.change(|state| {
            state.ready.clear();
            state.unavailable.clear();
            state.cleared += 1;
        });
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.0.state.lock());
        self.0.wake.notify_all();
    }
}

impl Drop for ModelPreviews {
    fn drop(&mut self) {
        self.change(|state| state.ended = true);
    }
}

impl Inner {
    /// Whether something that a browser had asked for needn't be drawn any more
    fn is_forgotten(&self, model: &PreviewModel, cleared: u64) -> bool {
        let state = self.state.lock();
        state.ended || state.cleared != cleared || !state.taken.is_empty() || !state.shown.contains(model)
    }
}

enum Work {
    Shown(PreviewModel, u64),
    Taken(PreviewModel, Taken),
}

/// What the thread has
struct Artist {
    inner: Arc<Inner>,
    shared: Shared,
    card: Arc<Card>,
    pool: OwnedPool,
    /// Made with the first picture
    studio: Option<Studio>,
    ahead: Vec<Loaded>,
    changed: Box<dyn Fn(&PreviewModel) + Send>,
}

/// A model that is being loaded, or was
struct Loaded {
    model: PreviewModel,
    name: String,
    container: VfsPath,
    load: Load,
}

impl Artist {
    fn run(mut self) {
        while let Some((work, next)) = self.next_work() {
            self.load_ahead(&next);
            match work {
                Work::Shown(model, cleared) => {
                    let inner = self.inner.clone();
                    let picture = self.draw(&model, &|| inner.is_forgotten(&model, cleared));
                    self.keep(&model, cleared, picture);
                }
                Work::Taken(model, then) => {
                    let inner = self.inner.clone();
                    let picture = self.draw(&model, &|| inner.state.lock().ended);
                    guarded(|| then(picture.unwrap_or_else(|| Err("the project was closed".to_owned()))));
                }
            }
        }
        let left = std::mem::take(&mut self.inner.state.lock().taken);
        for (_, then) in left {
            guarded(|| then(Err("the project was closed".to_owned())));
        }
    }

    /// Waits for something to do. With it come the models that are next. `None` is the end.
    fn next_work(&self) -> Option<(Work, Vec<PreviewModel>)> {
        let mut state = self.inner.state.lock();
        loop {
            if state.ended {
                return None;
            }
            let without = state.shown.iter().filter(|model| {
                let key = key(model);
                state.ready.get(&key).is_none() && !state.unavailable.contains_key(&key)
            });
            let mut next: VecDeque<_> = without.take(AHEAD + 1).cloned().collect();
            if let Some((model, then)) = state.taken.pop_front() {
                return Some((Work::Taken(model, then), next.into()));
            }
            if let Some(model) = next.pop_front() {
                // What is on the screen stays, as it would only be asked for again. When nothing else is kept this waits, and
                // doesn't draw the same ones over and over.
                let shown: HashSet<_> = state.shown.iter().map(key).collect();
                if state.ready.make_room(|key| shown.contains(key)) {
                    return Some((Work::Shown(model, state.cleared), next.into()));
                }
            }
            self.inner.wake.wait(&mut state);
        }
    }

    fn keep(&self, model: &PreviewModel, cleared: u64, picture: Option<Result<Picture, String>>) {
        let Some(picture) = picture else { return };
        let picture = picture.map(|picture| Arc::from(picture.to_png()));
        {
            let mut state = self.inner.state.lock();
            if state.cleared != cleared {
                return;
            }
            match picture {
                Ok(png) => {
                    state.drawn = state.drawn.wrapping_add(1);
                    let picture = (state.drawn, png);
                    state.ready.add(key(model), picture);
                }
                Err(reason) => _ = state.unavailable.insert(key(model), reason.into()),
            }
        }
        guarded(|| (self.changed)(model));
    }

    /// Loads what comes next, and lets go what doesn't any more
    fn load_ahead(&mut self, next: &[PreviewModel]) {
        let pool = &self.pool;
        self.ahead.retain(|loaded| {
            let is_wanted = next.contains(&loaded.model);
            if !is_wanted {
                pool.unload_container(loaded.container.clone());
            }
            is_wanted
        });
        for model in next {
            if self.ahead.len() < AHEAD && !self.ahead.iter().any(|loaded| loaded.model == *model) {
                self.ahead.extend(self.load(model).ok());
            }
        }
    }

    fn load(&self, model: &PreviewModel) -> Result<Loaded, String> {
        let project = self.pool.project();
        let id = model.id.replace("aeg", "AEG");
        let asset: ResourceDescriptor = match model.kind {
            ModelKind::Character => models::character(project, &id),
            ModelKind::Asset => models::object(project, &id),
            ModelKind::MapPiece => {
                let map = asset_map_id(project, &model.map).ok_or_else(|| format!("{} is no map", model.map))?;
                models::map_piece(project, &map, &id)
            }
        };
        let container = asset.container(project).ok_or_else(|| format!("{id} has no file"))?;
        // Lists have many names of models that aren't there
        if !project.files.fs().exists(&container) {
            return Err(format!("{container} isn't there"));
        }
        // There is much else in a file, also other models
        let options = LoadOptions {
            kinds: Kind::Model.into(),
            only: Some([asset.name()].into_iter().collect()),
            job: Some("Model Previews".to_owned()),
            hidden: true,
            ..Default::default()
        };
        let load = self.pool.load_container(container.clone(), &options);
        Ok(Loaded { model: model.clone(), name: asset.name(), container, load })
    }

    /// `None` if `stops` said so
    fn draw(&mut self, model: &PreviewModel, stops: &dyn Fn() -> bool) -> Option<Result<Picture, String>> {
        let ahead = self.ahead.iter().position(|loaded| loaded.model == *model);
        let loaded = match ahead.map(|place| Ok(self.ahead.remove(place))).unwrap_or_else(|| self.load(model)) {
            Ok(loaded) => loaded,
            Err(reason) => return Some(Err(reason)),
        };
        // A mistake with one model must not end those of all others
        let picture = guarded(|| self.draw_loaded(&loaded, stops));
        self.pool.unload_container(loaded.container);
        picture.unwrap_or_else(|| {
            self.studio = None;
            Some(Err("drawing it failed".to_owned()))
        })
    }

    fn draw_loaded(&mut self, loaded: &Loaded, stops: &dyn Fn() -> bool) -> Option<Result<Picture, String>> {
        let end = Instant::now() + LONGEST;
        while !loaded.load.wait(Duration::from_millis(50)) {
            if stops() {
                return None;
            }
            if Instant::now() > end {
                return Some(Err("it isn't loaded in time".to_owned()));
            }
        }
        let handle = self.pool.find::<ModelResource>(&loaded.name);
        let Some(resource) = handle.get() else {
            return Some(Err(format!("{} doesn't have it, or it can't be read", loaded.container)));
        };
        if resource.parts().iter().all(|part| part.indices.is_empty()) {
            return Some(Err("it has no triangles".to_owned()));
        }
        if self.studio.is_none() {
            match Studio::new(&self.card.resources, &self.card.layout) {
                Ok(studio) => self.studio = Some(studio),
                Err(error) => return Some(Err(error.to_string())),
            }
        }
        let settings = self.shared.get::<Settings>();
        let studio = self.studio.as_mut()?;
        match studio.draw(MeshSource::resource(&handle), MODEL_ANGLE, &settings.viewport, LONGEST, stops) {
            Err(super::StudioError::Stopped) => None,
            picture => Some(picture.map_err(|error| error.to_string())),
        }
    }
}
