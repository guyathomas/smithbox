use sb_contract::{AppError, Changes, Project, Registry, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_render::presenter::ViewportId;
use sb_settings::{GizmosOrigin, Settings};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering::Relaxed;
use ts_rs::TS;

use super::ModelScenes;
use crate::model_core::pose::{Placed, Pose};
use crate::model_core::{ModelBank, ModelViews, ObjectKind};
use crate::model_edits::edit_model;
use crate::model_edits::{gizmo_pose, movable, transform};

pub(super) fn register(r: &mut Registry) {
    r.task("model/viewport/open", |cx, args: OpenViewport| {
        let scenes = cx.read(|project| {
            project.parts.get::<ModelViews>()?.get(args.view)?;
            ModelScenes::of(project)
        })?;
        scenes.open(&cx, args.view)
    });
    r.task("model/viewport/close", |cx, args: OfViewport| {
        cx.read(ModelScenes::of)?.close(cx.host(), args.viewport);
        Ok(())
    });
    r.query("model/viewport/state", |project, args: OfViewport| {
        let open = ModelScenes::of(project)?.open_viewport(args.viewport)?;
        Ok(ViewportState { meshes: open.shows_meshes.load(Relaxed), collision: open.shows_collision.load(Relaxed) })
    });
    r.query("model/viewport/show", |project, args: ShowKinds| {
        let open = ModelScenes::of(project)?.open_viewport(args.viewport)?;
        open.shows_meshes.store(args.shown.meshes, Relaxed);
        open.shows_collision.store(args.shown.collision, Relaxed);
        open.handle.changed();
        Ok(())
    });
    r.query("model/viewport/refresh", |project, args: OfViewport| {
        let open = ModelScenes::of(project)?.open_viewport(args.viewport)?;
        open.is_refresh_wanted.store(true, Relaxed);
        open.handle.changed();
        Ok(())
    });
    r.query("model/viewport/frame", frame);
    r.edit("model/viewport/pull", pull);
    r.query("model/viewport/labels", labels);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OpenModelViewport")]
struct OpenViewport {
    /// Of the Model Editor
    view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfModelViewport")]
struct OfViewport {
    viewport: ViewportId,
}

/// What a viewport of the Model Editor shows. Bones, dummies and their labels are settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelViewportState")]
struct ViewportState {
    meshes: bool,
    collision: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ShowInModelViewport")]
struct ShowKinds {
    viewport: ViewportId,
    shown: ViewportState,
}

/// For these objects, or without them those that the view has selected
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FrameModelObjects")]
struct Frame {
    viewport: ViewportId,
    #[serde(default)]
    #[ts(optional = nullable)]
    objects: Option<Vec<u32>>,
}

/// Moves the camera to the objects, all together (`FrameAction.cs`). Nothing happens when none of them is drawn.
fn frame(project: &Project, args: Frame) -> Result<()> {
    let open = ModelScenes::of(project)?.open_viewport(args.viewport)?;
    let objects = match args.objects {
        Some(objects) => objects,
        None => project.parts.get::<ModelViews>()?.get(open.view)?.selection().to_vec(),
    };
    let bounds = open.shown.lock().framing(&objects);
    if let Some(bounds) = bounds {
        open.handle.move_camera(move |order| {
            let settings = order.settings;
            let sb_settings::Vector3 { x, y, z } = settings.Viewport_Frame_Offset;
            let offset = Vector3::new(x, y, z);
            order.camera.frame_box(bounds, offset, settings.Viewport_Frame_Distance, settings);
        });
    }
    Ok(())
}

/// Moves what is selected in front of the camera, all together (`PullToCameraAction.cs`)
fn pull(project: &mut Project, args: OfViewport) -> Result<Option<Changes>> {
    let open = ModelScenes::of(project)?.open_viewport(args.viewport)?;
    let settings = project.shared.get::<Settings>();
    let camera = open.handle.camera().transform;
    let forward = Vector3::UNIT_Z.rotate(camera.rotation);
    let to = camera.position + forward * settings.map_editor.Toolbar_Move_to_Camera_Offset;
    let is_by_box = settings.viewport.Viewport_Gizmo_Origin == GizmosOrigin::BoundingBox;
    let pulled = edit_model(project, open.view, |project, model, selected| {
        let objects = movable(project.parts.get::<ModelBank>()?.open(model)?, selected);
        let mut from = Vector3::ZERO;
        for object in &objects {
            let middle = is_by_box.then(|| open.shown.lock().middle(*object)).flatten();
            let place = || Ok::<_, AppError>(gizmo_pose(project, model, *object)?.map(|pose| pose.position));
            from += middle.map_or_else(place, |middle| Ok(Some(middle)))?.unwrap_or_default();
        }
        if objects.is_empty() {
            return Err(crate::model_edits::nothing_selected(project));
        }
        let at = |position| Pose { position, ..Pose::IDENTITY };
        transform(project, model, &objects, &at(from / objects.len() as f32), &at(to), false)
    });
    // Its meshes are seen there also when edits don't show by themselves
    open.is_refresh_wanted.store(matches!(pulled, Ok(Some(_))), Relaxed);
    pulled
}

/// The name of a bone or the number of a dummy, at its place
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelLabel {
    pub object: u32,
    pub is_dummy: bool,
    pub is_selected: bool,
    pub text: String,
    /// In the space of the viewport
    pub at: [f32; 3],
}

/// Those of all bones and dummies of a view's model that aren't hidden (`DrawEntityLabels`)
fn labels(project: &Project, args: OpenViewport) -> Result<Vec<ModelLabel>> {
    let shown = project.parts.get::<ModelViews>()?.get(args.view)?;
    let Some(model) = shown.model() else { return Ok(Vec::new()) };
    let doc = project.parts.get::<ModelBank>()?.open(model)?;
    let flver = doc.flver();
    let label = |object: u32, placed: Placed, text: String| {
        let world: Matrix4x4 = placed.world_matrix(flver, doc.display_rotation)?;
        let Vector3 { x, y, z } = world.translation();
        let is_dummy = matches!(placed, Placed::Dummy(_));
        let is_selected = shown.is_selected(object);
        (!shown.is_hidden(object)).then_some(ModelLabel { object, is_dummy, is_selected, text, at: [x, y, z] })
    };
    let nodes = doc.objects(ObjectKind::Node).iter().zip(&flver.nodes).enumerate();
    let nodes = nodes.filter_map(|(index, (object, node))| label(*object, Placed::Node(index), node.name.clone()));
    let dummies = doc.objects(ObjectKind::Dummy).iter().zip(&flver.dummies).enumerate();
    let dummies = dummies
        .filter_map(|(index, (object, dummy))| label(*object, Placed::Dummy(index), dummy.reference_id.to_string()));
    Ok(dummies.chain(nodes).collect())
}
