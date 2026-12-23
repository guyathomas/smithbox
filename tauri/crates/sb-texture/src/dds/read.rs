//! Reading DDS files.

use sb_assets::tpf::DxgiFormat;

use super::legacy::{self, Storage};
use super::{Dimension, Metadata, PixelFormat, Texture, DX10_HEADER_SIZE, HEADER_SIZE};
use crate::error::{CodecError, Result};
use crate::format::{bits_per_pixel, compute_pitch, is_palettized, is_planar, is_valid, pitch_with_bits};
use crate::image::{Image, MAX_SIZE};

const HAS_HEIGHT: u32 = 0x2;
const HAS_DEPTH: u32 = 0x80_0000;
const CUBE: u32 = 0x200;
const ALL_FACES: u32 = 0xFE00;
const EXTENDED_CUBE: u32 = 0x4;
const PREMULTIPLIED: u32 = 2;
const MAX_MIP_LEVELS: usize = 15;
const MAX_ARRAY_SIZE: usize = 2048;

/// The header and how the pixels after it are stored.
pub(crate) struct Header {
    pub metadata: Metadata,
    pub storage: Storage,
    pub size: usize,
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
}

/// Reads the header alone. The sizes in it aren't compared with the file.
pub(crate) fn read_header(bytes: &[u8]) -> Result<Header> {
    if bytes.is_empty() {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    if bytes.len() < HEADER_SIZE {
        return Err(CodecError::INVALID_DATA);
    }
    if &bytes[..4] != b"DDS " {
        return Err(CodecError::FAILED);
    }
    if u32_at(bytes, 4) != 124 || u32_at(bytes, 0x4C) != 32 {
        return Err(CodecError::NOT_SUPPORTED);
    }
    let flags = u32_at(bytes, 0x08);
    let height = u32_at(bytes, 0x0C) as usize;
    let width = u32_at(bytes, 0x10) as usize;
    let depth = u32_at(bytes, 0x18) as usize;
    let mip_levels = (u32_at(bytes, 0x1C) as usize).max(1);
    let four_cc_pixels = u32_at(bytes, 0x50) & legacy::FOUR_CC != 0;

    let mut metadata = Metadata::texture_2d(DxgiFormat::UNKNOWN, width, height, mip_levels);
    let header = if four_cc_pixels && &bytes[0x54..0x58] == b"DX10" {
        let metadata = read_extension(bytes, metadata, flags, depth)?;
        Header { metadata, storage: Storage::Plain, size: DX10_HEADER_SIZE }
    } else {
        if flags & HAS_DEPTH != 0 {
            metadata.dimension = Dimension::Texture3D;
            metadata.depth = depth;
        } else if u32_at(bytes, 0x70) & CUBE != 0 {
            if u32_at(bytes, 0x70) & ALL_FACES != ALL_FACES {
                return Err(CodecError::NOT_SUPPORTED);
            }
            metadata.cube = true;
            metadata.array_size = 6;
        }
        let pixels = PixelFormat {
            flags: u32_at(bytes, 0x50),
            four_cc: u32_at(bytes, 0x54),
            bits: u32_at(bytes, 0x58),
            red: u32_at(bytes, 0x5C),
            green: u32_at(bytes, 0x60),
            blue: u32_at(bytes, 0x64),
            alpha: u32_at(bytes, 0x68),
        };
        let found = legacy::find(&pixels, &bytes[0x44..0x48] == b"NVTT").ok_or(CodecError::NOT_SUPPORTED)?;
        metadata.format = found.format;
        metadata.premultiplied = found.premultiplied;
        Header { metadata, storage: found.storage, size: HEADER_SIZE }
    };

    let metadata = &header.metadata;
    if metadata.width > MAX_SIZE
        || metadata.height > MAX_SIZE
        || metadata.mip_levels > MAX_MIP_LEVELS
        || metadata.array_size > MAX_ARRAY_SIZE
        || metadata.depth > MAX_ARRAY_SIZE
    {
        return Err(CodecError::NOT_SUPPORTED);
    }
    Ok(header)
}

/// Completes what the header says with its Direct3D 10 extension.
fn read_extension(bytes: &[u8], mut metadata: Metadata, flags: u32, depth: usize) -> Result<Metadata> {
    if bytes.len() < DX10_HEADER_SIZE {
        return Err(CodecError::FAILED);
    }
    let format = DxgiFormat(u32_at(bytes, 0x80));
    if !is_valid(format) || is_palettized(format) {
        return Err(CodecError::NOT_SUPPORTED);
    }
    let misc_flags = u32_at(bytes, 0x88);
    metadata.format = format;
    metadata.array_size = (u32_at(bytes, 0x8C) as usize).max(1);
    metadata.misc_flags = misc_flags & !EXTENDED_CUBE;
    metadata.premultiplied = u32_at(bytes, 0x90) & 7 == PREMULTIPLIED;
    match u32_at(bytes, 0x84) {
        2 => {
            // The height of a one dimensional texture is always written as 1.
            if flags & HAS_HEIGHT != 0 && metadata.height != 1 {
                return Err(CodecError::INVALID_DATA);
            }
            metadata.height = 1;
            metadata.dimension = Dimension::Texture1D;
        }
        3 => {
            if misc_flags & EXTENDED_CUBE != 0 {
                metadata.cube = true;
                metadata.array_size = metadata.array_size.saturating_mul(6);
            }
        }
        4 => {
            if flags & HAS_DEPTH == 0 {
                return Err(CodecError::INVALID_DATA);
            }
            if metadata.array_size > 1 {
                return Err(CodecError::NOT_SUPPORTED);
            }
            metadata.depth = depth;
            metadata.dimension = Dimension::Texture3D;
        }
        _ => return Err(CodecError::INVALID_DATA),
    }
    Ok(metadata)
}

impl Metadata {
    /// Reads the header of a DDS file. Whether the pixels are all there is only checked when they are read.
    pub fn read_dds(bytes: &[u8]) -> Result<Self> {
        read_header(bytes).map(|header| header.metadata)
    }
}

impl Texture {
    /// Reads a DDS file. Formats of old files that Direct3D 10 no longer has are converted to one it has.
    pub fn read_dds(bytes: &[u8]) -> Result<Self> {
        let Header { metadata, storage, size } = read_header(bytes)?;
        let (palette, pixels) = storage.split_palette(&bytes[size..]).ok_or(CodecError::FAILED)?;

        if metadata.width == 0 || metadata.height == 0 || metadata.depth == 0 {
            return Err(CodecError::INVALID_ARGUMENT);
        }
        if metadata.mip_levels > metadata.max_mip_levels() {
            return Err(CodecError::INVALID_ARGUMENT);
        }
        let format = metadata.format;
        let sizes = metadata.image_sizes();
        let mut total = 0;
        for &(width, height) in &sizes {
            compute_pitch(format, width, height)?;
            total += storage_pitch(&metadata, &storage, width, height)?.slice;
        }
        if pixels.is_empty() {
            return Err(CodecError::FAILED);
        }
        if total > pixels.len() {
            return Err(CodecError::END_OF_FILE);
        }
        if metadata.dimension == Dimension::Texture3D && is_planar(format) {
            return Err(CodecError::NOT_SUPPORTED);
        }

        let mut images = Vec::with_capacity(sizes.len());
        let mut rest = pixels;
        for (width, height) in sizes {
            let source_pitch = storage_pitch(&metadata, &storage, width, height)?;
            let (source, after) = rest.split_at(source_pitch.slice);
            rest = after;
            images.push(if storage == Storage::Plain {
                Image::new(format, width, height, source.to_vec())?
            } else {
                let mut image = Image::zeroed(format, width, height)?;
                let pitch = image.row_pitch();
                let rows = image.pixels_mut().chunks_exact_mut(pitch);
                for (row, source) in rows.zip(source.chunks_exact(source_pitch.row)) {
                    storage.convert_row(source, row, palette);
                }
                image
            });
        }
        Ok(Self { metadata, images })
    }
}

/// The layout of an image in the file.
fn storage_pitch(metadata: &Metadata, storage: &Storage, width: usize, height: usize) -> Result<crate::format::Pitch> {
    let bits = storage.bits().unwrap_or_else(|| bits_per_pixel(metadata.format));
    pitch_with_bits(metadata.format, width, height, bits)
}
