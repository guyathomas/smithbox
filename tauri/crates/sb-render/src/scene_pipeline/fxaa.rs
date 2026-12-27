use wgpu::{BindingResource, Buffer, BufferUsages, CommandEncoder, Sampler, TextureUsages, TextureView};

use super::full_screen::{smooth_sampler, FullScreenPass, Slot};
use super::target::texture;
use super::view_group::buffer;
use super::{Frame, LightingProfile, PipelineError, Record};
use crate::gpu_core::Gpu;
use crate::presenter::TARGET_FORMAT;
use crate::scene_core::SceneResources;

/// Smooths the edges of the finished picture
pub(super) struct Fxaa {
    params: Buffer,
    sampler: Sampler,
    pass: FullScreenPass,
    picture: Option<TextureView>,
}

impl Fxaa {
    pub const NAME: &'static str = "FXAA";

    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let slots = [Slot::Params, Slot::Smooth, Slot::Sampler];
        Ok(Self {
            params: buffer(gpu, "params of FXAA", 16, BufferUsages::UNIFORM)?,
            sampler: smooth_sampler(gpu),
            pass: FullScreenPass::new(resources, "Fxaa", &slots, TARGET_FORMAT)?,
            picture: None,
        })
    }

    /// Alpha, the least and the relative reduction, and the span, if it is on. Where the map asks for the temporal anti-aliasing it
    /// is that which runs.
    fn settings(frame: &Frame) -> Option<[f32; 4]> {
        let of_map = frame.lighting.map(|lighting| lighting.post_effects.anti_alias);
        let settings = of_map.unwrap_or_else(|| LightingProfile::of(frame.input.game).default_effects().anti_alias);
        let is_on = frame.features.post_effects && frame.input.settings.Viewport_Post_Fxaa && settings.is_enabled;
        is_on.then_some([
            settings.fxaa_alpha,
            settings.fxaa_reduce_min.max(1e-6),
            settings.fxaa_reduce_mul,
            settings.fxaa_span_max.max(0.0),
        ])
    }

    /// What to draw the picture into, for [`draw`](Self::draw) to smooth. `None` if it is off, or without memory for it.
    pub fn begin(&mut self, gpu: &Gpu, frame: &Frame) -> Option<TextureView> {
        let settings = Self::settings(frame)?;
        let size = |view: &TextureView| [view.texture().width(), view.texture().height()];
        if self.picture.as_ref().is_none_or(|picture| size(picture) != frame.size) {
            self.picture = None;
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            self.picture = texture(gpu, "picture before FXAA", frame.size, TARGET_FORMAT, usage);
        }
        gpu.queue.write_buffer(&self.params, 0, &settings.to_bytes());
        self.picture.clone()
    }

    pub fn draw(&self, encoder: &mut CommandEncoder, gpu: &Gpu, picture: &TextureView, output: &TextureView) {
        let bound = [
            self.params.as_entire_binding(),
            BindingResource::TextureView(picture),
            BindingResource::Sampler(&self.sampler),
        ];
        self.pass.draw(encoder, gpu, &bound, output);
    }
}
