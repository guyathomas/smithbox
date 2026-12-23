use wgpu::{Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureView};

use super::TextureKind;
use crate::gpu_core::Gpu;

/// Half floats of 0.5 and 1. Not every card can filter whole floats, which the C# has here.
const HALF: [u8; 2] = 0x3800u16.to_le_bytes();
const ONE: [u8; 2] = 0x3C00u16.to_le_bytes();

/// The textures that are always in the table, of one pixel each
pub(super) fn textures(gpu: &Gpu, kind: TextureKind) -> Vec<(wgpu::Texture, TextureView)> {
    let texture = |label, format, pixel: &[u8]| {
        let layers = if kind == TextureKind::Cube { 6 } else { 1 };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: layers },
            mip_level_count: 1,
            sample_count: 1,
            dimension: if kind == TextureKind::Volume { TextureDimension::D3 } else { TextureDimension::D2 },
            format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let rows =
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pixel.len() as u32), rows_per_image: Some(1) };
        gpu.queue.write_texture(texture.as_image_copy(), &pixel.repeat(layers as usize), rows, texture.size());
        let view = kind.view(&texture);
        (texture, view)
    };
    match kind {
        // The order of `TextureTables::GREY` and the others
        TextureKind::D2 => [
            ("grey", [128, 128, 128, 255]),
            ("flat normal", [127, 127, 0, 255]),
            ("black", [0, 0, 0, 255]),
            ("white", [255; 4]),
        ]
        .map(|(label, pixel)| texture(label, TextureFormat::Rgba8Unorm, &pixel))
        .into(),
        TextureKind::Cube => {
            vec![texture("grey cube", TextureFormat::Rgba16Float, &[HALF, HALF, HALF, ONE].concat())]
        }
        TextureKind::Volume => vec![texture("dark volume", TextureFormat::Rgba16Float, &HALF.repeat(4))],
    }
}
