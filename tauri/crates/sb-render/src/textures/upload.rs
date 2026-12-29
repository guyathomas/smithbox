use wgpu::{
    BufferUsages, ErrorFilter, Extent3d, Features, TextureDimension, TextureUsages, COPY_BYTES_PER_ROW_ALIGNMENT,
};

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
    /// See [`Gpu::lost`]
    #[error("the graphics card stopped answering")]
    Lost,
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
    let lacking = needed.iter().filter(|&feature| !gpu.has(feature)).fold(Features::empty(), Features::union);
    if !lacking.is_empty() {
        return Err(UploadError::Unsupported(data.format, lacking));
    }

    let (parts, byte_size) = parts(data);
    let staging = stage(gpu, data, &parts, byte_size)?;
    let refused = gpu.device.push_error_scope(ErrorFilter::Validation);
    let texture = gpu.create_texture(&wgpu::TextureDescriptor {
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
    let submitted = texture.as_ref().is_some_and(|texture| copy(gpu, &staging, &parts, texture, data));
    match pollster::block_on(refused.pop()) {
        Some(error) => Err(UploadError::Refused(error.to_string())),
        None if gpu.lost().is_some() => Err(UploadError::Lost),
        None if texture.is_some() && !submitted => Err(UploadError::Refused("texture upload failed".to_owned())),
        None => texture.ok_or(UploadError::NoMemory(size.width, size.height)),
    }
}

/// wgpu only asks for whole blocks. But on DX12 it makes one more buffer for every copy that doesn't start at a multiple of
/// this, and panics if there is no memory for it.
const PART_ALIGNMENT: u64 = 512;

/// One level of one layer in the staging buffer
#[derive(Debug, Clone, Copy)]
struct Part {
    layer: u32,
    level: u32,
    start: u64,
    /// More than the level has, since cards want rows to start at multiples of 256
    bytes_per_row: u32,
}

/// Where everything goes in the staging buffer, and how large that is
fn parts(data: &TextureData) -> (Vec<Part>, u64) {
    let mut parts = Vec::new();
    let mut end = 0u64;
    for layer in 0..data.layers() {
        for level in 0..data.levels {
            let layout = data.level_layout(level);
            let bytes_per_row = layout.bytes_per_row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
            let start = end.next_multiple_of(PART_ALIGNMENT);
            parts.push(Part { layer, level, start, bytes_per_row });
            let slices = u64::from(layout.size.depth_or_array_layers);
            end = start + u64::from(bytes_per_row) * u64::from(layout.rows) * slices;
        }
    }
    (parts, end)
}

/// A buffer with the pixels.
///
/// `Queue::write_texture` makes one too, but gives up the whole card when there is no memory, and fills it under a lock that
/// the submit of a frame waits for.
fn stage(gpu: &Gpu, data: &TextureData, parts: &[Part], size: u64) -> Result<wgpu::Buffer, UploadError> {
    let descriptor = wgpu::BufferDescriptor {
        label: Some("pixels of a texture"),
        size,
        usage: BufferUsages::MAP_WRITE | BufferUsages::COPY_SRC,
        mapped_at_creation: true,
    };
    // To wgpu it would be a mistake to ask for more than the limit, not a lack of memory
    let is_allowed = size <= gpu.device.limits().max_buffer_size;
    let buffer = is_allowed.then(|| gpu.create_buffer(&descriptor)).flatten();
    let buffer = buffer.ok_or(UploadError::NoMemory(data.size().width, data.size().height))?;
    // Only a card that is gone makes a buffer that can't be filled
    let mut view = buffer.get_mapped_range_mut(..).map_err(|_| UploadError::Lost)?;
    for part in parts {
        let row_size = data.level_layout(part.level).bytes_per_row as usize;
        let mut start = part.start as usize;
        for row in data.level(part.layer, part.level).chunks_exact(row_size) {
            view.slice(start..start + row_size).copy_from_slice(row);
            start += part.bytes_per_row as usize;
        }
    }
    drop(view);
    buffer.unmap();
    Ok(buffer)
}

fn copy(gpu: &Gpu, staging: &wgpu::Buffer, parts: &[Part], texture: &wgpu::Texture, data: &TextureData) -> bool {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    for part in parts {
        let level = data.level_layout(part.level);
        let layout = wgpu::TexelCopyBufferLayout {
            offset: part.start,
            bytes_per_row: Some(part.bytes_per_row),
            rows_per_image: Some(level.rows),
        };
        let to = wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: part.level,
            origin: wgpu::Origin3d { x: 0, y: 0, z: part.layer },
            aspect: wgpu::TextureAspect::All,
        };
        encoder.copy_buffer_to_texture(wgpu::TexelCopyBufferInfo { buffer: staging, layout }, to, level.size);
    }
    gpu.submit("uploading a texture", encoder.finish()).is_some()
}

#[cfg(test)]
mod tests {
    use wgpu::TextureFormat;

    use super::*;

    /// No card here is as strict as DX12
    #[test]
    fn parts_start_where_every_card_can_copy_from() {
        for (kind, [width, height, depth]) in [
            (TextureKind::D2, [20, 12, 1]),
            (TextureKind::D2, [1, 1, 1]),
            (TextureKind::Cube, [68, 68, 1]),
            (TextureKind::Volume, [260, 4, 7]),
        ] {
            for format in [TextureFormat::Rgba8Unorm, TextureFormat::Bc1RgbaUnorm, TextureFormat::Bc7RgbaUnorm] {
                let size = Extent3d { width, height, depth_or_array_layers: depth };
                let mut data = TextureData::new(kind, format, size);
                data.levels = width.max(height).max(depth).ilog2() + 1;
                let (parts, size) = parts(&data);
                assert_eq!(parts.len() as u32, data.layers() * data.levels);
                let mut end = 0;
                for part in parts {
                    let level = data.level_layout(part.level);
                    assert!(part.start >= end && part.start.is_multiple_of(512), "{format:?}: {part:?}");
                    assert!(part.bytes_per_row >= level.bytes_per_row && part.bytes_per_row.is_multiple_of(256));
                    end = part.start + u64::from(part.bytes_per_row * level.rows * level.size.depth_or_array_layers);
                }
                assert_eq!(size, end);
            }
        }
    }
}
