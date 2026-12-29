use crate::capture::{self, SnapshotPixels};
use crate::editor::Assets;
use crate::mesh_proxies::{MeshLook, MeshProxy, MeshScene, MeshSource};
use crate::scene_core::{scene_changes, RenderScene, RenderSet};
use crate::scene_pipeline::{RenderMode, ScenePipeline};
use crate::viewport_host::Surroundings;
use sb_contract::{AppError, Result, TaskContext};
use sb_io::{Quaternion, Vector3};
use sb_settings::{Settings, ViewportSettings};
use sb_viewport::{BoundingBox, ViewportCamera, ViewportRect};
use std::sync::Arc;
use std::time::{Duration, Instant};

// MeshPreviewRenderer looks further down than ModelPreviewRenderer to show more of the ground.
pub(super) const MODEL_ANGLE: [f32; 2] = [-0.6, 0.35];
pub(super) const MESH_ANGLE: [f32; 2] = [-0.6, 0.7];

/// Both previews use a fixed 60 degree perspective and five percent padding.
fn place(
    bounds: BoundingBox,
    size: u32,
    [yaw, pitch]: [f32; 2],
    settings: &mut ViewportSettings,
) -> Option<ViewportCamera> {
    let radius = bounds.max.distance(bounds.min) * 0.5 * 1.05;
    if radius <= 0.0 || !radius.is_finite() {
        return None;
    }
    let distance = radius / (std::f32::consts::PI / 6.0).sin();
    let side = size as i32;
    let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, side, side), settings);
    camera.transform.rotation = Quaternion::from_yaw_pitch_roll(yaw, pitch, 0.0);
    let direction = Vector3::UNIT_Z.transform(&camera.transform.rotation_matrix());
    camera.transform.position = bounds.center() - direction * distance;
    camera.fov_override = Some(60.0);
    camera.focus_distance = distance;
    settings.Viewport_Perspective_Near_Clip = (distance - radius).max(distance * 0.01);
    settings.Viewport_Perspective_Far_Clip = distance + radius;
    Some(camera)
}

pub(super) fn render(
    cx: &TaskContext,
    assets: &Arc<Assets>,
    source: MeshSource,
    size: u32,
    angle: [f32; 2],
) -> Result<Option<SnapshotPixels>> {
    let card = &assets.card;
    let resources = &card.resources;
    let (changes, mut queue) = scene_changes();
    let mut scene = RenderScene::new();
    let meshes = MeshScene::new(resources, &card.layout, RenderSet::Scene, changes.clone());
    let proxy = MeshProxy::new(&meshes, [source], MeshLook::default());
    let mut pipeline = ScenePipeline::new(resources, &card.layout).map_err(|e| AppError::internal(e.to_string()))?;
    let deadline = Instant::now() + Duration::from_secs(60);
    let check = || {
        cx.check()?;
        if Instant::now() > deadline {
            return Err(AppError::internal("The mesh preview did not finish drawing"));
        }
        Ok(())
    };
    loop {
        check()?;
        resources.geometry.flush();
        let ran = queue.run(&mut scene, resources);
        if !ran.is_loading && changes.waiting() == 0 && proxy.is_complete() {
            break;
        }
        if !ran.is_loading && !proxy.has_triangles() && changes.waiting() == 0 {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let mut settings = ViewportSettings {
        Viewport_Render_Mode: RenderMode::Editor as _,
        Viewport_Wireframe_Enable: false,
        Viewport_Post_Taa: false,
        Viewport_Enable_Selection_Tint: false,
        Viewport_Enable_Selection_Outline: false,
        ..cx.shared().get::<Settings>().viewport.clone()
    };
    let Some(camera) = proxy.bounds().and_then(|bounds| place(bounds, size, angle, &mut settings)) else {
        return Ok(None);
    };
    let output = capture::output(&card.gpu, [size, size])?;
    let game = assets.resources.default_pool().project().profile.project_type;
    let input =
        Surroundings::default().input(camera.view(&settings), camera.focus_distance, &settings, game, false, 0.0);
    // The first draw can request new pipelines and leave those parts out. Observe two
    // consecutive settled frames before retaining an image in the project cache.
    let mut settled = 0;
    while settled < 2 {
        check()?;
        if !pipeline.draw(&scene, &input, &output) {
            return Err(AppError::internal("Not enough graphics memory for a mesh preview"));
        }
        if resources.pipelines.is_building() {
            settled = 0;
            std::thread::sleep(Duration::from_millis(2));
        } else {
            settled += 1;
        }
    }
    if pipeline.times().visible == 0 {
        return Ok(None);
    }
    Ok(Some(capture::read(&card.gpu, &output, None)?.pixels))
}
