//! A viewport as an editor has it: a scene with its camera, handles, grids and selection, that the page shows and the user
//! works in. See `docs/formats/renderer-viewport-host.md`.
//!
//! An editor implements [`ViewportOwner`] and calls [`open`]. It puts its meshes into the [`Stage`] that it gets, from any
//! thread. Commands reach the viewport through its [`ViewportHandle`].
//!
//! # A frame
//!
//! A frame is drawn when the page can take a picture and something may have changed. What the user did since the last one
//! comes as one or more [steps](InputReader). In each, whoever is first takes the mouse:
//!
//! 1. [walking](ViewportOwner::walk) in first person, which takes everything;
//! 2. the handles, for a grid that is being moved, or for the [target](ViewportOwner::target) of the editor;
//! 3. a box to select with;
//! 4. the editor's [tools](ViewportOwner::use_tools);
//! 5. the camera;
//! 6. a click that selects.
//!
//! Then the changes that were sent to the scene are made, and it is drawn if the picture would be another one.

mod card;
mod handle;
mod host;
mod input;
mod owner;
mod selection_box;

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, Event, EventSink, Host, ProjectType};
use sb_resources::material_definitions::MaterialClock;
use sb_settings::Settings;
use sb_viewport::{GridEditor, GridTool, ViewportCamera, ViewportRect};

pub use card::{Card, CardError, Graphics};
pub use handle::{CameraOrder, ViewportHandle};
pub use host::ViewportHost;
pub use input::{InputReader, Step};
pub use owner::{Eye, Hit, Surroundings, ToolFrame, ViewportOwner, Walk};

use crate::mesh_proxies::MeshScene;
use crate::presenter::{OpenError, ViewportId, Viewports};
use crate::scene_core::{scene_changes, ChangeQueue, ChangeSender, RenderSet};
use crate::scene_pipeline::PipelineError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportOptions {
    /// The id of the editor, such as `map`
    pub editor: &'static str,
    pub game: ProjectType,
    /// Whose grids it shows, if any
    pub grids: Option<GridEditor>,
}

/// Where an editor puts what its viewport shows
#[derive(Clone)]
pub struct Stage {
    pub host: Arc<Host>,
    pub card: Arc<Card>,
    pub options: ViewportOptions,
    pub changes: ChangeSender,
    pub scene: Arc<MeshScene>,
    /// Drawn over the scene, and not hidden by it
    pub overlay: Arc<MeshScene>,
    pub viewport: ViewportHandle,
}

impl Stage {
    /// Without a page, for a test. [`open`] makes one with its viewport.
    pub fn new(host: &Arc<Host>, card: &Arc<Card>, options: ViewportOptions) -> (Self, ChangeQueue) {
        let (changes, queue) = scene_changes();
        let meshes = |set| MeshScene::new(&card.resources, &card.layout, set, changes.clone());
        let settings = host.shared.get::<Settings>();
        let camera = ViewportCamera::new(ViewportRect::default(), &settings.viewport);
        let stage = Self {
            host: host.clone(),
            card: card.clone(),
            options,
            scene: meshes(RenderSet::Scene),
            overlay: meshes(RenderSet::Overlay),
            viewport: ViewportHandle::new(&host.shared.get::<Viewports>(), camera),
            changes,
        };
        (stage, queue)
    }
}

/// The time that animated materials run on, which all viewports share
#[derive(Default)]
pub struct SharedClock(pub Mutex<MaterialClock>);

/// The grid tool of each editor, whose viewports share it: `shared.update` changes it. It isn't saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridTools(HashMap<GridEditor, GridTool>);

impl GridTools {
    pub fn of(&self, editor: GridEditor) -> GridTool {
        self.0.get(&editor).cloned().unwrap_or_default()
    }

    pub fn of_mut(&mut self, editor: GridEditor) -> &mut GridTool {
        self.0.entry(editor).or_default()
    }
}

/// The viewports that are open, for commands that know their id: `shared.get::<ViewportHandles>()`
#[derive(Default)]
pub struct ViewportHandles {
    open: Mutex<HashMap<ViewportId, ViewportHandle>>,
    watches_settings: Mutex<bool>,
}

impl ViewportHandles {
    pub fn get(&self, id: ViewportId) -> Option<ViewportHandle> {
        self.open.lock().get(&id).cloned()
    }

    fn remove(&self, id: ViewportId) {
        self.open.lock().remove(&id);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ViewportError {
    #[error(transparent)]
    Card(#[from] CardError),
    #[error(transparent)]
    Pipeline(#[from] PipelineError),
    #[error(transparent)]
    Open(#[from] OpenError),
}

impl From<ViewportError> for AppError {
    fn from(error: ViewportError) -> Self {
        match error {
            ViewportError::Card(error) => error.into(),
            error => Self::internal(error.to_string()),
        }
    }
}

/// Opens a viewport for an editor. Call it from a task, because the first one also opens the graphics card, and without the
/// project locked if `owner` locks it.
pub fn open<O: ViewportOwner>(
    host: &Arc<Host>,
    options: ViewportOptions,
    owner: impl FnOnce(&Stage) -> O,
) -> Result<(ViewportId, Stage), ViewportError> {
    let shared = &host.shared;
    let card = shared.get::<Graphics>().card(shared)?;
    let (stage, queue) = Stage::new(host, &card, options);
    let scene = ViewportHost::new(&stage, queue, owner(&stage))?;
    let viewports = shared.get::<Viewports>();
    let viewport = viewports.open(&card.gpu, &card.resources.pipelines, move || Box::new(scene))?;
    stage.viewport.connect(viewport.id);
    let handle = stage.viewport.clone();
    stage.changes.wake_with(move || handle.changed());

    let handles = shared.get::<ViewportHandles>();
    handles.open.lock().insert(viewport.id, stage.viewport.clone());
    if !std::mem::replace(&mut *handles.watches_settings.lock(), true) {
        host.subscribe(Arc::new(SettingsWatch(Arc::downgrade(&viewports))));
    }
    Ok((viewport.id, stage))
}

/// The end of a viewport that was closed or whose graphics card is lost. It doesn't wait for its threads, so it can be called
/// with the project locked, which one of them may be waiting for.
pub fn close(host: &Host, id: ViewportId) {
    host.shared.get::<ViewportHandles>().remove(id);
    let viewports = host.shared.get::<Viewports>();
    std::thread::spawn(move || viewports.close(id));
}

/// Viewports show many of the settings
struct SettingsWatch(std::sync::Weak<Viewports>);

impl EventSink for SettingsWatch {
    fn send(&self, event: &Event) {
        if let (Event::SettingsChanged(_), Some(viewports)) = (event, self.0.upgrade()) {
            viewports.all_changed();
        }
    }
}
