//! Screen space reflections. A mip pyramid retains the signed HDR scene values and
//! a separate half-size trace carries confidence as its alpha channel.
use sb_io::Matrix4x4;
use wgpu::{
    BindingResource::{Sampler as BoundSampler, TextureView as BoundTexture},
    Extent3d, FilterMode, MipmapFilterMode, Sampler, SamplerDescriptor, TextureDescriptor, TextureDimension,
    TextureUsages, TextureView, TextureViewDescriptor,
};

use super::super::super::{Addition, Frame, PipelineError, PostDraw, PostPass, POST_FORMAT};
use super::super::gpu::{Screen, Uniform, FETCH, IMAGE, LINEAR, UNIFORM};
use super::{half, matrix, vector, Inspection, Targets, DEPTH};
use crate::scene_core::SceneResources;

const NAME: &str = "Ssr";

struct Pyramid {
    size: [u32; 2],
    mips: TextureView,
    levels: Vec<TextureView>,
    last: u32,
}

impl Pyramid {
    fn new(resources: &SceneResources, size: [u32; 2]) -> Option<Self> {
        // The full-resolution input itself supplies level zero. Keep the next seven levels.
        let last = size[0].max(size[1]).ilog2().min(7);
        let count = last.max(1);
        let [width, height] = half(size);
        let texture = resources.gpu.create_texture(&TextureDescriptor {
            label: Some("reflection source"),
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: count,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: POST_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })?;
        let mips = texture.create_view(&Default::default());
        let levels = (0..count)
            .map(|i| {
                texture.create_view(&TextureViewDescriptor {
                    base_mip_level: i,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Some(Self { size, mips, levels, last })
    }
}

pub struct Reflection {
    downsample: Screen,
    trace: Screen,
    sampler: Sampler,
    params: [Uniform<15>; 2],
    pyramid: Option<Pyramid>,
    targets: Targets,
    inspection: Inspection,
}

impl Reflection {
    pub fn new(resources: &SceneResources, inspection: &Inspection) -> Result<Self, PipelineError> {
        let types = [UNIFORM, IMAGE, FETCH, FETCH, IMAGE, IMAGE, LINEAR, DEPTH];
        let sampler = resources.gpu.device.create_sampler(&SamplerDescriptor {
            label: Some("reflection trilinear"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            downsample: Screen::new(resources, "Downsample", &[IMAGE, LINEAR], POST_FORMAT)?,
            trace: Screen::new(resources, NAME, &types, POST_FORMAT)?,
            sampler,
            params: [Uniform::new(resources, NAME)?, Uniform::new(resources, NAME)?],
            pyramid: None,
            targets: Targets::default(),
            inspection: inspection.clone(),
        })
    }
}

fn params(frame: &Frame, last: u32) -> [[f32; 4]; 15] {
    let config = frame.lighting.map(|l| l.post_effects.ssr).unwrap_or_default();
    let projection = frame.params.projection;
    let view_projection = frame.params.view * projection;
    let inverse = matrix(view_projection.invert().unwrap_or(Matrix4x4::IDENTITY));
    let at = matrix(view_projection);
    let pixel = frame.size[1] as f32 / 1080.0;
    let strength = frame.input.settings.Viewport_Post_Ssr_Strength.max(0.0);
    [
        inverse[0],
        inverse[1],
        inverse[2],
        inverse[3],
        at[0],
        at[1],
        at[2],
        at[3],
        [0.0, config.shininess_reject_threshold, config.fresnel_reject_threshold, config.fade_to_viewer_start],
        [
            config.step_scale_min.max(0.5) * pixel,
            config.step_scale_max.max(config.step_scale_min) * pixel,
            config.depth_fade_range.max(0.1),
            config.crack_detect_factor.max(1.0),
        ],
        [config.mip_scale, config.mip_offset, last as f32, config.depth_reject_threshold],
        [projection.m33, projection.m43, projection.m34, 0.0],
        vector(frame.params.eye_position),
        [frame.size[0] as f32, frame.size[1] as f32, 0.0, 0.0],
        [strength, 0.0, 0.0, 0.0],
    ]
}

impl PostPass for Reflection {
    fn name(&self) -> &'static str {
        "SSR"
    }

    fn begin_frame(&mut self) {
        *self.inspection.trace.lock() = None;
    }

    fn is_active(&self, frame: &Frame) -> bool {
        frame.input.settings.Viewport_Post_Ssr
            && !frame.is_orthographic
            && frame.lighting.is_none_or(|l| l.post_effects.ssr.is_enabled)
    }

    fn prepare(&mut self, resources: &SceneResources, frame: &Frame) -> bool {
        if self.pyramid.as_ref().is_none_or(|p| p.size != frame.size) {
            self.pyramid = Pyramid::new(resources, frame.size);
        }
        self.pyramid.is_some() && self.targets.ensure(resources, NAME, half(frame.size), &[POST_FORMAT])
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let pyramid = self.pyramid.as_ref()?;
        // Veldrid's BlitDownsample blits level zero into *each* smaller level.
        // Chaining the filters would blur rough reflections a second time.
        let inputs = [BoundTexture(draw.source), BoundSampler(&self.sampler)];
        for level in &pyramid.levels {
            self.downsample.draw(draw.encoder, draw.resources, &inputs, level);
        }
        let trace = &self.targets.views[0];
        let scene = draw.target;
        let steps = [(scene.reflection(), trace, self.targets.size), (trace, draw.destination?, scene.size)];
        let mut data = params(draw.frame, pyramid.last);
        for (i, (read, write, size)) in steps.into_iter().enumerate() {
            data[8][0] = i as f32;
            data[13][2] = size[0] as f32;
            data[13][3] = size[1] as f32;
            let inputs = [
                self.params[i].set(draw.resources, data),
                BoundTexture(&pyramid.mips),
                BoundTexture(scene.surface()),
                BoundTexture(scene.reflection()),
                BoundTexture(draw.source),
                BoundTexture(read),
                BoundSampler(&self.sampler),
                BoundTexture(scene.depth_copy().unwrap_or(&scene.depth)),
            ];
            self.trace.draw(draw.encoder, draw.resources, &inputs, write);
        }
        *self.inspection.trace.lock() = Some(trace.clone());
        None
    }
}
