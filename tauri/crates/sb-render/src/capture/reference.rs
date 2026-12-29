//! Reproducible offscreen views of one model. The caller chooses a clean
//! drawing pool and lighting. These scenes never borrow the user’s camera,
//! post history, current model selection or filter state.
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::{AppError, Result, TaskContext};
use sb_io::Quaternion;
use sb_settings::ViewportSettings;
use sb_viewport::{GridKind, ViewportCamera, ViewportRect};

use super::{CaptureRequest, Captured};
use crate::editor::Assets;
use crate::flver_model::ModelResource;
use crate::gizmos_grids::GridProxies;
use crate::lighting::LightClusters;
use crate::mesh_proxies::{MeshLook, MeshOptions, MeshPart, MeshProxy, MeshSource};
use crate::scene_core::{ChangeQueue, RenderScene};
use crate::scene_pipeline::{Frame, ScenePass, ScenePipeline, ViewTextures};
use crate::viewport_host::{Stage, Surroundings, ViewportOptions};

pub struct ReferenceScene {
    stage: Stage,
    queue: ChangeQueue,
    scene: RenderScene,
}

pub struct View<'a> {
    pub size: [u32; 2],
    pub settings: &'a ViewportSettings,
    pub yaw: f32,
    pub pitch: f32,
    pub time: f32,
    /// Only these meshes, in UV space. None is a normal lit picture.
    pub material: Option<&'a [usize]>,
    pub surroundings: Surroundings<'a>,
}

struct Oracle;
impl ScenePass for Oracle {
    fn name(&self) -> &'static str {
        "Material oracle"
    }
    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, _textures: &mut ViewTextures) {
        frame.params.lighting_debug_view = 6;
    }
}

impl ReferenceScene {
    pub fn new(cx: &TaskContext, assets: &Assets, options: ViewportOptions) -> Self {
        let (stage, queue) = Stage::new(cx.host(), &assets.card, options);
        Self { stage, queue, scene: RenderScene::new() }
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn render(&mut self, cx: &TaskContext, model: &ModelResource, view: View<'_>) -> Result<Captured> {
        let View { size, settings, yaw, pitch, time, material, surroundings } = view;
        CaptureRequest { size, ..Default::default() }.validate()?;
        let mut settings = settings.clone();
        settings.Viewport_Post_Taa = false;
        if material.is_some() {
            settings.Viewport_Wireframe_Enable = false;
            settings.Viewport_Camera_Clip_Enabled = false;
        }
        if ![yaw, pitch, time, settings.Viewport_Camera_FOV].iter().all(|n| n.is_finite())
            || !(0.01..179.99).contains(&settings.Viewport_Camera_FOV)
        {
            return Err(AppError::invalid("Invalid snapshot camera or clock."));
        }
        let mut parts = MeshPart::of_model(model);
        if let Some(indices) = material {
            let selected: HashSet<_> = indices.iter().copied().collect();
            parts.retain(|p| selected.contains(&p.number));
            for p in &mut parts {
                // UV winding is independent of the direction a face has in the model.
                Arc::get_mut(p).expect("fresh model parts").cull = None;
            }
        }
        let stage = &self.stage;
        let card = &stage.card;
        let gpu = &card.gpu;
        let resources = &card.resources;
        let wireframe = settings.Viewport_Wireframe_Enable;
        stage.scene.set_options(MeshOptions { selection_outline: false, wireframe });
        let proxy = MeshProxy::new(&stage.scene, [MeshSource::parts(parts)], MeshLook::default());
        let bounds = proxy.bounds().ok_or_else(|| AppError::refused("No mesh bounds."))?;
        let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, size[0] as i32, size[1] as i32), &settings);
        camera.transform.rotation = Quaternion::from_yaw_pitch_roll(yaw.to_radians(), pitch.to_radians(), 0.);
        camera.fit_box(bounds, &settings);
        // Normal baselines include the visible model grid. UV captures omit it.
        let mut grids = Vec::new();
        if let Some(editor) = stage.options.grids.filter(|_| material.is_none()) {
            let app = cx.shared().get::<sb_settings::Settings>();
            for grid in GridKind::ALL.map(|kind| kind.of(editor.grids(&app))).into_iter().filter(|g| g.Display) {
                let mut drawn =
                    GridProxies::new(resources, &stage.scene).map_err(|e| AppError::refused(e.to_string()))?;
                drawn.show(Some(grid), &settings, camera.transform.position);
                grids.push(drawn);
            }
        }
        resources.geometry.flush();
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            cx.check()?;
            resources.textures.update();
            self.queue.run(&mut self.scene, resources);
            if wireframe {
                self.scene.request_wireframes(&resources.pipelines, &stage.changes);
            }
            if stage.changes.waiting() == 0 && !resources.geometry.has_waiting() && !resources.pipelines.is_building() {
                if !proxy.has_triangles() {
                    return Err(AppError::refused("The model has no drawable triangles."));
                }
                if proxy.is_complete() && (!wireframe || proxy.wireframes_ready(&self.scene)) {
                    break;
                }
            }
            if Instant::now() >= deadline {
                return Err(AppError::refused("Model upload timed out."));
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        let error = |e: crate::scene_pipeline::PipelineError| AppError::internal(e.to_string());
        let mut pipeline = ScenePipeline::new(resources, &card.layout).map_err(error)?;
        pipeline.add_pass(Box::new(LightClusters::new(resources).map_err(error)?));
        if material.is_some() {
            pipeline.capture_materials(true);
            pipeline.add_pass(Box::new(Oracle));
        }
        let output = super::output(gpu, size)?;
        let input = surroundings.input(
            camera.view(&settings),
            camera.focus_distance,
            &settings,
            stage.options.game,
            false,
            time,
        );
        cx.check()?;
        // With no temporal history the first meter sample adapts immediately.
        if !pipeline.draw(&self.scene, &input, &output) {
            return Err(AppError::refused("Not enough graphics memory for the snapshot."));
        }
        if pipeline.times().visible == 0 {
            return Err(AppError::refused("The model is outside the view."));
        }
        cx.check()?;
        super::read(gpu, &output, if material.is_some() { pipeline.target() } else { None })
    }
}
