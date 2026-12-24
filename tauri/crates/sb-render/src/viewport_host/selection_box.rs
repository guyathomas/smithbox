//! Draws the box that selects what is in it, over the finished picture. In the C# that is `ImDrawList`'s work.

use sb_io::Vector2;
use sb_viewport::{BOX_FILL_COLOR, BOX_LINE_COLOR, BOX_LINE_WIDTH};
use wgpu::{BindGroup, Buffer, BufferUsages, CommandEncoder, RenderPipeline, ShaderStages, TextureView};

use crate::gpu_core::{RenderPipelineDesc, ShaderFile, ShaderKey};
use crate::presenter::TARGET_FORMAT;
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{create_buffer, PipelineError};

pub const SHADERS: &[ShaderFile] = &[("SelectionBox.wgsl", include_str!("shaders/SelectionBox.wgsl"))];

const SIZE: u64 = 16 * 4;

pub struct SelectionBox {
    params: Buffer,
    group: BindGroup,
    pipeline: RenderPipeline,
}

impl SelectionBox {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = resources.pipelines.layout("selection box", &[entry]);
        let mut desc = RenderPipelineDesc::new(ShaderKey::new("SelectionBox"), vec![layout.clone()], TARGET_FORMAT);
        desc.primitive.topology = wgpu::PrimitiveTopology::TriangleStrip;
        desc.targets = vec![Some(wgpu::ColorTargetState {
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ..TARGET_FORMAT.into()
        })];
        let pipeline = resources.pipelines.render(&desc)?;
        let params = create_buffer(gpu, "params of the selection box", SIZE, BufferUsages::UNIFORM)?;
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("selection box"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() }],
        });
        Ok(Self { params, group, pipeline })
    }

    /// `corners` are in pixels of the canvas, of which the picture is `scale` as large
    pub fn draw(
        &self,
        resources: &SceneResources,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        size: [u32; 2],
        (min, max): (Vector2, Vector2),
        scale: [f32; 2],
    ) {
        let half_line = (BOX_LINE_WIDTH / 2.0 * scale[1]).max(0.5);
        let mut params = vec![min.x * scale[0], min.y * scale[1], max.x * scale[0], max.y * scale[1]];
        params.extend(BOX_LINE_COLOR);
        params.extend(BOX_FILL_COLOR);
        params.extend([size[0] as f32, size[1] as f32, half_line, 0.0]);
        let bytes: Vec<u8> = params.into_iter().flat_map(f32::to_le_bytes).collect();
        resources.gpu.queue.write_buffer(&self.params, 0, &bytes);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("selection box"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..4, 0..1);
    }
}
