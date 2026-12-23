use wgpu::{ErrorFilter, Extent3d, Features, TextureDimension, TextureUsages};

use super::{TextureData, TextureKind};
use crate::gpu_core::Gpu;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UploadError {
    /// Nothing here can unpack blocks
    #[error("the graphics card can't show textures of this format ({0:?}): it lacks {1:?}")]
    Unsupported(wgpu::TextureFormat, Features),
    #[error("the graphics card allows textures of {limit} pixels a side, not {side}")]
    TooLarge { side: u32, limit: u32 },
    #[error("there is no video memory for a texture of {0} x {1}")]
    NoMemory(u32, u32),
    #[error("the texture could not be made: {0}")]
    Refused(String),
}

/// Makes a texture and sends its pixels to the graphics card, on any thread. What is submitted afterwards can use it.
pub fn upload(gpu: &Gpu, label: &str, data: &TextureData) -> Result<wgpu::Texture, UploadError> {
    let size = data.size();
    let limits = gpu.device.limits();
    let (dimension, limit) = match data.kind {
        TextureKind::D2 | TextureKind::Cube => (TextureDimension::D2, limits.max_texture_dimension_2d),
        TextureKind::Volume => (TextureDimension::D3, limits.max_texture_dimension_3d),
    };
    let side = size.width.max(size.height).max(size.depth_or_array_layers);
    if side > limit {
        return Err(UploadError::TooLarge { side, limit });
    }
    let mut needed = data.format.required_features();
    if data.format.is_compressed() && data.kind == TextureKind::Volume {
        needed |= Features::TEXTURE_COMPRESSION_BC_SLICED_3D;
    }
    if !gpu.has(needed) {
        return Err(UploadError::Unsupported(data.format, needed - gpu.device.features()));
    }

    let refused = gpu.device.push_error_scope(ErrorFilter::Validation);
    let no_memory = gpu.device.push_error_scope(ErrorFilter::OutOfMemory);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: Extent3d { depth_or_array_layers: size.depth_or_array_layers * data.layers(), ..size },
        mip_level_count: data.levels,
        sample_count: 1,
        dimension,
        format: data.format,
        // COPY_SRC is for tests and tools that look at what is there
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let no_memory = pollster::block_on(no_memory.pop());
    if no_memory.is_none() {
        write(gpu, &texture, data);
    }
    let refused = pollster::block_on(refused.pop());
    match (no_memory, refused) {
        (Some(_), _) => Err(UploadError::NoMemory(size.width, size.height)),
        (_, Some(error)) => Err(UploadError::Refused(error.to_string())),
        _ => Ok(texture),
    }
}

fn write(gpu: &Gpu, texture: &wgpu::Texture, data: &TextureData) {
    for layer in 0..data.layers() {
        for level in 0..data.levels {
            let layout = data.level_layout(level);
            let to = wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: level,
                origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                aspect: wgpu::TextureAspect::All,
            };
            let rows = wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(layout.bytes_per_row),
                rows_per_image: Some(layout.rows),
            };
            gpu.queue.write_texture(to, data.level(layer, level), rows, layout.size);
        }
    }
    // wgpu keeps a copy of what is written until the next submit is done. During a load there may be none for a while, when
    // nothing is drawn
    gpu.queue.submit([]);
}
