//! Writing DDS files.

use super::{legacy, Dimension, HeaderStyle, Metadata, Texture, DX10_HEADER_SIZE, HEADER_SIZE};
use crate::error::{CodecError, Result};
use crate::format::{compute_pitch, is_compressed, is_palettized, is_valid};
use crate::image::Image;

/// Caps, height, width and pixel format, which every header has.
const FLAGS: u32 = 0x1007;
const FLAG_MIP_LEVELS: u32 = 0x2_0000;
const FLAG_DEPTH: u32 = 0x80_0000;
const FLAG_PITCH: u32 = 0x8;
const FLAG_LINEAR_SIZE: u32 = 0x8_0000;
const CAPS_TEXTURE: u32 = 0x1000;
const CAPS_MIP_LEVELS: u32 = 0x40_0008;
const CAPS_CUBE: u32 = 0x8;
const CAPS_2_CUBE: u32 = 0xFE00;
const CAPS_2_VOLUME: u32 = 0x20_0000;
const EXTENDED_CUBE: u32 = 0x4;

impl Texture {
    /// Writes a DDS file.
    pub fn write_dds(&self, style: HeaderStyle) -> Result<Vec<u8>> {
        write_dds(&self.metadata, &self.images, style)
    }
}

/// Writes a DDS file with the images in the order of [`Texture::images`].
pub(crate) fn write_dds(metadata: &Metadata, images: &[Image], style: HeaderStyle) -> Result<Vec<u8>> {
    let header = write_header(metadata, style)?;
    let sizes = metadata.image_sizes();
    let fits = |(image, size): (&Image, &(usize, usize))| {
        image.format() == metadata.format && (image.width(), image.height()) == *size
    };
    if images.is_empty() || images.len() != sizes.len() || !images.iter().zip(&sizes).all(fits) {
        return Err(CodecError::FAILED);
    }
    let mut file = Vec::with_capacity(header.len() + images.iter().map(|image| image.pixels().len()).sum::<usize>());
    file.extend(header);
    for image in images {
        file.extend_from_slice(image.pixels());
    }
    Ok(file)
}

fn write_header(metadata: &Metadata, style: HeaderStyle) -> Result<Vec<u8>> {
    let format = metadata.format;
    if !is_valid(format) {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    if is_palettized(format) {
        return Err(CodecError::NOT_SUPPORTED);
    }
    // Old headers have no place for the number of textures, except that a cube has six.
    let single = metadata.array_size == 1
        || (metadata.array_size == 6 && metadata.dimension == Dimension::Texture2D && metadata.cube);
    let pixels = match style {
        HeaderStyle::Legacy if single => legacy::describe(format, metadata.premultiplied),
        _ => None,
    };

    let mut flags = FLAGS | FLAG_MIP_LEVELS;
    let mut caps = CAPS_TEXTURE;
    let mut caps_2 = 0;
    if metadata.mip_levels > 1 {
        caps |= CAPS_MIP_LEVELS;
    }
    if metadata.cube {
        caps |= CAPS_CUBE;
        caps_2 |= CAPS_2_CUBE;
    }
    if metadata.dimension == Dimension::Texture3D {
        flags |= FLAG_DEPTH;
        caps_2 |= CAPS_2_VOLUME;
    }
    let pitch = compute_pitch(format, metadata.width, metadata.height)?;
    let pitch = if is_compressed(format) {
        flags |= FLAG_LINEAR_SIZE;
        pitch.slice
    } else {
        flags |= FLAG_PITCH;
        pitch.row
    };

    let number = |value: usize| u32::try_from(value).map_err(|_| CodecError::INVALID_ARGUMENT);
    let mut words = vec![124, flags, number(metadata.height)?, number(metadata.width)?, number(pitch)?];
    words.extend([number(metadata.depth)?, number(metadata.mip_levels)?]);
    words.extend([0; 11]);
    let extended = pixels.is_none();
    let pixels = pixels.unwrap_or(super::PixelFormat {
        flags: legacy::FOUR_CC,
        four_cc: u32::from_le_bytes(*b"DX10"),
        ..Default::default()
    });
    words.extend([32, pixels.flags, pixels.four_cc, pixels.bits]);
    words.extend([pixels.red, pixels.green, pixels.blue, pixels.alpha]);
    words.extend([caps, caps_2, 0, 0, 0]);
    if extended {
        let (cube, faces) = if metadata.cube { (EXTENDED_CUBE, 6) } else { (0, 1) };
        let array_size = number(metadata.array_size / faces)?;
        words.extend([format.0, metadata.dimension as u32, metadata.misc_flags | cube, array_size, 0]);
    }

    let mut header = Vec::with_capacity(if extended { DX10_HEADER_SIZE } else { HEADER_SIZE });
    header.extend(b"DDS ");
    for word in words {
        header.extend(word.to_le_bytes());
    }
    Ok(header)
}
