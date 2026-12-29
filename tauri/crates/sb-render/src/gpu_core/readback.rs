use std::ops::Range;

use wgpu::{BufferUsages, COPY_BUFFER_ALIGNMENT, COPY_BYTES_PER_ROW_ALIGNMENT};

use super::{Gpu, OutOfMemory};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    #[error(transparent)]
    OutOfMemory(#[from] OutOfMemory),
    /// See [`Gpu::lost`]
    #[error("the graphics card stopped answering")]
    Lost,
}

/// The first mip of a texture, without gaps between its rows
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub bytes: Vec<u8>,
}

/// Reads a texture back and waits for it, which stalls the graphics card: for pictures and tests, not for every frame. The
/// texture needs the usage `COPY_SRC` and a format of whole pixels.
pub fn read_texture(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Image, ReadError> {
    let (width, height, format) = (texture.width(), texture.height(), texture.format());
    let aspect = if format.has_depth_aspect() { wgpu::TextureAspect::DepthOnly } else { wgpu::TextureAspect::All };
    let pixel = format.block_copy_size(Some(aspect)).expect("a format that can be copied");
    let row = width * pixel;
    let padded = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let bytes = read(gpu, u64::from(padded) * u64::from(height), |encoder, buffer| {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { aspect, ..texture.as_image_copy() },
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: None },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        )
    })?;
    let bytes = bytes.chunks_exact(padded as usize).flat_map(|line| &line[..row as usize]).copied().collect();
    Ok(Image { width, height, format, bytes })
}

/// Reads a part of a buffer back and waits for it, as [`read_texture`] does. The ends must be multiples of 4.
pub fn read_buffer(gpu: &Gpu, buffer: &wgpu::Buffer, range: Range<u64>) -> Result<Vec<u8>, ReadError> {
    let size = range.end - range.start;
    read(gpu, size, |encoder, staging| encoder.copy_buffer_to_buffer(buffer, range.start, staging, 0, size))
}

fn read(
    gpu: &Gpu,
    size: u64,
    copy: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Buffer),
) -> Result<Vec<u8>, ReadError> {
    const LABEL: &str = "reading back";
    let buffer = gpu.create_buffer(&wgpu::BufferDescriptor {
        label: Some(LABEL),
        size: size.max(COPY_BUFFER_ALIGNMENT),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let buffer = match buffer {
        Some(buffer) => buffer,
        None if gpu.lost().is_some() => return Err(ReadError::Lost),
        None => {
            let limit = gpu.device.limits().max_buffer_size;
            return Err(OutOfMemory { label: LABEL.to_owned(), wanted: size, limit }.into());
        }
    };
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    copy(&mut encoder, &buffer);
    let submitted = gpu.submit("reading back GPU data", encoder.finish()).ok_or(ReadError::Lost)?;
    buffer.map_async(wgpu::MapMode::Read, .., |_| {});
    if !gpu.wait_for(submitted) {
        return Err(ReadError::Lost);
    }
    let mut bytes = buffer.get_mapped_range(..).map_err(|_| ReadError::Lost)?.to_vec();
    bytes.truncate(size as usize);
    Ok(bytes)
}
