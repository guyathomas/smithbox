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
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use sb_contract::event::{SettingsChanged, ViewportChange};
use sb_contract::{AppError, Event, EventSink, Host, ProjectType, Shared};
use sb_resources::material_definitions::MaterialClock;
use sb_settings::Settings;
use sb_viewport::{GridEditor, GridTool, ViewportCamera, ViewportRect};

pub use card::{Card, CardError, Graphics};
pub use handle::{CameraHook, CameraOrder, DrawnFrame, SettingsEdit, ViewportHandle};
pub use host::ViewportHost;
pub use input::{InputReader, Step};
pub use owner::{Eye, Hit, Surroundings, ToolFrame, ViewportOwner, Walk};

use crate::gpu_core::Gpu;
use crate::mesh_proxies::MeshScene;
use crate::presenter::{OpenError, ViewportId, Viewports};
use crate::resources::Resources;
use crate::scene_core::{scene_changes, ChangeQueue, ChangeSender, RenderSet};
use crate::scene_pipeline::PipelineError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportOptions {
    /// The id of the editor, such as `map`
    pub editor: &'static str,
    pub game: ProjectType,
    /// Whose grids it shows, if any
    pub grids: Option<GridEditor>,
    pub lights: LightOptions,
}

/// What of the lighting of Game mode an editor's viewport has, and so what its menu offers. What lights the scene is in
/// [`Surroundings`]. C#: `UseIrradianceVolumes` and `UseMapLighting` of `SceneRenderPipeline`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LightOptions {
    /// Irradiance volumes
    pub volumes: bool,
    /// The lighting of a map's GPARAMs
    pub map: bool,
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
            viewport: ViewportHandle::new(&host.shared.get::<Viewports>(), options, camera),
            changes,
        };
        (stage, queue)
    }

    /// Lets the page show what these load below the picture, and list them in the resource monitor. An editor does it once,
    /// with the resources that its viewport draws from.
    pub fn show_resources(&self, resources: &Arc<Resources>) {
        let (host, viewport) = (Arc::downgrade(&self.host), self.viewport.downgrade());
        let watch = resources.watch_progress(move |_| {
            if let Some((host, viewport)) = host.upgrade().zip(viewport.upgrade()) {
                viewport.tell(&host, ViewportChange::Loads);
            }
        });
        self.viewport.show_resources(resources, watch);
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
    watches_settings: Mutex<Option<Weak<Gpu>>>,
}

impl ViewportHandles {
    pub fn get(&self, id: ViewportId) -> Option<ViewportHandle> {
        self.open.lock().get(&id).cloned()
    }

    /// Those of the editors with the same grids
    pub fn with_grids(&self, editor: GridEditor) -> Vec<ViewportId> {
        let open = self.open.lock();
        open.iter().filter(|(_, handle)| handle.options().grids == Some(editor)).map(|(id, _)| *id).collect()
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

/// A project can start loading textures before the first viewport opens.
/// Watch the shared device from the first renderer use, including those uploads.
pub(crate) fn drawing_card(host: &Arc<Host>) -> Result<Arc<Card>, CardError> {
    let shared = &host.shared;
    let card = shared.get::<Graphics>().card(shared)?;
    let handles = shared.get::<ViewportHandles>();
    if handles.watches_settings.lock().replace(Arc::downgrade(&card.gpu)).is_none() {
        host.subscribe(Arc::new(SettingsWatch(Arc::downgrade(host))));
    }
    card.gpu.set_wait_after_submit(shared.get::<Settings>().viewport.Viewport_GPU_Wait_After_Submit);
    Ok(card)
}

/// Opens a viewport for an editor. Call it from a task, because the first one also opens the graphics card, and without the
/// project locked if `owner` locks it.
pub fn open<O: ViewportOwner>(
    host: &Arc<Host>,
    options: ViewportOptions,
    owner: impl FnOnce(&Stage) -> O,
) -> Result<(ViewportId, Stage), ViewportError> {
    let shared = &host.shared;
    let card = drawing_card(host)?;
    let (stage, queue) = Stage::new(host, &card, options);
    let scene = ViewportHost::new(&stage, queue, owner(&stage))?;
    let viewports = shared.get::<Viewports>();
    let viewport = viewports.open(&card.gpu, &card.resources.pipelines, move || Box::new(scene))?;
    stage.viewport.connect(viewport.id);
    let handle = stage.viewport.clone();
    stage.changes.wake_with(move || handle.changed());

    let handles = shared.get::<ViewportHandles>();
    handles.open.lock().insert(viewport.id, stage.viewport.clone());
    Ok((viewport.id, stage))
}

/// Changes the settings. The event is for whoever shows them; there is none if nothing is different.
pub(crate) fn edit_settings(shared: &Shared, edit: impl FnOnce(&mut Settings)) -> Option<Event> {
    let changed = shared.update(|settings: &mut Settings| {
        let before = settings.clone();
        edit(settings);
        settings.changed_keys(&before)
    });
    let keys: Vec<_> = changed.into_iter().map(str::to_owned).collect();
    (!keys.is_empty()).then_some(Event::SettingsChanged(SettingsChanged { keys }))
}

/// The end of a viewport that was closed or whose graphics card is lost. It doesn't wait for its threads, so it can be called
/// with the project locked, which one of them may be waiting for.
/// To wait for both workers, drop other `Arc<Viewport>` references before calling this and join the closer outside any
/// project lock.
pub fn close(host: &Host, id: ViewportId) -> std::thread::JoinHandle<()> {
    host.shared.get::<ViewportHandles>().remove(id);
    let viewports = host.shared.get::<Viewports>();
    std::thread::spawn(move || viewports.close(id))
}

/// Viewports show many of the settings
struct SettingsWatch(Weak<Host>);

impl EventSink for SettingsWatch {
    fn send(&self, event: &Event) {
        if let (Event::SettingsChanged(_), Some(host)) = (event, self.0.upgrade()) {
            // Do not open a device to apply a preference or wait for one being created.
            let handles = host.shared.get::<ViewportHandles>();
            let gpu = handles.watches_settings.lock().as_ref().and_then(Weak::upgrade);
            if let Some(gpu) = gpu {
                gpu.set_wait_after_submit(host.shared.get::<Settings>().viewport.Viewport_GPU_Wait_After_Submit);
            }
            host.shared.get::<Viewports>().all_changed();
        }
    }
}
