use sb_io::{Matrix4x4, Vector4};
use wgpu::{BindingResource, Sampler, TextureUsages, TextureView};

use super::{floats, three};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{
    create_texture, record, smooth_sampler, Addition, AntiAlias, Frame, FullScreenPass, LightingProfile, PipelineError,
    PostDraw, PostPass, Slot, StepParams, POST_FORMAT,
};

record! {
    /// `temporalSmoothingParams` of `TemporalSmoothing.wgsl`
    pub struct TemporalSmoothingParams {
        clip_to_world: Matrix4x4,
        previous_world_to_clip: Matrix4x4,
        depth_parts: Vector4,
        borders: [f32; 3],
        feedback: f32,
        cancel: Vector4,
        size: [f32; 2],
        jitter: [f32; 2],
        sharpen_intensity: f32,
        sharpen_range: f32,
        has_history: u32,
        has_previous_depth: u32,
    }
}

/// The `kind` of [`AntiAlias`] that is this one
const TEMPORAL: i32 = 5;

/// So little of a frame is left once so many others were mixed in that nobody sees it
const LEFT: f32 = 0.02;
/// More than two seconds would only cost power
const MOST_FRAMES: u32 = 120;

/// The anti-aliasing of the newer games. The picture gets better over some frames, so it asks for them after each change.
pub struct TemporalSmoothing {
    pass: FullScreenPass,
    sampler: Sampler,
    params: StepParams,
    histories: Option<Histories>,
    /// Of the last frame, if this ran in it
    before: Option<Matrix4x4>,
    /// Of this frame
    now: Option<Matrix4x4>,
    /// How many more frames the picture gets better in
    left: u32,
}

/// What the frames so far have made, and where the next one is written. They take turns.
struct Histories {
    size: [u32; 2],
    textures: [TextureView; 2],
    next: usize,
}

impl TemporalSmoothing {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let slots = [Slot::Params, Slot::Pixels, Slot::Smooth, Slot::Pixels, Slot::Pixels, Slot::Sampler];
        Ok(Self {
            pass: FullScreenPass::with_targets(resources, "TemporalSmoothing", &slots, &[POST_FORMAT; 2])?,
            sampler: smooth_sampler(gpu),
            params: StepParams::new(gpu, "params of the temporal smoothing", 1)?,
            histories: None,
            before: None,
            now: None,
            left: 0,
        })
    }

    /// Of another kind without a lighting where a game doesn't have this one
    fn settings(frame: &Frame) -> AntiAlias {
        let default = || LightingProfile::of(frame.input.game).default_effects().anti_alias;
        frame.lighting.map_or_else(default, |lighting| lighting.post_effects.anti_alias)
    }

    /// False without memory for them
    fn resize(&mut self, resources: &SceneResources, size: [u32; 2]) -> bool {
        if self.histories.as_ref().is_some_and(|histories| histories.size == size) {
            return true;
        }
        self.histories = None;
        // What is in one of another size can't be used
        self.before = None;
        let make = || {
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            create_texture(&resources.gpu, "frames before", size, POST_FORMAT, usage)
        };
        self.histories = make().zip(make()).map(|(a, b)| Histories { size, textures: [a, b], next: 0 });
        self.histories.is_some()
    }

    fn params(&self, frame: &Frame, world_to_clip: &Matrix4x4, has_previous_depth: bool) -> TemporalSmoothingParams {
        let settings = Self::settings(frame);
        TemporalSmoothingParams {
            clip_to_world: world_to_clip.invert().unwrap_or_default(),
            previous_world_to_clip: self.before.unwrap_or_default(),
            depth_parts: frame.depth_parts(),
            borders: three(settings.border_depth),
            feedback: settings.feedback_weight.clamp(0.0, 0.99),
            cancel: settings.cancel_by_depth,
            size: floats(frame.size),
            jitter: jitter_of(frame),
            sharpen_intensity: settings.sharpen_intensity.max(0.0),
            sharpen_range: settings.sharpen_range_min.abs().max(settings.sharpen_range_max.abs()),
            has_history: self.before.is_some().into(),
            has_previous_depth: (self.before.is_some() && has_previous_depth).into(),
        }
    }
}

/// How many pixels the two projections are apart, to the right and down
fn jitter_of(frame: &Frame) -> [f32; 2] {
    let (moved, plain) = (&frame.params.projection, &frame.projection);
    let [x, y] = if frame.is_orthographic {
        [moved.m41 - plain.m41, moved.m42 - plain.m42]
    } else {
        [(moved.m31 - plain.m31) / plain.m34, (moved.m32 - plain.m32) / plain.m34]
    };
    let [width, height] = floats(frame.size);
    [x * width * 0.5, -y * height * 0.5]
}

/// How many frames after a change the picture still gets better
fn frames(settings: &AntiAlias) -> u32 {
    let needed = LEFT.log2() / settings.feedback_weight.clamp(0.0, 0.99).log2();
    // All parts of a pixel are seen equally often
    let round = settings.jitter_count.clamp(1, MOST_FRAMES as i32) as u32;
    (needed.ceil() as u32).clamp(1, MOST_FRAMES).next_multiple_of(round)
}

impl PostPass for TemporalSmoothing {
    fn name(&self) -> &'static str {
        "TAA"
    }

    fn begin_frame(&mut self, _frame: &Frame) {
        self.before = self.now.take();
    }

    fn is_active(&self, frame: &Frame) -> bool {
        let settings = Self::settings(frame);
        frame.input.settings.Viewport_Post_Taa && settings.is_enabled && settings.kind == TEMPORAL
    }

    fn needs_jitter(&self) -> bool {
        true
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let destination = draw.destination?;
        if !self.resize(draw.resources, draw.frame.size) {
            draw.pass_on();
            return None;
        }
        let world_to_clip = draw.frame.params.view * draw.frame.projection;
        let previous_depth = draw.target.previous_depth_copy();
        let params = self.params(draw.frame, &world_to_clip, previous_depth.is_some());
        let depth = draw.depth().clone();
        let Histories { textures, next, .. } = self.histories.as_mut()?;
        let gpu = &draw.resources.gpu;
        let bound = [
            self.params.write(gpu, 0, &params),
            BindingResource::TextureView(draw.source),
            BindingResource::TextureView(&textures[*next ^ 1]),
            BindingResource::TextureView(&depth),
            BindingResource::TextureView(previous_depth.unwrap_or(&depth)),
            BindingResource::Sampler(&self.sampler),
        ];
        self.pass.draw_to(draw.encoder, gpu, &bound, &[destination, &textures[*next]]);
        *next ^= 1;

        let is_new = draw.again.take_change() || self.before.is_none();
        self.left = if is_new { frames(&Self::settings(draw.frame)) } else { self.left.saturating_sub(1) };
        if self.left > 0 {
            draw.again.ask();
        }
        self.now = Some(world_to_clip);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_gets_better_for_some_frames() {
        let with =
            |feedback_weight, jitter_count| frames(&AntiAlias { feedback_weight, jitter_count, ..Default::default() });
        assert_eq!(with(0.95, 8), 80);
        assert_eq!(with(0.95, 0), 77);
        assert_eq!(with(0.0, 8), 8);
        assert_eq!(with(2.0, 16), 128);
        assert_eq!(with(-1.0, -5), 1);
        assert_eq!(with(0.5, i32::MAX), 120);
    }
}
