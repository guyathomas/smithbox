use wgpu::{BindingResource, Buffer, BufferBinding, BufferUsages, Sampler, TextureUsages, TextureView};

use crate::scene_core::SceneResources;
use crate::scene_pipeline::{
    create_buffer, create_texture, record, smooth_sampler, Addition, Frame, FullScreenPass, LightingProfile,
    PipelineError, PostDraw, PostKind, PostPass, Record, Slot, POST_FORMAT,
};

record! {
    /// `bloomParams` of `Bloom.wgsl`
    pub struct BloomParams {
        step: u32,
        threshold: f32,
        luminance: f32,
        saturate_control: f32,
        /// How much of a smaller level is added to the one above
        level_weight: f32,
        radius: f32,
        /// How much of the sum is added to the picture
        strength: f32,
        _rest: f32,
        /// The size of a pixel of the texture that is filtered
        texel: [f32; 2],
        /// Of the picture that is drawn
        size: [f32; 2],
    }
}

/// What a draw does. The numbers are those of `Bloom.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Step {
    /// The scene into the first level, only what is bright
    Prefilter = 0,
    /// A level into the next
    Downsample = 1,
    /// The sum of the smaller levels and this one
    Upsample = 2,
    /// The picture with the sum
    Composite = 3,
}

const MAX_LEVELS: usize = 8;
/// So far apart that a uniform can begin there on every card
const STRIDE: u64 = 256;

/// The light around what is bright, or around what gives off light: the picture is halved a few times, and the sizes are added up again
/// from the smallest, each spread a little.
pub struct Bloom {
    is_glow: bool,
    pass: FullScreenPass,
    sampler: Sampler,
    /// For each draw
    params: Buffer,
    levels: Option<Levels>,
}

struct Levels {
    /// Of the picture
    size: [u32; 2],
    /// Each has half the size of the one before
    down: Vec<TextureView>,
    /// `down` with the light of all smaller ones. The smallest has none.
    up: Vec<TextureView>,
}

struct Draw<'a> {
    step: Step,
    target: &'a TextureView,
    a: &'a TextureView,
    b: &'a TextureView,
}

impl Bloom {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        Self::of(resources, false)
    }

    /// Of the light that surfaces give off themselves. The game calls it a filter of its own.
    pub fn of_glow(resources: &SceneResources) -> Result<Self, PipelineError> {
        Self::of(resources, true)
    }

    fn of(resources: &SceneResources, is_glow: bool) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let slots = [Slot::Params, Slot::Params, Slot::Smooth, Slot::Smooth, Slot::Sampler];
        let size = STRIDE * 2 * MAX_LEVELS as u64;
        Ok(Self {
            is_glow,
            pass: FullScreenPass::new(resources, "Bloom", &slots, POST_FORMAT)?,
            sampler: smooth_sampler(gpu),
            params: create_buffer(gpu, "params of the bloom", size, BufferUsages::UNIFORM)?,
            levels: None,
        })
    }

    /// How many levels, and what is the same for all draws
    fn settings(&self, frame: &Frame) -> Option<(usize, BloomParams)> {
        let effects = &frame.lighting?.post_effects;
        let settings = frame.input.settings;
        let levels = |count: i32| count.clamp(1, MAX_LEVELS as i32);
        let plain = BloomParams {
            step: 0,
            threshold: 0.0,
            luminance: 1.0,
            saturate_control: 0.0,
            level_weight: 1.0,
            radius: 1.0,
            strength: 0.0,
            _rest: 0.0,
            texel: [0.0; 2],
            size: [0.0; 2],
        };
        if self.is_glow {
            let glow = &effects.glow;
            if !glow.is_enabled || !settings.Viewport_Post_Glow || !frame.can_glow {
                return None;
            }
            // Matched to the game by eye, where `final_color_scale` made it far too bright
            let levels = levels(glow.num_levels);
            let params = BloomParams {
                radius: (glow.blur_sample_scale * glow.blur_smoothness).max(0.0),
                strength: (glow.blur_rgb_scale * settings.Viewport_Post_Glow_Strength).max(0.0) / levels as f32,
                ..plain
            };
            return Some((levels as usize, params));
        }
        let bloom = &effects.bloom;
        if !bloom.is_enabled || !settings.Viewport_Post_Bloom {
            return None;
        }
        // As in the game. How it scales the sum isn't known, so an even area gets as much light as `alpha` says.
        const LEVEL_WEIGHT: f32 = 0.5;
        let levels = levels(bloom.num_levels);
        let weights = (1.0 - LEVEL_WEIGHT.powi(levels)) / (1.0 - LEVEL_WEIGHT);
        let scale = LightingProfile::of(frame.input.game).bloom_scale * settings.Viewport_Post_Bloom_Strength;
        let params = BloomParams {
            threshold: bloom.threshold,
            luminance: bloom.luminance,
            saturate_control: bloom.saturate_control,
            level_weight: LEVEL_WEIGHT,
            radius: bloom.gaussian_radius_scale.max(0.0),
            strength: (bloom.alpha * scale).max(0.0) / weights,
            ..plain
        };
        Some((levels as usize, params))
    }

    /// False without memory for them
    fn resize(&mut self, resources: &SceneResources, size: [u32; 2], count: usize) -> bool {
        if self.levels.as_ref().is_some_and(|levels| levels.size == size && levels.down.len() == count) {
            return true;
        }
        self.levels = None;
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let make = |level: usize| {
            let size = size.map(|length| (length >> (level + 1)).max(1));
            create_texture(&resources.gpu, "level of the bloom", size, POST_FORMAT, usage)
        };
        let down: Option<Vec<_>> = (0..count).map(make).collect();
        let up: Option<Vec<_>> = (0..count - 1).map(make).collect();
        self.levels = down.zip(up).map(|(down, up)| Levels { size, down, up });
        self.levels.is_some()
    }
}

impl PostPass for Bloom {
    fn name(&self) -> &'static str {
        if self.is_glow {
            "Glow"
        } else {
            "Bloom"
        }
    }

    fn kind(&self) -> PostKind {
        PostKind::Adds
    }

    fn is_active(&self, frame: &Frame) -> bool {
        self.settings(frame).is_some()
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let (count, mut params) = self.settings(draw.frame)?;
        if !self.resize(draw.resources, draw.frame.size, count) {
            params.strength = 0.0;
        }
        let nothing = Levels { size: [0; 2], down: vec![draw.source.clone()], up: Vec::new() };
        let has_levels = self.levels.is_some();
        let Levels { down, up, .. } = self.levels.as_ref().unwrap_or(&nothing);

        let mut draws = Vec::new();
        if has_levels {
            // What glows has no threshold
            let (step, from) =
                if self.is_glow { (Step::Downsample, draw.target.glow()) } else { (Step::Prefilter, draw.source) };
            draws.push(Draw { step, target: &down[0], a: from, b: from });
            draws.extend(down.windows(2).map(|pair| Draw {
                step: Step::Downsample,
                target: &pair[1],
                a: &pair[0],
                b: &pair[0],
            }));
        }
        let mut below = &down[down.len() - 1];
        for (own, target) in down.iter().zip(up).rev() {
            draws.push(Draw { step: Step::Upsample, target, a: own, b: below });
            below = target;
        }
        if let Some(target) = draw.destination {
            draws.push(Draw { step: Step::Composite, target, a: draw.source, b: below });
        }

        let gpu = &draw.resources.gpu;
        let length = |view: &TextureView| [view.texture().width(), view.texture().height()].map(|length| length as f32);
        for (offset, Draw { step, target, a, b }) in (0..).step_by(STRIDE as usize).zip(&draws) {
            let texel = length(b).map(|length| 1.0 / length);
            let params = BloomParams { step: *step as u32, texel, size: length(target), ..params };
            gpu.queue.write_buffer(&self.params, offset, &params.to_bytes());
            let size = wgpu::BufferSize::new(BloomParams::SIZE);
            let bound = [
                BindingResource::Buffer(BufferBinding { buffer: &self.params, offset, size }),
                draw.found.exposure.as_entire_binding(),
                BindingResource::TextureView(a),
                BindingResource::TextureView(b),
                BindingResource::Sampler(&self.sampler),
            ];
            self.pass.draw(draw.encoder, gpu, &bound, target);
        }
        let is_left = draw.destination.is_none() && has_levels;
        is_left.then(|| Addition { texture: below.clone(), scale: params.strength })
    }
}
