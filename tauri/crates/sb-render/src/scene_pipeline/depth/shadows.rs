//! Sun cascades occupy the four quadrants of a reversed-depth atlas. The separate rain
//! projection stays in the same place until a caster changes or the eye travels 32 metres.
use sb_io::Vector4;
use std::sync::Arc;
use wgpu::{CommandEncoder, RenderPass, TextureUsages, TextureView};

use super::super::target::{depth_attachment, texture};
use super::super::{
    Frame, LightingBuffer, PipelineError, SceneDraw, SceneParams, ScenePass, ViewGroup, ViewLayout, ViewTextures,
    DEPTH_FORMAT,
};
use super::projection::{Camera, Cascades, RAIN_SIZE};
use crate::gpu_core::Gpu;
use crate::scene_core::{DrawList, Part, RenderScene};

pub(in crate::scene_pipeline) fn passes(
    gpu: &Arc<Gpu>,
    layout: &ViewLayout,
    lighting: &LightingBuffer,
) -> Result<Vec<Box<dyn ScenePass>>, PipelineError> {
    let group = || ViewGroup::new(layout, lighting);
    let sun = SunMap {
        gpu: gpu.clone(),
        atlas: None,
        active: None,
        views: [group()?, group()?, group()?, group()?],
        casters: std::array::from_fn(|_| DrawList::new(gpu)),
    };
    let rain = RainMap {
        gpu: gpu.clone(),
        map: None,
        drawn: None,
        redraw: false,
        count: 0,
        view: group()?,
        casters: DrawList::new(gpu),
    };
    Ok(vec![Box::new(sun), Box::new(rain)])
}

fn ensure(image: &mut Option<TextureView>, gpu: &Gpu, size: u32, label: &str) -> Option<TextureView> {
    if image.as_ref().is_none_or(|view| view.texture().width() != size) {
        *image = None;
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC;
        *image = texture(gpu, label, [size; 2], DEPTH_FORMAT, usage);
    }
    image.clone()
}

fn begin<'a>(encoder: &'a mut CommandEncoder, target: &TextureView, name: &str) -> RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(name),
        color_attachments: &[],
        depth_stencil_attachment: Some(depth_attachment(target, true)),
        ..Default::default()
    })
}

fn write(view: &ViewGroup, gpu: &Gpu, camera: &Camera, frame: &SceneParams) {
    let mut params = *frame;
    params.view = camera.view;
    params.projection = camera.projection;
    params.shadow_texture = 0;
    params.rain_texture = 0;
    params.camera_clip = Vector4::ZERO;
    view.write(gpu, &params);
}

struct SunMap {
    gpu: Arc<Gpu>,
    atlas: Option<TextureView>,
    active: Option<Cascades>,
    views: [ViewGroup; 4],
    casters: [DrawList; 4],
}

impl ScenePass for SunMap {
    fn name(&self) -> &'static str {
        "Sun shadows"
    }

    fn prepare(&mut self, frame: &mut Frame, scene: &RenderScene, textures: &mut ViewTextures) {
        self.active = None;
        let Some(request) = frame.shadows() else { return };
        let settings = frame.input.settings;
        // Use the original projection, before temporal jitter.
        let Some(cascades) = Cascades::new(
            &frame.input.view.drawn_view,
            &frame.projection,
            request,
            settings.Viewport_Shadow_Resolution,
            self.gpu.device.limits().max_texture_dimension_2d,
        ) else {
            return;
        };
        let frusta = cascades.cameras.iter().map(Camera::frustum).collect::<Vec<_>>();
        scene.list_shadow_casters(&frusta, settings.Viewport_Enable_Culling, &mut self.casters);
        if self.casters.iter().all(|queue| queue.is_empty(Part::All)) {
            return;
        }
        let Some(atlas) = ensure(&mut self.atlas, &self.gpu, cascades.resolution * 2, "Sun shadows") else { return };
        textures.shadow_map = Some(atlas);
        cascades.write(request, settings.Viewport_Shadow_Bias_Scale, &mut frame.params);
        let ends = frame.params.shadow_splits;
        frame.depth.cascade_count = frame.params.shadow_cascade_count;
        frame.depth.ends = [ends.x, ends.y, ends.z, ends.w];
        self.active = Some(cascades);
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        let (Some(atlas), Some(cascades)) = (&self.atlas, &self.active) else { return };
        let mut pass = begin(draw.encoder, atlas, self.name());
        let size = cascades.resolution;
        for (i, camera) in cascades.cameras.iter().enumerate() {
            let view = &self.views[i];
            write(view, &self.gpu, camera, &draw.frame.params);
            let x = i as u32 % 2 * size;
            let y = i as u32 / 2 * size;
            pass.set_viewport(x as f32, y as f32, size as f32, size as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, size, size);
            pass.set_bind_group(0, view.group(), &[]);
            self.casters[i].record(&mut pass, draw.groups, Part::All);
        }
    }
}

struct RainMap {
    gpu: Arc<Gpu>,
    map: Option<TextureView>,
    drawn: Option<(Camera, u64)>,
    redraw: bool,
    count: u32,
    view: ViewGroup,
    casters: DrawList,
}

impl ScenePass for RainMap {
    fn name(&self) -> &'static str {
        "Rain occlusion"
    }

    fn prepare(&mut self, frame: &mut Frame, scene: &RenderScene, textures: &mut ViewTextures) {
        self.redraw = false;
        if !frame.needs_rain_map() {
            return;
        }
        let signature = scene.shadow_caster_signature();
        let eye = frame.input.view.position;
        if self.drawn.as_ref().is_none_or(|(camera, old)| signature != *old || camera.center.distance(eye) > 32.0) {
            let camera = Camera::rain(eye);
            scene.list_shadow_casters(
                &[camera.frustum()],
                frame.input.settings.Viewport_Enable_Culling,
                std::slice::from_mut(&mut self.casters),
            );
            if self.casters.is_empty(Part::All) {
                self.drawn = None;
                return;
            }
            // This renderer draws the submitted list in this same frame. No stale queues have to be drained.
            if ensure(&mut self.map, &self.gpu, RAIN_SIZE, "Rain occlusion").is_none() {
                return;
            }
            self.drawn = Some((camera, signature));
            self.redraw = true;
            self.count = self.count.saturating_add(1);
        }
        let Some((camera, _)) = self.drawn else { return };
        textures.rain_map = self.map.clone();
        frame.depth.rain = Some(([camera.center.x, camera.center.z], self.count));
        frame.params.rain_texture = 1;
        frame.params.rain_matrix = camera.lookup();
        frame.params.rain_depth_scale = camera.depth_scale;
        frame.params.rain_texel_size = camera.texel;
        frame.params.rain_map_size = RAIN_SIZE as f32;
    }

    fn report(&self, frame: &Frame, look: &mut crate::scene_pipeline::FrameLook) {
        if frame.params.rain_texture == 1 {
            look.rain = self.drawn.as_ref().map(|(camera, _)| (camera.center, self.casters.draws()));
        }
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        if !self.redraw {
            return;
        }
        let (Some(map), Some((camera, _))) = (&self.map, &self.drawn) else { return };
        write(&self.view, &self.gpu, camera, &draw.frame.params);
        let mut pass = begin(draw.encoder, map, self.name());
        pass.set_bind_group(0, self.view.group(), &[]);
        self.casters.record(&mut pass, draw.groups, Part::All);
    }
}
