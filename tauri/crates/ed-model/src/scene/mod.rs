//! The Model Editor's 3D view. A view takes immutable snapshots of its open FLVER. It can prepare a replacement
//! while the old scene is drawn, without holding a project lock or writing an incomplete model to disk.
mod character;
mod collision;
mod draw;
mod edge;
mod filters;
mod overlay;
mod owner;
#[cfg(test)]
mod tests;
mod textures;
mod turntable;
pub(crate) use textures::textures;
pub use turntable::Turntable;

use parking_lot::{Mutex, RwLock};
use sb_contract::{AppError, Changes, DocId, Project, ProjectId, Registry, Result, TaskContext};
use sb_io::Vector3;
use sb_project::project_model::ProjectModel;
use sb_render::debug_primitives::Markers;
use sb_render::editor::{self, Assets};
use sb_render::presenter::ViewportId;
use sb_render::viewport_host::{Stage, ViewportOptions};
use sb_settings::{GizmosOrigin, Settings};
use sb_viewport::GridEditor;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use ts_rs::TS;

use crate::model_core::{ModelBank, ModelViews, ObjectKind, EDITOR};
use crate::model_edits::{movable, nothing_selected, pull_to_in, with_model};
use draw::{Drawn, Snapshot};
use owner::Owner;

pub fn register(r: &mut Registry) {
    r.task("model/viewport/open", open);
    r.task("model/viewport/sync", sync);
    r.query("model/viewport/frame", frame);
    r.edit("model/viewport/pull", pull);
    r.query("model/viewport/labels", labels);
    filters::register(r);
    turntable::register(r);
}

#[derive(Debug, Deserialize, TS)]
struct OpenModelViewport {
    view: u32,
}

#[derive(Debug, Deserialize, TS)]
struct DrawModel {
    viewport: ViewportId,
    reload: bool,
}

#[derive(Debug, Deserialize, TS)]
struct FrameModel {
    viewport: ViewportId,
    selection: bool,
}

#[derive(Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelPicture {
    pub doc: Option<DocId>,
    pub meshes: u32,
    pub triangles: u32,
    pub character_parts: u32,
    pub preview_params: Vec<DocId>,
    pub labels: Vec<ModelLabel>,
    pub label_scale: f32,
    pub angles: [f32; 3],
    pub spinning: bool,
}

#[derive(Debug, Serialize, TS)]
pub struct ModelLabel {
    text: String,
    position: [f32; 3],
    selected: bool,
    dummy: bool,
}

struct Scene {
    preview: Arc<ed_map::scene::rendering::Preview>,
    stage: Stage,
    animation: Arc<ed_preview::animation::Controller>,
    project: ProjectId,
    view: u32,
    assets: Arc<Assets>,
    markers: Markers,
    loading: Mutex<()>,
    spin: AtomicBool,
    pulled: AtomicBool,
    filters: Mutex<filters::Filters>,
    drawn: RwLock<Drawn>,
}

/// A disconnected viewport for one capture when no panel is mounted.
/// The caller owns this lease and releases it with editor::release.
pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    open(cx.clone(), OpenModelViewport { view })
}

fn open(cx: TaskContext, args: OpenModelViewport) -> Result<ViewportId> {
    let game = cx.read(|project| {
        project.parts.get::<ModelViews>()?.get(args.view)?;
        Ok(project.parts.get::<ProjectModel>()?.profile.project_type)
    })?;
    let project = cx.project()?;
    let options = ViewportOptions {
        editor: EDITOR,
        game,
        grids: Some(GridEditor::Model),
        lights: ed_map::scene::rendering::Preview::lights(game),
    };
    let id = editor::open_view(&cx, options, args.view, |stage, assets| {
        let scene = Arc::new(Scene {
            preview: ed_map::scene::rendering::Preview::new(stage, &assets),
            stage: stage.clone(),
            animation: ed_preview::animation::Controller::new(stage),
            project,
            view: args.view,
            markers: Markers::new(&assets.card.resources),
            assets,
            loading: Mutex::new(()),
            spin: AtomicBool::new(false),
            pulled: AtomicBool::new(false),
            filters: Mutex::default(),
            drawn: RwLock::default(),
        });
        (Owner::new(scene.clone()), scene)
    })?;
    let linked = cx.edit(|project| {
        let scene = editor::state::<Scene>(project, id)?;
        project.parts.get::<ModelViews>()?.get(scene.view)?;
        ed_preview::animation::attach(project, id, &scene.animation);
        ed_map::scene::rendering::attach(project, id, scene.view, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|project| editor::release(project, id));
    }
    linked
}

fn sync(cx: TaskContext, args: DrawModel) -> Result<ModelPicture> {
    draw(cx, args, true)
}

fn draw(cx: TaskContext, args: DrawModel, from_panel: bool) -> Result<ModelPicture> {
    let scene = cx.read(|project| editor::state::<Scene>(project, args.viewport))?;
    scene.assets.refresh_materials(&cx, !from_panel)?;
    let _sync = scene.loading.lock();
    cx.check()?;
    let (snapshot, pulled) = cx.edit(|project| {
        crate::preview::refresh_mask(project, scene.view)?;
        let (_, current) = turntable::attach(project, scene.view, 0.0)?;
        scene.spin.store(current.running(), Ordering::Release);
        Ok((Snapshot::of(project, scene.view)?, scene.pulled.swap(false, Ordering::AcqRel)))
    })?;
    let Some(snapshot) = snapshot else {
        scene.animation.select(None);
        *scene.drawn.write() = Drawn::default();
        scene.stage.viewport.changed();
        return Ok(ModelPicture::default());
    };
    let lighting_docs = scene.preview.sync(&cx, args.reload, None)?;
    let settings = cx.shared().get::<Settings>();
    let visibility = scene.visibility(&settings);
    let (is_new, rebuild) = {
        let drawn = scene.drawn.read();
        let paused = from_panel && !pulled && !settings.model_editor.ModelEditor_Viewport_Live_Preview;
        (drawn.doc != Some(snapshot.doc), args.reload || !drawn.can_reuse(&snapshot, paused))
    };
    let mut snapshot = snapshot;
    let mut result = if rebuild {
        let _load = scene.stage.changes.start_load();
        let mut drawn = Drawn::build(&cx, &scene, &snapshot, &settings)?;
        cx.check()?;
        let Some(now) = cx.read(|project| Snapshot::of(project, scene.view))? else {
            return Ok(ModelPicture::default());
        };
        if !drawn.matches(&now) {
            return Ok(ModelPicture::default());
        }
        snapshot = now;
        let result = drawn.apply(&snapshot, &settings, visibility);
        if is_new {
            if let Some(bounds) = drawn.bounds(None, visibility) {
                editor::frame(&scene.stage.viewport, bounds);
            }
        }
        scene.animation.select(drawn.animation.as_ref());
        *scene.drawn.write() = drawn;
        result
    } else {
        scene.drawn.write().apply(&snapshot, &settings, visibility)
    };
    result.preview_params.extend(lighting_docs);
    scene.stage.viewport.changed();
    Ok(result)
}

/// Prepare the open view for a settled capture, using the panel's own
/// synchronization queue. Never report bounds for an obsolete document.
pub fn synchronize(cx: &TaskContext, view: u32) -> Result<Option<sb_viewport::BoundingBox>> {
    let viewport = cx.read(|p| editor::lookup(p, EDITOR, view))?;
    let picture = draw(cx.clone(), DrawModel { viewport, reload: false }, false)?;
    cx.read(|p| {
        let scene = editor::state::<Scene>(p, viewport)?;
        let drawn = scene.drawn.read();
        let Some(snapshot) = Snapshot::of(p, view)? else { return Ok(None) };
        if picture.doc != Some(snapshot.doc) || !drawn.matches(&snapshot) {
            return Err(sb_contract::AppError::conflict("The model changed during capture preparation"));
        }
        let visibility = scene.filters.lock().shown;
        Ok(drawn.bounds(None, visibility))
    })
}

fn labels(project: &Project, id: ViewportId) -> Result<Vec<ModelLabel>> {
    let scene = editor::state::<Scene>(project, id)?;
    let labels = scene.drawn.read().labels(&project.shared.get::<Settings>());
    Ok(labels)
}

fn frame_bounds(project: &Project, scene: &Scene, selection: bool) -> Result<Option<sb_viewport::BoundingBox>> {
    let view = project.parts.get::<ModelViews>()?.get(scene.view)?;
    let drawn = scene.drawn.read();
    if view.model() != drawn.doc {
        return Ok(None);
    }
    // The selected model root has no object ID. FrameAction uses its whole bounds.
    let only_objects = selection && !view.root_selected();
    let visibility = scene.filters.lock().shown;
    Ok(drawn.bounds(only_objects.then_some(view), visibility))
}

fn frame(project: &Project, args: FrameModel) -> Result<()> {
    let scene = editor::state::<Scene>(project, args.viewport)?;
    if let Some(bounds) = frame_bounds(project, &scene, args.selection)? {
        editor::frame(&scene.stage.viewport, bounds);
    }
    Ok(())
}

fn camera_point(scene: &Scene, settings: &Settings) -> Vector3 {
    let camera = scene.stage.viewport.camera().transform;
    camera.position + Vector3::UNIT_Z.rotate(camera.rotation) * settings.map_editor.Toolbar_Move_to_Camera_Offset
}

/// AddAction places an unattached dummy in front of this view's camera.
/// A closed viewport leaves the model origin as the fallback.
pub(crate) fn dummy_point(project: &Project, view: u32) -> Vector3 {
    editor::lookup(project, EDITOR, view)
        .and_then(|id| editor::state::<Scene>(project, id))
        .map_or(Vector3::ZERO, |scene| camera_point(&scene, &project.shared.get::<Settings>()))
}

/// Pull the selection together in the space of the displayed model. Only marker bounds can override
/// the gizmo origin. Mesh edits use their geometry, as in PullToCameraAction.
fn pull(project: &mut Project, viewport: ViewportId) -> Result<Option<Changes>> {
    let scene = editor::state::<Scene>(project, viewport)?;
    let settings = project.shared.get::<Settings>();
    let point = camera_point(&scene, &settings);
    let by_box = settings.viewport.Viewport_Gizmo_Origin == GizmosOrigin::BoundingBox;
    let changes = with_model(project, scene.view, |project, doc, objects| {
        let model = project.parts.get::<ModelBank>()?.open(doc)?;
        if movable(model, objects).is_empty() {
            return Err(nothing_selected(project));
        }
        let display = project.parts.get::<ModelViews>()?.get(scene.view)?.display_rotation();
        let drawn = scene.drawn.read();
        if drawn.doc != Some(doc) {
            return Err(AppError::conflict("The viewport is switching models"));
        }
        pull_to_in(project, doc, objects, point, display, |id| {
            let object = drawn.objects.get(&id)?;
            if by_box && matches!(object.kind, ObjectKind::Node | ObjectKind::Dummy) {
                Some(object.bounds()?.center())
            } else {
                None
            }
        })
    })?;
    // A deliberate move must update the drawn meshes even if property preview is paused.
    if changes.is_some() {
        scene.pulled.store(true, Ordering::Release);
    }
    Ok(changes)
}
