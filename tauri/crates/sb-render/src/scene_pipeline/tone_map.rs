use wgpu::{
    BindGroupLayout, BindingType, Buffer, BufferBindingType, BufferUsages, CommandEncoder, RenderPipeline, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView, TextureViewDimension,
};

use super::chain::Finished;
use super::target::attachment;
use super::view_group::buffer;
use super::PipelineError;
use crate::gpu_core::{RenderPipelineDesc, ShaderKey};
use crate::presenter;
use crate::scene_core::SceneResources;

/// From linear light to the colours on the screen
pub(super) struct ToneMap {
    params: Buffer,
    sampler: Sampler,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl ToneMap {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let texture = |filterable| BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let params =
            BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let types =
            [params, texture(false), texture(true), texture(true), BindingType::Sampler(SamplerBindingType::Filtering)];
        let entries: Vec<_> = (0..)
            .zip(types)
            .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: ShaderStages::FRAGMENT,
                ty,
                count: None,
            })
            .collect();
        let layout = resources.pipelines.layout("tone map", &entries);
        let desc =
            RenderPipelineDesc::full_screen(ShaderKey::new("ToneMap"), vec![layout.clone()], presenter::TARGET_FORMAT);
        Ok(Self {
            params: buffer(gpu, "params of the tone map", 16, BufferUsages::UNIFORM)?,
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("additions"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            layout,
            pipeline: resources.pipelines.render(&desc)?,
        })
    }

    pub fn draw(
        &self,
        encoder: &mut CommandEncoder,
        resources: &SceneResources,
        finished: &Finished,
        output: &TextureView,
    ) {
        let gpu = &resources.gpu;
        // Its scale is 0 where there is none, so the picture itself will do
        let addition = |number: usize| match finished.additions.get(number) {
            Some(addition) => (&addition.texture, addition.scale),
            None => (&finished.picture, 0.0),
        };
        let [a, b] = [addition(0), addition(1)];
        gpu.queue.write_buffer(&self.params, 0, &[a.1, b.1, 0.0, 0.0].map(f32::to_le_bytes).concat());
        let resources = [
            self.params.as_entire_binding(),
            wgpu::BindingResource::TextureView(&finished.picture),
            wgpu::BindingResource::TextureView(a.0),
            wgpu::BindingResource::TextureView(b.0),
            wgpu::BindingResource::Sampler(&self.sampler),
        ];
        let entries: Vec<_> =
            (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tone map"),
            layout: &self.layout,
            entries: &entries,
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tone map"),
            color_attachments: &[Some(attachment(output, Some(wgpu::Color::BLACK)))],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
