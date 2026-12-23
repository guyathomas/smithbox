//! From a texture to bytes in memory: turning a picture into planes, and copying it to where the processor can read it.

use std::sync::Arc;

use wgpu::{BufferUsages, TextureUsages, COPY_BYTES_PER_ROW_ALIGNMENT};

use super::protocol::PixelFormat;
use super::TARGET_FORMAT;
use crate::gpu_core::{ComputePass, Constants, Gpu, PipelineError, Pipelines, ShaderKey};

/// Turns pictures into planes. One is enough for all viewports of a card.
pub struct Converter {
    pass: ComputePass,
    layout: wgpu::BindGroupLayout,
}

impl Converter {
    pub fn new(pipelines: &Pipelines) -> Result<Self, PipelineError> {
        let visibility = wgpu::ShaderStages::COMPUTE;
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let planes = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let entries = [(0, picture), (1, planes)];
        let entries = entries.map(|(binding, ty)| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None });
        let layout = pipelines.layout("picture to planes", &entries);
        let pass = ComputePass::new(pipelines, &ShaderKey::new("Planes"), &Constants::new(), &[&layout])?;
        Ok(Self { pass, layout })
    }
}

/// A picture that is drawn to
pub struct Target {
    pub size: [u32; 2],
    texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

impl Target {
    pub fn new(gpu: &Gpu, size: [u32; 2]) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        Self { size, texture, view }
    }
}

/// Where the bytes of a picture are, after its submit
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub stride: u32,
    pub bytes: u64,
}

fn layout_of(size: [u32; 2], format: PixelFormat) -> Layout {
    let [width, height] = size;
    match format {
        PixelFormat::Rgba => {
            let stride = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
            Layout { stride, bytes: u64::from(stride) * u64::from(height) }
        }
        PixelFormat::Planes => {
            let stride = width.next_multiple_of(8);
            Layout { stride, bytes: u64::from(stride) * u64::from(height + height.div_ceil(2)) }
        }
    }
}

/// Memory for one picture that the processor can read
#[derive(Default)]
pub struct Readback(Option<wgpu::Buffer>);

impl Readback {
    /// After a submit it is mapped, and then given back
    pub fn buffer(&self) -> &wgpu::Buffer {
        self.0.as_ref().expect("a picture was copied to it")
    }
}

/// The copying of one viewport
pub struct Copier {
    gpu: Arc<Gpu>,
    converter: Arc<Converter>,
    planes: Option<wgpu::Buffer>,
}

impl Copier {
    pub fn new(gpu: Arc<Gpu>, converter: Arc<Converter>) -> Self {
        Self { gpu, converter, planes: None }
    }

    /// Records the copy of a picture. `None` if there is no memory for it.
    pub fn copy(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &Target,
        format: PixelFormat,
        readback: &mut Readback,
    ) -> Option<Layout> {
        let layout = layout_of(target.size, format);
        let to = fit(&self.gpu, &mut readback.0, layout.bytes, BufferUsages::MAP_READ | BufferUsages::COPY_DST)?;
        match format {
            PixelFormat::Rgba => encoder.copy_texture_to_buffer(
                target.texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: to,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(layout.stride),
                        rows_per_image: None,
                    },
                },
                target.texture.size(),
            ),
            PixelFormat::Planes => {
                let usage = BufferUsages::STORAGE | BufferUsages::COPY_SRC;
                let planes = fit(&self.gpu, &mut self.planes, layout.bytes, usage)?;
                let bind_group = self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("picture to planes"),
                    layout: &self.converter.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&target.view) },
                        wgpu::BindGroupEntry { binding: 1, resource: planes.as_entire_binding() },
                    ],
                });
                let size = [target.size[0].div_ceil(8), target.size[1].div_ceil(2), 1];
                self.converter.pass.dispatch(
                    &mut encoder.begin_compute_pass(&Default::default()),
                    &[&bind_group],
                    size,
                );
                encoder.copy_buffer_to_buffer(planes, 0, to, 0, layout.bytes);
            }
        }
        Some(layout)
    }
}

/// The buffer, or a new one if it is too small, or far too large as after a window was made smaller
fn fit<'a>(
    gpu: &Gpu,
    buffer: &'a mut Option<wgpu::Buffer>,
    size: u64,
    usage: BufferUsages,
) -> Option<&'a wgpu::Buffer> {
    if !buffer.as_ref().is_some_and(|buffer| (size..=size * 4).contains(&buffer.size())) {
        let descriptor = wgpu::BufferDescriptor { label: Some("picture"), size, usage, mapped_at_creation: false };
        *buffer = gpu.create_buffer(&descriptor);
    }
    buffer.as_ref()
}
