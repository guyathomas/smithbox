use wgpu::{CommandEncoder, TextureView};

use super::chain::PostChain;
use super::fxaa::Fxaa;
use super::tone_map::ToneMap;
use super::{Frame, PipelineError, SceneTarget};
use crate::scene_core::SceneResources;

/// All that comes after the scene: the effects over the whole picture, and what makes colours of its light
pub(crate) struct Finish {
    pub chain: PostChain,
    tone_map: ToneMap,
    fxaa: Fxaa,
}

impl Finish {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        Ok(Self {
            chain: PostChain::new(&resources.gpu)?,
            tone_map: ToneMap::new(resources)?,
            fxaa: Fxaa::new(resources)?,
        })
    }

    pub fn draw(
        &mut self,
        encoder: &mut CommandEncoder,
        resources: &SceneResources,
        frame: &Frame,
        target: &SceneTarget,
        output: &TextureView,
    ) {
        let gpu = &resources.gpu;
        let finished = self.chain.run(encoder, resources, frame, target);
        // The temporal anti-aliasing has smoothed the edges already
        let smooths = !self.chain.needs_jitter(frame);
        if let Some(picture) = self.fxaa.begin(gpu, frame).filter(|_| smooths) {
            self.tone_map.draw(encoder, gpu, frame, &finished, &picture);
            self.fxaa.draw(encoder, gpu, &picture, output);
            self.chain.ran.push(Fxaa::NAME);
        } else {
            self.tone_map.draw(encoder, gpu, frame, &finished, output);
        }
    }
}
