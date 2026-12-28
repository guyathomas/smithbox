//! A project's drawing resources and its open editor viewports.
//!
//! The project holds weak references to both. A view owns its state while the presenter draws it. Closing the
//! project drops its leases and stops those threads even if the page hasn't released its panels yet.
mod history;

pub use history::{clear_usage, usage, Consumption, Usage};

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Duration;

use parking_lot::Mutex;
use sb_contract::{AppError, Host, Part, Project, Result, TaskContext, TaskId};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::ProjectModel;
use sb_resources::material_definitions::{Definitions, MaterialPreview};
use sb_settings::{Localization, Settings, ViewportSettings};
use sb_viewport::BoundingBox;

use crate::collision::with_collision;
use crate::flver_model::{reload_models_using, ModelLoader};
use crate::presenter::ViewportId;
use crate::resources::{Load, LoadSettings, Loaders, Resources};
use crate::viewport_host::{self, Card, Stage, ViewportHandle, ViewportOptions, ViewportOwner};

/// A single set of resource workers and texture pools for a project on the current graphics card.
pub struct Assets {
    pub card: Arc<Card>,
    pub resources: Arc<Resources>,
    pub models: Arc<ModelLoader>,
    settings: Arc<Mutex<ViewportSettings>>,
    material_refresh: Mutex<Load>,
}

impl Assets {
    pub fn acquire(cx: &TaskContext) -> Result<Arc<Self>> {
        let host = cx.host();
        let card = viewport_host::drawing_card(host)?;
        let (project, existing) = cx.read(|project| {
            let existing = live_assets(project);
            Ok((project.parts.get::<ProjectModel>()?.clone(), existing))
        })?;
        if let Some(assets) = existing.filter(|assets| Arc::ptr_eq(&assets.card, &card)) {
            return Ok(assets);
        }
        let id = cx.project()?;
        let definitions = host.shared.service::<dyn Definitions>();
        let weak = Arc::downgrade(host);
        let settings = host.shared.get::<Settings>();
        let words = host.shared.get::<Localization>();
        let job = words.format("REND_Job_Additional_Textures", &[]);
        let load = LoadSettings::of(&settings, project.profile.project_type, &job);
        let settings = Arc::new(Mutex::new(settings.viewport.clone()));
        let models = Arc::new(ModelLoader::new(card.resources.clone(), settings.lock().clone(), move |name| {
            let definitions = definitions.as_ref()?;
            weak.upgrade()?.read_project(id, |project| Ok(definitions.find(project, name).map(Arc::new))).ok()?
        }));
        let reader = models.clone();
        let loaders = Loaders::default().with(move |bytes, context| reader.load(bytes, context));
        let loaders = with_collision(loaders, &card.resources, &settings);
        let resources = Resources::new(project, card.gpu.clone(), card.resources.textures.clone(), loaders, load)
            .map_err(|error| AppError::internal(error.to_string()))?;
        let assets = Arc::new(Self {
            card,
            resources: Arc::new(resources),
            models,
            settings,
            material_refresh: Mutex::new(Load::finished()),
        });
        cx.edit(|project| {
            let scenes = project.parts.get_or_default::<Scenes>();
            // A second viewport of this project may have opened while the workers started.
            if let Some(current) = scenes.assets.upgrade().filter(|current| Arc::ptr_eq(&current.card, &assets.card)) {
                return Ok(current);
            }
            scenes.assets = Arc::downgrade(&assets);
            scenes.history.attach(host, &assets.resources);
            Ok(assets.clone())
        })
    }

    /// Set the options for subsequent loads. No existing resource is discarded.
    pub fn settings(&self, settings: &ViewportSettings) {
        self.models.set_settings(settings.clone());
        *self.settings.lock() = settings.clone();
    }

    /// All map and model canvases share these pools. Publish a batch once
    /// and finish the previous reload before inspecting its handles again.
    /// Never wait for the resource workers while holding the project lock.
    pub fn refresh_materials(&self, cx: &TaskContext, capture: bool) -> Result<()> {
        let mut refresh = self.material_refresh.lock();
        while !refresh.wait(Duration::from_millis(50)) {
            cx.check()?;
        }
        let batch = cx.edit(|project| {
            let names = MaterialPreview::flush(project, capture);
            if names.is_empty() {
                return Ok(None);
            }
            let unsaved = project.shared.editor("model").map(|editor| editor.unsaved(project)).unwrap_or_default();
            Ok(Some((names, unsaved)))
        })?;
        let Some((names, unsaved)) = batch else { return Ok(()) };
        let unsaved: Vec<_> = unsaved.iter().map(|file| to_lower_invariant(&file.name)).collect();
        let skip = |name: &str| {
            let name = to_lower_invariant(name);
            unsaved.iter().any(|model| name.contains(model))
        };
        let (count, load) = reload_models_using(&self.resources, names.iter().map(String::as_str), skip);
        *refresh = load;
        if count > 0 {
            let words = cx.shared().get::<Localization>();
            tracing::info!("{}", words.format("MAT_Preview_Refreshed", &[&count, &names.len()]));
        }
        Ok(())
    }
}

#[derive(Default)]
struct Scenes {
    assets: Weak<Assets>,
    history: history::History,
    views: HashMap<ViewportId, Lease>,
    retired_through: u32,
}

impl Part for Scenes {}

/// Already active resources. Reading statistics should never start a graphics device.
pub fn live_assets(project: &Project) -> Option<Arc<Assets>> {
    project.parts.get::<Scenes>().ok()?.assets.upgrade()
}

type State = dyn Any + Send + Sync;

struct Lease {
    host: Weak<Host>,
    id: ViewportId,
    opened_by: TaskId,
    editor: &'static str,
    view: u32,
    focused: bool,
    state: Weak<State>,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(host) = self.host.upgrade() {
            viewport_host::close(&host, self.id);
        }
    }
}

/// Open the sole viewport of an editor without numbered views.
pub fn open<S: Any + Send + Sync, O: ViewportOwner>(
    cx: &TaskContext,
    options: ViewportOptions,
    make: impl FnOnce(&Stage, Arc<Assets>) -> (O, Arc<S>),
) -> Result<ViewportId> {
    open_view(cx, options, 0, make)
}

/// Open from an editor task. The owner retains the state which its commands retrieve with [state].
pub fn open_view<S: Any + Send + Sync, O: ViewportOwner>(
    cx: &TaskContext,
    options: ViewportOptions,
    view: u32,
    make: impl FnOnce(&Stage, Arc<Assets>) -> (O, Arc<S>),
) -> Result<ViewportId> {
    let editor = options.editor;
    let assets = Assets::acquire(cx)?;
    cx.check()?;
    let mut state = None;
    let (id, stage) = viewport_host::open(cx.host(), options, |stage| {
        stage.show_resources(&assets.resources);
        let (owner, shared) = make(stage, assets);
        state = Some(shared as Arc<State>);
        owner
    })?;
    let Some(state) = state else {
        viewport_host::close(cx.host(), id);
        return Err(AppError::internal("No viewport state"));
    };
    let lease = Lease {
        host: Arc::downgrade(&stage.host),
        id,
        opened_by: cx.id(),
        editor,
        view,
        focused: false,
        state: Arc::downgrade(&state),
    };
    cx.check()?;
    cx.edit(|project| project.parts.get_or_default::<Scenes>().insert(lease))
}

impl Scenes {
    // Detached captures have no page. Their caller owns their lifetime.
    fn expired(&self, task: TaskId) -> bool {
        task.0 != 0 && task.0 <= self.retired_through
    }

    fn insert(&mut self, lease: Lease) -> Result<ViewportId> {
        // A queued or slow open from the old page can finish after its replacement.
        if self.expired(lease.opened_by) {
            return Err(AppError::cancelled());
        }
        let id = lease.id;
        self.views.insert(id, lease);
        Ok(id)
    }

    fn focus(&mut self, id: ViewportId) -> Result<()> {
        let lease = self
            .views
            .get(&id)
            .filter(|lease| lease.state.strong_count() > 0)
            .ok_or_else(|| AppError::not_found("The viewport is closed"))?;
        let (editor, view) = (lease.editor, lease.view);
        for panel in self.views.values_mut().filter(|panel| panel.editor == editor && panel.view == view) {
            panel.focused = panel.id == id;
        }
        Ok(())
    }

    fn current(&self, editor: &str, view: u32) -> Option<ViewportId> {
        self.views
            .values()
            .filter(|lease| lease.editor == editor && lease.view == view && lease.state.strong_count() > 0)
            .max_by_key(|lease| (lease.focused, lease.id.0))
            .map(|lease| lease.id)
    }
}

/// Editors with several canvases in one view can choose which one its tools and captures use.
pub fn focus(project: &mut Project, id: ViewportId) -> Result<()> {
    project.parts.get_mut::<Scenes>()?.focus(id)
}

/// An editor that does not designate a canvas, or whose focused one has closed,
/// uses the newest live viewport. A lookup never keeps an unmounted panel alive.
pub fn lookup(project: &Project, editor: &str, view: u32) -> Result<ViewportId> {
    project
        .parts
        .get::<Scenes>()
        .ok()
        .and_then(|scenes| scenes.current(editor, view))
        .ok_or_else(|| AppError::not_found(format!("The viewport for {editor} view {view} is closed")))
}

#[test]
fn focus_is_local_to_one_editor_view_and_expires_with_its_lease() {
    let mut scenes = Scenes::default();
    let state: Arc<State> = Arc::new(());
    let other: Arc<State> = Arc::new(());
    let mut open = |id, editor, view, state: &Arc<State>| {
        let id = ViewportId(id);
        let lease = Lease {
            host: Weak::new(),
            id,
            opened_by: TaskId(id.0),
            editor,
            view,
            focused: false,
            state: Arc::downgrade(state),
        };
        scenes.views.insert(id, lease);
        id
    };
    let older = open(1, "map", 0, &other);
    let newer = open(2, "map", 0, &state);
    let separate = open(3, "map", 1, &state);
    open(4, "model", 0, &state);
    let model = open(5, "model", 0, &state);
    assert_eq!(scenes.current("map", 0), Some(newer));
    scenes.focus(older).unwrap();
    scenes.focus(separate).unwrap();
    assert_eq!(scenes.current("map", 0), Some(older));
    assert_eq!(scenes.current("map", 1), Some(separate));
    assert_eq!(scenes.current("model", 0), Some(model));
    drop(other);
    assert!(scenes.focus(older).is_err());
    assert_eq!(scenes.current("map", 0), Some(newer));
    scenes.focus(newer).unwrap();
    scenes.views.remove(&newer);
    assert_eq!(scenes.current("map", 0), None);
}

/// Only a viewport of this project and of the expected editor type can be addressed.
pub fn state<S: Any + Send + Sync>(project: &Project, id: ViewportId) -> Result<Arc<S>> {
    project
        .parts
        .get::<Scenes>()
        .ok()
        .and_then(|scenes| scenes.views.get(&id))
        .and_then(|lease| lease.state.upgrade())
        .and_then(|state| state.downcast().ok())
        .ok_or_else(|| AppError::not_found("The viewport is closed"))
}

/// A command cannot use a viewport from another project or an expired lease.
pub fn check_open(project: &Project, id: ViewportId) -> Result<()> {
    if project
        .parts
        .get::<Scenes>()
        .ok()
        .and_then(|scenes| scenes.views.get(&id))
        .and_then(|lease| lease.state.upgrade())
        .is_some()
    {
        Ok(())
    } else {
        Err(AppError::not_found("The viewport is closed"))
    }
}

/// Idempotent, so a panel can be disposed during a project change or loss of the graphics card.
pub fn release(project: &mut Project, id: ViewportId) -> Result<()> {
    if let Ok(scenes) = project.parts.get_mut::<Scenes>() {
        scenes.views.remove(&id);
    }
    Ok(())
}

/// A replaced desktop page cannot release its own panels. Mark its opens obsolete under the same project lock
/// that registers a lease. Keep detached captures and anything opened by the replacement.
pub fn release_page(project: &mut Project, through: TaskId, before_release: impl Fn(&mut Project, ViewportId)) {
    let scenes = project.parts.get_or_default::<Scenes>();
    scenes.retired_through = scenes.retired_through.max(through.0);
    let old: Vec<_> =
        scenes.views.values().filter(|lease| scenes.expired(lease.opened_by)).map(|lease| lease.id).collect();
    for id in old {
        before_release(project, id);
        let _ = release(project, id);
    }
}

/// In a page release callback, retire a view's shared input only with its last interactive panel.
/// A detached capture has no input, and a replacement page can already have its own panel.
pub fn last_retiring_view(project: &Project, id: ViewportId, editor: &str) -> Option<u32> {
    let scenes = project.parts.get::<Scenes>().ok()?;
    let panel = scenes.views.get(&id)?;
    if panel.editor != editor || !scenes.expired(panel.opened_by) {
        return None;
    }
    let other = scenes
        .views
        .values()
        .any(|lease| lease.id != id && lease.editor == editor && lease.view == panel.view && lease.opened_by.0 != 0);
    (!other).then_some(panel.view)
}

#[test]
fn replacing_the_page_releases_only_its_leases_and_rejects_late_opens() {
    use sb_contract::{ErrorCode, Registry, Shared};

    let host = Host::new(Shared::default(), Registry::default());
    let state: Arc<State> = Arc::new(());
    let lease = |id, task| Lease {
        host: Weak::new(),
        id: ViewportId(id),
        opened_by: TaskId(task),
        editor: "map",
        view: 0,
        focused: false,
        state: Arc::downgrade(&state),
    };
    let id = host.add_project(|_| Ok(())).unwrap();
    host.edit_project(id, |project| {
        let scenes = project.parts.get_or_default::<Scenes>();
        scenes.insert(lease(1, 0))?; // Detached MCP capture.
        let old = scenes.insert(lease(2, 3))?;
        scenes.focus(old)?;
        let fresh = scenes.insert(lease(3, 5))?;
        release_page(project, TaskId(4), |project, viewport| {
            assert_eq!(viewport, old);
            assert!(check_open(project, old).is_ok(), "save transient state before release");
            assert_eq!(last_retiring_view(project, old, "map"), None, "replacement already open");
        });
        assert!(check_open(project, old).is_err());
        assert_eq!(lookup(project, "map", 0)?, fresh);
        check_open(project, ViewportId(1))?;
        // Out-of-order cleanup must never move the boundary backwards.
        release_page(project, TaskId(2), |_, _| panic!("no remaining leases belong to this page"));
        let scenes = project.parts.get_mut::<Scenes>()?;
        assert_eq!(scenes.insert(lease(4, 4)).unwrap_err().code, ErrorCode::Cancelled);
        let reopened = scenes.insert(lease(5, 6))?;
        assert_eq!(lookup(project, "map", 0)?, reopened);
        let last = std::cell::Cell::new(0);
        release_page(project, TaskId(6), |project, viewport| {
            assert_eq!(last_retiring_view(project, viewport, "model"), None);
            if last_retiring_view(project, viewport, "map") == Some(0) {
                last.set(last.get() + 1);
            }
        });
        assert_eq!(last.get(), 1);
        check_open(project, ViewportId(1))?;
        assert_eq!(last_retiring_view(project, ViewportId(1), "map"), None);
        Ok(())
    })
    .unwrap();
}

/// Frame an object's bounds on the render thread.
pub fn frame(viewport: &ViewportHandle, bounds: BoundingBox) {
    viewport.move_camera(move |order| {
        let offset = order.settings.Viewport_Frame_Offset;
        let camera = &mut *order.camera;
        if camera.view_mode == sb_viewport::ViewMode::Perspective {
            // A sphere around a tall object would leave it tiny in a narrow dock. Fit the eight
            // corners in the camera's own space, including the depth of each corner.
            let fov = camera.fov_override.unwrap_or(order.settings.Viewport_Camera_FOV);
            let half_y = (fov.clamp(1.0, 179.0).to_radians() * 0.5).tan();
            let half_x = half_y * (camera.rect.width.max(1) as f32 / camera.rect.height.max(1) as f32);
            let inverse = camera.transform.rotation.conjugate();
            let distance = bounds
                .corners()
                .into_iter()
                .map(|p| {
                    let v = (p - bounds.center()).rotate(inverse);
                    (v.x.abs() / half_x).max(v.y.abs() / half_y) * 1.08 - v.z
                })
                .fold(0.0, f32::max);
            let padding = order.settings.Viewport_Frame_Distance.max(order.settings.Viewport_Perspective_Near_Clip);
            camera.frame_position(bounds.center(), distance + padding, order.settings);
        } else {
            camera.fit_box(bounds, order.settings);
        }
        camera.transform.position += sb_io::Vector3::new(offset.x, offset.y, offset.z);
    });
}
