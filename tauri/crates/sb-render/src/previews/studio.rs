use std::f32::consts::PI;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::ProjectType;
use sb_io::{Quaternion, Vector3};
use sb_settings::ViewportSettings;
use sb_viewport::{perspective, BoundingBox, CameraView, Transform, ViewMode, ViewportRect};
use wgpu::Texture;

use super::Picture;
use crate::gpu_core::ReadError;
use crate::mesh_proxies::{MeshLook, MeshProxy, MeshScene, MeshSource};
use crate::scene_core::{scene_changes, ChangeQueue, RenderScene, RenderSet, SceneResources};
use crate::scene_pipeline::{PipelineError, RenderMode, ScenePipeline, ViewLayout};
use crate::viewport_host::Surroundings;

/// The width and height of a preview
pub const SIZE: u32 = 256;

/// Yaw and pitch of a camera that sees the front of a model, which faces -Z, from above and from the side
pub const MODEL_ANGLE: [f32; 2] = [-0.6, 0.35];
/// The same, but steeper. Collision that was made is often flat, and only a line from the angle of models.
pub const MESH_ANGLE: [f32; 2] = [-0.6, 0.7];

const FIELD_OF_VIEW: f32 = PI / 3.0;

/// So many frames in a row have to lack nothing
const CALM_FRAMES: u32 = 2;
const PAUSE: Duration = Duration::from_millis(2);

#[derive(Debug, thiserror::Error)]
pub enum StudioError {
    #[error(transparent)]
    Pipeline(#[from] PipelineError),
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error("the graphics card has no memory for it")]
    NoRoom,
    #[error("it isn't ready in time")]
    Late,
    #[error("it has no size")]
    Empty,
    #[error("it isn't wanted any more")]
    Stopped,
}

/// Draws one thing at a time, alone in a scene. C#: `ModelPreviewRenderer` and `MeshPreviewRenderer`.
///
/// Whoever has it waits for each picture, so it belongs on a thread of its own.
pub struct Studio {
    resources: Arc<SceneResources>,
    meshes: Arc<MeshScene>,
    queue: ChangeQueue,
    scene: RenderScene,
    pipeline: ScenePipeline,
    target: Texture,
}

impl Studio {
    pub fn new(resources: &Arc<SceneResources>, layout: &Arc<ViewLayout>) -> Result<Self, StudioError> {
        let (changes, queue) = scene_changes();
        Ok(Self {
            meshes: MeshScene::new(resources, layout, RenderSet::Scene, changes),
            queue,
            scene: RenderScene::new(),
            pipeline: ScenePipeline::new(resources, layout)?,
            target: Picture::target(&resources.gpu, [SIZE; 2]).ok_or(StudioError::NoRoom)?,
            resources: resources.clone(),
        })
    }

    /// Draws all of something that is loaded or was made, from an angle such as [`MODEL_ANGLE`]. The background is that of the
    /// settings, and the light that of Editor mode, which doesn't change with the map.
    ///
    /// It waits for vertices and pipelines, but not `longest`, and gives up when `stops` says so.
    pub fn draw(
        &mut self,
        source: MeshSource,
        [yaw, pitch]: [f32; 2],
        settings: &ViewportSettings,
        longest: Duration,
        stops: &dyn Fn() -> bool,
    ) -> Result<Picture, StudioError> {
        let proxy = MeshProxy::new(&self.meshes, [source], MeshLook::default());
        let end = Instant::now() + longest;
        let drawn = self.wait(&proxy, end, stops).and_then(|bounds| {
            let settings = ViewportSettings {
                Viewport_Render_Mode: RenderMode::Editor as _,
                Viewport_Wireframe_Enable: false,
                ..settings.clone()
            };
            self.draw_box(bounds, Quaternion::from_yaw_pitch_roll(yaw, pitch, 0.0), &settings, end, stops)
        });
        // The next one is to be alone
        drop(proxy);
        self.queue.run(&mut self.scene, &self.resources);
        drawn
    }

    fn wait(&mut self, proxy: &MeshProxy, end: Instant, stops: &dyn Fn() -> bool) -> Result<BoundingBox, StudioError> {
        loop {
            self.resources.geometry.flush();
            let ran = self.queue.run(&mut self.scene, &self.resources);
            if !ran.is_loading && proxy.is_complete() {
                return proxy.bounds().ok_or(StudioError::Empty);
            }
            if stops() {
                return Err(StudioError::Stopped);
            }
            if Instant::now() > end {
                return Err(if proxy.has_triangles() { StudioError::Late } else { StudioError::Empty });
            }
            std::thread::sleep(PAUSE);
        }
    }

    fn draw_box(
        &mut self,
        bounds: BoundingBox,
        rotation: Quaternion,
        settings: &ViewportSettings,
        end: Instant,
        stops: &dyn Fn() -> bool,
    ) -> Result<Picture, StudioError> {
        let view = view_of(bounds, rotation).ok_or(StudioError::Empty)?;
        let around = Surroundings::default();
        // No game is needed for the light of Editor mode
        let focus = view.position.distance(bounds.center());
        let input = around.input(view, focus, settings, ProjectType::Undefined, false, 0.0);
        let output = self.target.create_view(&Default::default());
        // A frame leaves out what has no pipeline yet, and asks for it
        let mut calm = 0;
        while calm < CALM_FRAMES {
            if stops() {
                return Err(StudioError::Stopped);
            }
            if Instant::now() > end {
                return Err(StudioError::Late);
            }
            if !self.pipeline.draw(&self.scene, &input, &output) {
                return Err(StudioError::NoRoom);
            }
            if self.resources.pipelines.is_building() {
                calm = 0;
                std::thread::sleep(PAUSE);
            } else {
                calm += 1;
            }
        }
        Ok(Picture::read(&self.resources.gpu, &self.target)?)
    }
}

/// A square view of a whole box. `None` for one without a size.
fn view_of(bounds: BoundingBox, rotation: Quaternion) -> Option<CameraView> {
    // A little larger, so that it doesn't touch the sides
    let radius = bounds.max.distance(bounds.min) * 0.5 * 1.05;
    if radius <= 0.0 || !radius.is_finite() {
        return None;
    }
    let distance = radius / (FIELD_OF_VIEW * 0.5).sin();
    let mut camera = Transform::new(Vector3::ZERO, rotation, Vector3::ONE);
    let forward = Vector3::UNIT_Z.transform(&camera.rotation_matrix());
    camera.position = bounds.center() - forward * distance;
    let view = camera.view_matrix();
    let projection = perspective(FIELD_OF_VIEW, 1.0, (distance - radius).max(distance * 0.01), distance + radius);
    Some(CameraView {
        mode: ViewMode::Perspective,
        rect: ViewportRect::new(0, 0, SIZE as i32, SIZE as i32),
        position: camera.position,
        forward,
        view,
        drawn_view: view,
        projection,
        view_projection: view * projection,
        is_slicing: false,
    })
}
