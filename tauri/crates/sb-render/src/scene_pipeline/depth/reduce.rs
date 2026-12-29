//! Depth-only compute passes share a depth image, an array of requests and one result word per request.
use wgpu::{
    BindGroupLayout, BindingResource, BindingType, Buffer, BufferUsages, CommandEncoder, ShaderStages,
    TextureSampleType, TextureView, TextureViewDimension,
};

use super::super::{
    create_buffer,
    post::gpu::{bindings, layout, READ, WRITE},
    PipelineError,
};
use crate::gpu_core::{ComputePass, Constants, ShaderKey};
use crate::scene_core::SceneResources;

pub(super) struct Reduction {
    name: &'static str,
    pipeline: ComputePass,
    layout: BindGroupLayout,
    input: Buffer,
    pub result: Buffer,
}

impl Reduction {
    pub fn new(
        resources: &SceneResources,
        name: &'static str,
        count: usize,
        bytes: usize,
    ) -> Result<Self, PipelineError> {
        let depth = BindingType::Texture {
            sample_type: TextureSampleType::Depth,
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = layout(resources, name, &[depth, READ, WRITE], ShaderStages::COMPUTE);
        let pipeline = ComputePass::new(&resources.pipelines, &ShaderKey::new(name), &Constants::new(), &[&layout])?;
        let input = create_buffer(&resources.gpu, name, bytes as u64, BufferUsages::STORAGE)?;
        let result =
            create_buffer(&resources.gpu, name, count as u64 * 4, BufferUsages::STORAGE | BufferUsages::COPY_SRC)?;
        Ok(Self { name, pipeline, layout, input, result })
    }

    pub fn dispatch(
        &self,
        resources: &SceneResources,
        encoder: &mut CommandEncoder,
        depth: &TextureView,
        bytes: &[u8],
        size: [u32; 3],
    ) {
        resources.gpu.queue.write_buffer(&self.input, 0, bytes);
        encoder.clear_buffer(&self.result, 0, None);
        let group = bindings(
            resources,
            self.name,
            &self.layout,
            &[BindingResource::TextureView(depth), self.input.as_entire_binding(), self.result.as_entire_binding()],
        );
        let mut pass =
            encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(self.name), ..Default::default() });
        self.pipeline.dispatch(&mut pass, &[&group], size);
    }
}
