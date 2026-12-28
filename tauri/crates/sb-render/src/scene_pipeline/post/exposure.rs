//! One workgroup measures a 64 by 64 grid. The previous frame's exposure stays on the card.
use std::time::Instant;

use wgpu::{BindGroupLayout, BindingResource, Buffer, BufferUsages, Sampler, ShaderStages};

use super::super::{create_buffer, Addition, Frame, PipelineError, PostDraw, PostKind, PostPass};
use super::gpu::{bindings, layout, Uniform, IMAGE, LINEAR, UNIFORM, WRITE};
use crate::gpu_core::{ComputePass, Constants, ShaderKey};
use crate::scene_core::SceneResources;

pub(crate) struct Meter {
    pub state: Buffer,
    pub probe: super::probe::Probe,
    readback: Option<Buffer>,
    pipeline: ComputePass,
    layout: BindGroupLayout,
    params: Uniform<3>,
    sampler: Sampler,
    previous: Option<Instant>,
    measured: bool,
    /// Replay the exact interval recorded with a reference picture.
    #[cfg(test)]
    pub(super) frame_seconds: Option<f32>,
}

pub fn enabled(frame: &Frame) -> bool {
    frame.features.post_effects
        && frame.input.settings.Viewport_Post_Auto_Exposure
        && frame.lighting.is_some_and(|lighting| lighting.auto_exposure)
}

impl Meter {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let name = "AutoExposure";
        let layout = layout(resources, name, &[UNIFORM, IMAGE, LINEAR, WRITE], ShaderStages::COMPUTE);
        let pipeline = ComputePass::new(&resources.pipelines, &ShaderKey::new(name), &Constants::new(), &[&layout])?;
        Ok(Self {
            state: create_buffer(&resources.gpu, "exposure", 16, BufferUsages::STORAGE | BufferUsages::COPY_SRC)?,
            probe: Default::default(),
            readback: super::probe::staging(resources),
            pipeline,
            layout,
            params: Uniform::new(resources, name)?,
            // AutoExposurePass uses the device's repeating linear sampler. On a small
            // viewport the outer samples can include light from the opposite edge.
            sampler: resources.gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("exposure meter"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            previous: None,
            measured: false,
            #[cfg(test)]
            frame_seconds: None,
        })
    }
}

impl PostPass for Meter {
    fn name(&self) -> &'static str {
        "Auto Exposure"
    }

    fn kind(&self) -> PostKind {
        PostKind::Measures
    }

    fn begin_frame(&mut self) {
        if !self.measured {
            self.previous = None;
        }
        self.measured = false;
    }

    fn is_active(&self, frame: &Frame) -> bool {
        enabled(frame)
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let lighting = draw.frame.lighting?;
        let config = lighting.post_effects.auto_exposure;
        let now = Instant::now();
        let time = self.previous.map_or(0.0, |then| now.saturating_duration_since(then).as_secs_f32().min(0.5));
        #[cfg(test)]
        let time = self.frame_seconds.unwrap_or(time);
        let jump = if self.previous.is_none() { 1.0 } else { 0.0 };
        let base = lighting.exposure * draw.frame.input.settings.Viewport_Map_Lighting_Exposure_Scale;
        let params = [
            [lighting.middle_gray, config.adaption_min, config.adaption_max, config.center_weight],
            [time, config.light_adapt_speed, config.dark_adapt_speed, base],
            [jump, 0.0, 0.0, 0.0],
        ];
        let group = bindings(
            draw.resources,
            self.name(),
            &self.layout,
            &[
                self.params.set(draw.resources, params),
                BindingResource::TextureView(draw.source),
                BindingResource::Sampler(&self.sampler),
                self.state.as_entire_binding(),
            ],
        );
        let mut pass = draw
            .encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(self.name()), ..Default::default() });
        self.pipeline.dispatch(&mut pass, &[&group], [16, 16, 1]);
        drop(pass);
        if let Some(target) = self.readback.as_ref() {
            self.probe.publish(draw.encoder, &self.state, target, config.light_adapt_speed, config.dark_adapt_speed);
        }
        self.previous = Some(now);
        self.measured = true;
        None
    }
}
