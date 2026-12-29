//! FXAA runs on the display colours between the tone map and the overlay.
use wgpu::{BindingResource, CommandEncoder, Sampler, TextureUsages, TextureView};

use super::super::{target::texture, AntiAlias, Frame, PipelineError};
use super::gpu::{sampler, Screen, Uniform, IMAGE, LINEAR, UNIFORM};
use crate::presenter::TARGET_FORMAT;
use crate::scene_core::SceneResources;

pub struct Fxaa {
    screen: Screen,
    params: Uniform<1>,
    sampler: Sampler,
    image: Option<([u32; 2], TextureView)>,
}

fn settings(frame: &Frame) -> AntiAlias {
    frame.lighting.map(|light| light.post_effects.anti_alias).unwrap_or_default()
}

impl Fxaa {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let name = "Fxaa";
        Ok(Self {
            screen: Screen::new(resources, name, &[UNIFORM, IMAGE, LINEAR], TARGET_FORMAT)?,
            params: Uniform::new(resources, name)?,
            sampler: sampler(resources),
            image: None,
        })
    }

    /// Return the intermediate target to write the tone map to when this frame uses FXAA.
    pub fn image(&mut self, resources: &SceneResources, frame: &Frame) -> Option<TextureView> {
        if !frame.features.post_effects || !frame.input.settings.Viewport_Post_Fxaa || !settings(frame).is_enabled {
            return None;
        }
        if self.image.as_ref().is_none_or(|(size, _)| *size != frame.size) {
            self.image = None;
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            let picture = texture(&resources.gpu, "FXAA input", frame.size, TARGET_FORMAT, usage)?;
            self.image = Some((frame.size, picture));
        }
        self.image.as_ref().map(|(_, image)| image.clone())
    }

    pub fn draw(
        &self,
        encoder: &mut CommandEncoder,
        resources: &SceneResources,
        frame: &Frame,
        source: &TextureView,
        output: &TextureView,
    ) {
        let aa = settings(frame);
        let params = [aa.fxaa_alpha, aa.fxaa_reduce_min.max(1e-6), aa.fxaa_reduce_mul, aa.fxaa_span_max.max(0.0)];
        self.screen.draw(
            encoder,
            resources,
            &[
                self.params.set(resources, [params]),
                BindingResource::TextureView(source),
                BindingResource::Sampler(&self.sampler),
            ],
            output,
        );
    }
}
