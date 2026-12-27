use wgpu::{
    BindGroup, BindGroupLayout, BindGroupLayoutEntry, BindingResource, BindingType, Buffer, BufferBinding,
    BufferBindingType, BufferSize, BufferUsages, CommandEncoder, RenderPipeline, Sampler, SamplerBindingType,
    ShaderStages, TextureFormat, TextureSampleType, TextureView, TextureViewDimension,
};

use super::target::attachment;
use super::view_group::buffer;
use super::Record;
use crate::gpu_core::{Gpu, OutOfMemory, PipelineError, RenderPipelineDesc, ShaderKey};
use crate::scene_core::SceneResources;

/// What a shader binds
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// A uniform buffer
    Params,
    /// Read by its pixels
    Pixels,
    /// Read through a sampler
    Smooth,
    /// That filters
    Sampler,
}

impl Slot {
    pub fn entry(self, binding: u32, visibility: ShaderStages) -> BindGroupLayoutEntry {
        let texture = |filterable| BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let ty = match self {
            Self::Params => BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            Self::Pixels => texture(false),
            Self::Smooth => texture(true),
            Self::Sampler => BindingType::Sampler(SamplerBindingType::Filtering),
        };
        BindGroupLayoutEntry { binding, visibility, ty, count: None }
    }
}

/// A shader that draws all of a picture. What it binds is in group 0, in the order of the slots.
pub(crate) struct FullScreenPass {
    name: &'static str,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl FullScreenPass {
    pub fn new(
        resources: &SceneResources,
        shader: &'static str,
        slots: &[Slot],
        format: TextureFormat,
    ) -> Result<Self, PipelineError> {
        Self::with_targets(resources, shader, slots, &[format])
    }

    pub fn with_targets(
        resources: &SceneResources,
        shader: &'static str,
        slots: &[Slot],
        formats: &[TextureFormat],
    ) -> Result<Self, PipelineError> {
        let entries: Vec<_> = (0..).zip(slots).map(|(at, slot)| slot.entry(at, ShaderStages::FRAGMENT)).collect();
        let layout = resources.pipelines.layout(shader, &entries);
        let mut desc = RenderPipelineDesc::full_screen(ShaderKey::new(shader), vec![layout.clone()], formats[0]);
        desc.targets = formats.iter().map(|&format| Some(format.into())).collect();
        Ok(Self { name: shader, layout, pipeline: resources.pipelines.render(&desc)? })
    }

    pub fn draw(&self, encoder: &mut CommandEncoder, gpu: &Gpu, bound: &[BindingResource], target: &TextureView) {
        self.draw_to(encoder, gpu, bound, &[target]);
    }

    pub fn draw_to(
        &self,
        encoder: &mut CommandEncoder,
        gpu: &Gpu,
        bound: &[BindingResource],
        targets: &[&TextureView],
    ) {
        let group = bind(gpu, self.name, &self.layout, bound);
        let targets: Vec<_> = targets.iter().map(|target| Some(attachment(target, Some(wgpu::Color::BLACK)))).collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(self.name),
            color_attachments: &targets,
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The numbers of an effect that is drawn in several steps, each with its own
pub(crate) struct StepParams(Buffer);

impl StepParams {
    /// So far apart that a uniform can begin there on every card
    const STRIDE: u64 = 256;

    pub fn new(gpu: &Gpu, label: &str, steps: usize) -> Result<Self, OutOfMemory> {
        Ok(Self(buffer(gpu, label, Self::STRIDE * steps as u64, BufferUsages::UNIFORM)?))
    }

    /// Once for each step of a frame, since all of them are written before any is drawn
    pub fn write<R: Record>(&self, gpu: &Gpu, step: usize, params: &R) -> BindingResource<'_> {
        const { assert!(R::SIZE <= Self::STRIDE) };
        let offset = Self::STRIDE * step as u64;
        gpu.queue.write_buffer(&self.0, offset, &params.to_bytes());
        BindingResource::Buffer(BufferBinding { buffer: &self.0, offset, size: BufferSize::new(R::SIZE) })
    }
}

/// A group of these, in their order
pub(crate) fn bind(gpu: &Gpu, label: &str, layout: &BindGroupLayout, bound: &[BindingResource]) -> BindGroup {
    let entries: Vec<_> = (0..)
        .zip(bound)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource: resource.clone() })
        .collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries: &entries })
}

/// Linear, also between levels, and clamped to the edge
pub(crate) fn smooth_sampler(gpu: &Gpu) -> Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("smooth"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}
