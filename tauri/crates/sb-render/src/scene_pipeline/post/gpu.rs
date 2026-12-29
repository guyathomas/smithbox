//! Shared full-screen passes. The image is always a single sample and covers the destination.
use wgpu::{
    BindGroup, BindGroupLayout, BindingResource, BindingType, Buffer, BufferBindingType, BufferUsages, CommandEncoder,
    RenderPipeline, Sampler, SamplerBindingType, ShaderStages, TextureFormat, TextureSampleType, TextureView,
    TextureViewDimension,
};

use super::super::{create_buffer, target::attachment, PipelineError};
use crate::gpu_core::{RenderPipelineDesc, ShaderKey};
use crate::scene_core::SceneResources;

pub const UNIFORM: BindingType = buffer(Buf::Uniform);
pub const READ: BindingType = buffer(Buf::Storage { read_only: true });
pub const WRITE: BindingType = buffer(Buf::Storage { read_only: false });
pub const LINEAR: BindingType = BindingType::Sampler(SamplerBindingType::Filtering);
pub const IMAGE: BindingType = image(true);
pub const FETCH: BindingType = image(false);

type Buf = BufferBindingType;

const fn buffer(ty: BufferBindingType) -> BindingType {
    BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }
}

const fn image(filterable: bool) -> BindingType {
    BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable },
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    }
}

pub fn layout(
    resources: &SceneResources,
    name: &str,
    types: &[BindingType],
    visibility: ShaderStages,
) -> BindGroupLayout {
    let entries: Vec<_> = (0..)
        .zip(types.iter().copied())
        .map(|(binding, ty)| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None })
        .collect();
    resources.pipelines.layout(name, &entries)
}

pub fn bindings(
    resources: &SceneResources,
    name: &str,
    layout: &BindGroupLayout,
    values: &[BindingResource<'_>],
) -> BindGroup {
    let entries: Vec<_> = (0..)
        .zip(values.iter().cloned())
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    resources.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(name), layout, entries: &entries })
}

pub fn sampler(resources: &SceneResources) -> Sampler {
    resources.gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("linear clamp"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// Sets of four to follow the shader's vec4 alignment. Keep a distinct set for each draw in the
/// same command buffer (for example each level in the bloom pyramid).
pub struct Uniform<const N: usize>(Buffer);

impl<const N: usize> Uniform<N> {
    pub fn new(resources: &SceneResources, name: &str) -> Result<Self, PipelineError> {
        Ok(Self(create_buffer(&resources.gpu, name, N as u64 * 16, BufferUsages::UNIFORM)?))
    }

    pub fn set(&self, resources: &SceneResources, rows: [[f32; 4]; N]) -> BindingResource<'_> {
        let bytes: Vec<_> = rows.into_iter().flatten().flat_map(f32::to_le_bytes).collect();
        resources.gpu.queue.write_buffer(&self.0, 0, &bytes);
        self.binding()
    }

    pub fn binding(&self) -> BindingResource<'_> {
        self.0.as_entire_binding()
    }
}

pub struct Screen {
    name: &'static str,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
    load: bool,
}

impl Screen {
    pub fn new(
        resources: &SceneResources,
        name: &'static str,
        types: &[BindingType],
        format: TextureFormat,
    ) -> Result<Self, PipelineError> {
        Self::outputs(resources, name, types, format, 1)
    }

    pub fn outputs(
        resources: &SceneResources,
        name: &'static str,
        types: &[BindingType],
        format: TextureFormat,
        count: usize,
    ) -> Result<Self, PipelineError> {
        let layout = layout(resources, name, types, ShaderStages::FRAGMENT);
        let mut desc = RenderPipelineDesc::full_screen(ShaderKey::new(name), vec![layout.clone()], format);
        desc.targets.resize(count, desc.targets[0].clone());
        Ok(Self { name, layout, pipeline: resources.pipelines.render(&desc)?, load: false })
    }

    /// Composite over an existing picture, preserving all four components outside the effect.
    pub fn blended(
        resources: &SceneResources,
        name: &'static str,
        types: &[BindingType],
        format: TextureFormat,
        blend: wgpu::BlendState,
    ) -> Result<Self, PipelineError> {
        let layout = layout(resources, name, types, ShaderStages::FRAGMENT);
        let mut desc = RenderPipelineDesc::full_screen(ShaderKey::new(name), vec![layout.clone()], format);
        desc.targets[0].as_mut().unwrap().blend = Some(blend);
        Ok(Self { name, layout, pipeline: resources.pipelines.render(&desc)?, load: true })
    }

    pub fn draw(
        &self,
        encoder: &mut CommandEncoder,
        resources: &SceneResources,
        inputs: &[BindingResource<'_>],
        output: &TextureView,
    ) {
        self.draw_to(encoder, resources, inputs, [output]);
    }

    pub fn draw_to<const N: usize>(
        &self,
        encoder: &mut CommandEncoder,
        resources: &SceneResources,
        inputs: &[BindingResource<'_>],
        outputs: [&TextureView; N],
    ) {
        let group = bindings(resources, self.name, &self.layout, inputs);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(self.name),
            color_attachments: &outputs.map(|view| Some(attachment(view, (!self.load).then_some(wgpu::Color::BLACK)))),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
