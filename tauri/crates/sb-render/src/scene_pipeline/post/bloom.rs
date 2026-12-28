//! Both effects use the same chain of progressively smaller textures. Bloom thresholds the
//! exposed scene and halves each coarser level's weight. Glow starts at the emissive attachment.
use wgpu::{BindingResource, Buffer, Sampler, TextureUsages, TextureView};

use super::super::{
    target::texture, Addition, Frame, LightingProfile, PipelineError, PostDraw, PostKind, PostPass, POST_FORMAT,
};
use super::exposure;
use super::gpu::{sampler, Screen, Uniform, IMAGE, LINEAR, READ, UNIFORM};
use crate::scene_core::SceneResources;

const MAX_LEVELS: i32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Bloom,
    Glow,
}

struct Shape {
    levels: usize,
    settings: [f32; 4],
    shape: [f32; 4],
}

impl Source {
    fn config(self, frame: &Frame) -> Option<Shape> {
        let viewport = frame.input.settings;
        let effects = &frame.lighting?.post_effects;
        match self {
            Self::Glow => {
                let glow = effects.glow;
                let levels = glow.num_levels.clamp(1, MAX_LEVELS);
                let radius = (glow.blur_sample_scale * glow.blur_smoothness).max(0.0);
                let alpha = (glow.blur_rgb_scale * viewport.Viewport_Post_Glow_Strength).max(0.0);
                (viewport.Viewport_Post_Glow && glow.is_enabled && frame.can_glow).then_some(Shape {
                    levels: levels as usize,
                    settings: [0.0, 0.0, 1.0, 1.0],
                    shape: [0.0, radius, alpha, 1.0 / levels as f32],
                })
            }
            Self::Bloom => {
                let bloom = effects.bloom;
                let levels = bloom.num_levels.clamp(1, MAX_LEVELS);
                let scale = LightingProfile::of(frame.input.game).bloom_scale * viewport.Viewport_Post_Bloom_Strength;
                let weight = (1.0 - 0.5_f32.powi(levels)) / 0.5;
                (viewport.Viewport_Post_Bloom && bloom.is_enabled).then_some(Shape {
                    levels: levels as usize,
                    settings: [0.0, bloom.threshold, 0.5, bloom.luminance],
                    shape: [
                        bloom.saturate_control,
                        bloom.gaussian_radius_scale.max(0.0),
                        (bloom.alpha * scale).max(0.0),
                        1.0 / weight,
                    ],
                })
            }
        }
    }
}

struct Levels {
    size: [u32; 2],
    down: Vec<TextureView>,
    up: Vec<TextureView>,
}

impl Levels {
    fn new(resources: &SceneResources, size: [u32; 2], count: usize) -> Option<Self> {
        let make = |index: usize| {
            let dimensions = size.map(|v| (v >> (index + 1)).max(1));
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            texture(&resources.gpu, "glare", dimensions, POST_FORMAT, usage)
        };
        Some(Self {
            size,
            down: (0..count).map(make).collect::<Option<_>>()?,
            up: (0..count - 1).map(make).collect::<Option<_>>()?,
        })
    }
}

pub struct Filter {
    source: Source,
    screen: Screen,
    params: Vec<Uniform<3>>,
    sampler: Sampler,
    meter: Buffer,
    levels: Option<Levels>,
}

impl Filter {
    pub fn new(resources: &SceneResources, meter: &Buffer, source: Source) -> Result<Self, PipelineError> {
        let name = "Bloom";
        let params = (0..MAX_LEVELS * 2).map(|_| Uniform::new(resources, name)).collect::<Result<_, _>>()?;
        Ok(Self {
            source,
            screen: Screen::new(resources, name, &[UNIFORM, IMAGE, IMAGE, LINEAR, READ], POST_FORMAT)?,
            params,
            sampler: sampler(resources),
            meter: meter.clone(),
            levels: None,
        })
    }
}

impl PostPass for Filter {
    fn name(&self) -> &'static str {
        match self.source {
            Source::Bloom => "Bloom",
            Source::Glow => "Glow",
        }
    }
    fn kind(&self) -> PostKind {
        PostKind::Adds
    }
    fn is_active(&self, frame: &Frame) -> bool {
        self.source.config(frame).is_some()
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let config = self.source.config(draw.frame)?;
        let size = draw.frame.size;
        if self.levels.as_ref().is_none_or(|levels| levels.size != size || levels.down.len() != config.levels) {
            self.levels = None;
            self.levels = Levels::new(draw.resources, size, config.levels);
        }
        let auto = if exposure::enabled(draw.frame) { 1.0 } else { 0.0 };
        let mut index = 0;
        let mut step = |mode: u8, a: &TextureView, b: &TextureView, out: &TextureView| {
            let mut settings = config.settings;
            settings[0] = mode as f32;
            let target = [out.texture().width() as f32, out.texture().height() as f32, auto, 0.0];
            let inputs = [
                self.params[index].set(draw.resources, [settings, config.shape, target]),
                BindingResource::TextureView(a),
                BindingResource::TextureView(b),
                BindingResource::Sampler(&self.sampler),
                self.meter.as_entire_binding(),
            ];
            self.screen.draw(draw.encoder, draw.resources, &inputs, out);
            index += 1;
        };
        let Some(levels) = &self.levels else {
            // An allocation failed. A pass with a destination still owes the chain a complete picture.
            if let Some(out) = draw.destination {
                step(4, draw.source, draw.source, out);
            }
            return None;
        };
        let mut below = match self.source {
            Source::Bloom => draw.source,
            Source::Glow => draw.target.glow(),
        };
        for (i, level) in levels.down.iter().enumerate() {
            let threshold = i == 0 && self.source == Source::Bloom;
            step(u8::from(!threshold), below, below, level);
            below = level;
        }
        for (i, level) in levels.up.iter().enumerate().rev() {
            step(2, &levels.down[i], below, level);
            below = level;
        }
        if let Some(out) = draw.destination {
            step(3, draw.source, below, out);
            None
        } else {
            Some(Addition { texture: below.clone(), scale: config.shape[2] * config.shape[3] })
        }
    }
}
