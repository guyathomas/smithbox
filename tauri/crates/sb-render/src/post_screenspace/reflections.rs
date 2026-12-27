use sb_io::{Matrix4x4, Vector4};
use wgpu::{BindingResource, Sampler, TextureUsages, TextureView, TextureViewDescriptor};

use super::{floats, half, three, REFERENCE_HEIGHT};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{
    create_texture, record, smooth_sampler, texture_with_levels, Addition, Frame, FullScreenPass, LightingProfile,
    PipelineError, PostDraw, PostPass, Slot, Ssr, StepParams, POST_FORMAT,
};

record! {
    /// `screenReflectionsParams` of `ScreenReflections.wgsl`
    pub struct ScreenReflectionsParams {
        clip_to_world: Matrix4x4,
        world_to_clip: Matrix4x4,
        depth_parts: Vector4,
        eye: [f32; 3],
        step: u32,
        shininess_reject: f32,
        fresnel_reject: f32,
        depth_reject: f32,
        towards_viewer: f32,
        step_min: f32,
        step_max: f32,
        ray_length: f32,
        crack_factor: f32,
        mip_scale: f32,
        mip_offset: f32,
        last_mip: f32,
        strength: f32,
        size: [f32; 2],
        _rest: [f32; 2],
    }
}

/// What a draw does. The numbers are those of `ScreenReflections.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Step {
    Shrink = 0,
    Trace = 1,
    Composite = 2,
}

/// Besides the picture itself
const MAX_LEVELS: u32 = 7;

/// Reflects what is on the screen, where a surface is glossy enough for it. Elsewhere, and where a ray finds nothing, the reflection of the
/// environment stays.
pub struct ScreenReflections {
    pass: FullScreenPass,
    sampler: Sampler,
    params: StepParams,
    textures: Option<Textures>,
}

struct Textures {
    /// Of the picture
    size: [u32; 2],
    /// The picture from half the size on. None for one of a single pixel.
    smaller: Option<Smaller>,
    /// Of half the size
    traced: TextureView,
}

struct Smaller {
    levels: Vec<TextureView>,
    all: TextureView,
}

struct Draw<'a> {
    step: Step,
    target: &'a TextureView,
    smaller: &'a TextureView,
    traced: &'a TextureView,
}

impl ScreenReflections {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let slots = [
            Slot::Params,
            Slot::Pixels,
            Slot::Pixels,
            Slot::Pixels,
            Slot::Smooth,
            Slot::Smooth,
            Slot::Smooth,
            Slot::Sampler,
        ];
        Ok(Self {
            pass: FullScreenPass::new(resources, "ScreenReflections", &slots, POST_FORMAT)?,
            sampler: smooth_sampler(gpu),
            params: StepParams::new(gpu, "params of the reflections", MAX_LEVELS as usize + 2)?,
            textures: None,
        })
    }

    /// Off without a lighting where a game has none
    fn settings(frame: &Frame) -> Ssr {
        let default = || LightingProfile::of(frame.input.game).default_effects().ssr;
        frame.lighting.map_or_else(default, |lighting| lighting.post_effects.ssr)
    }

    /// False without memory for them
    fn resize(&mut self, resources: &SceneResources, size: [u32; 2]) -> bool {
        if self.textures.as_ref().is_none_or(|textures| textures.size != size) {
            self.textures = None;
            self.textures = Textures::new(resources, size);
        }
        self.textures.is_some()
    }
}

impl Textures {
    fn new(resources: &SceneResources, size: [u32; 2]) -> Option<Self> {
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let gpu = &resources.gpu;
        let traced = create_texture(gpu, "traced reflections", half(size), POST_FORMAT, usage)?;
        let count = size[0].max(size[1]).ilog2().min(MAX_LEVELS);
        let mut smaller = None;
        if count > 0 {
            let texture = texture_with_levels(gpu, "smaller pictures", half(size), count, POST_FORMAT, usage)?;
            let level = |level| {
                texture.create_view(&TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            };
            let levels = (0..count).map(level).collect();
            smaller = Some(Smaller { levels, all: texture.create_view(&Default::default()) });
        }
        Some(Self { size, smaller, traced })
    }
}

fn params(frame: &Frame, levels: usize) -> ScreenReflectionsParams {
    let ssr = ScreenReflections::settings(frame);
    let pixels = frame.size[1] as f32 / REFERENCE_HEIGHT;
    ScreenReflectionsParams {
        clip_to_world: frame.clip_to_world(),
        world_to_clip: frame.params.view * frame.params.projection,
        depth_parts: frame.depth_parts(),
        eye: three(frame.params.eye_position.xyz()),
        step: 0,
        shininess_reject: ssr.shininess_reject_threshold,
        fresnel_reject: ssr.fresnel_reject_threshold,
        depth_reject: ssr.depth_reject_threshold,
        towards_viewer: ssr.fade_to_viewer_start,
        step_min: ssr.step_scale_min.max(0.5) * pixels,
        step_max: ssr.step_scale_max.max(ssr.step_scale_min) * pixels,
        ray_length: ssr.depth_fade_range.max(0.1),
        crack_factor: ssr.crack_detect_factor.max(1.0),
        mip_scale: ssr.mip_scale,
        mip_offset: ssr.mip_offset,
        last_mip: levels as f32,
        strength: frame.input.settings.Viewport_Post_Ssr_Strength.max(0.0),
        size: floats(frame.size),
        _rest: [0.0; 2],
    }
}

impl PostPass for ScreenReflections {
    fn name(&self) -> &'static str {
        "SSR"
    }

    fn is_active(&self, frame: &Frame) -> bool {
        // Rays begin at the eye, which an orthographic view hasn't got
        frame.input.settings.Viewport_Post_Ssr && !frame.is_orthographic && Self::settings(frame).is_enabled
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let destination = draw.destination?;
        if !self.resize(draw.resources, draw.frame.size) {
            draw.pass_on();
            return None;
        }
        let Textures { smaller, traced, .. } = self.textures.as_ref()?;
        // Where a step has none, the picture is bound
        let none = draw.source;
        let levels = smaller.as_ref().map_or(&[][..], |smaller| &smaller.levels);
        let smaller = smaller.as_ref().map_or(none, |smaller| &smaller.all);
        let shrink = |target| Draw { step: Step::Shrink, target, smaller: none, traced: none };
        let mut draws: Vec<_> = levels.iter().map(shrink).collect();
        draws.push(Draw { step: Step::Trace, target: traced, smaller, traced: none });
        draws.push(Draw { step: Step::Composite, target: destination, smaller, traced });

        let params = params(draw.frame, levels.len());
        let depth = draw.depth().clone();
        for (number, Draw { step, target, smaller, traced }) in draws.into_iter().enumerate() {
            let gpu = &draw.resources.gpu;
            let params = ScreenReflectionsParams { step: step as u32, ..params };
            let (surface, environment) = (draw.target.surface(), draw.target.reflection());
            let views = [&depth, surface, environment, draw.source, smaller, traced];
            let mut bound = vec![self.params.write(gpu, number, &params)];
            bound.extend(views.map(BindingResource::TextureView));
            bound.push(BindingResource::Sampler(&self.sampler));
            self.pass.draw(draw.encoder, gpu, &bound, target);
        }
        draw.found.reflections = Some(traced.clone());
        None
    }
}
