//! Editing sheets, which are large textures with an icon in each cell, without encoding them anew.
//!
//! Only the blocks that a cell touches are encoded, on every mip level. The header and all other blocks keep their
//! bytes, so the rest of a sheet doesn't get worse with each edit.

use sb_assets::tpf::DxgiFormat;

use crate::dds::{read_header, Dimension, Metadata, Storage, Texture};
use crate::encode::EncodedTexture;
use crate::error::{CodecError, TextureError};
use crate::files::decode_any;
use crate::format::{bits_per_pixel, compute_pitch, dxgi, full_mip_chain, is_compressed, is_planar, is_srgb, Pitch};
use crate::image::{Image, MAX_SIZE};
use crate::resample::resample;
use crate::{compress, convert, decompress, generate_mipmaps};

/// An image to put into a cell of a sheet. Cells may reach over the edges of the sheet, what is outside is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellPatch {
    /// Named in error messages.
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Scaled to the size of the cell if it has another.
    pub image: CellImage,
}

/// Where the image for a cell comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellImage {
    /// A file. The extension, with its dot, tells DDS files from the others.
    File { bytes: Vec<u8>, extension: String },
    /// An RGBA image with 8 bits a channel, such as one cut out of another sheet.
    Pixels(Image),
}

/// The smallest part of a format that can be written alone.
struct Unit {
    width: usize,
    height: usize,
    bytes: usize,
}

impl Unit {
    fn of(format: DxgiFormat) -> Self {
        let (width, height) = match format.0 {
            _ if is_compressed(format) => (4, 4),
            // Two pixels share their colour, and count as one with 32 bits.
            dxgi::R8G8_B8G8_UNORM | dxgi::G8R8_G8B8_UNORM | dxgi::YUY2 => (2, 1),
            _ => (1, 1),
        };
        let pixels = if is_compressed(format) { 16 } else { 1 };
        Self { width, height, bytes: bits_per_pixel(format) as usize * pixels / 8 }
    }
}

/// Puts images into cells of a sheet. The sheet has to be a 2D texture with up to 32 bits a pixel, but not BC6H.
pub fn patch(dds: &[u8], patches: &[CellPatch]) -> Result<EncodedTexture, TextureError> {
    let failed = |what: &str, error: CodecError| TextureError(format!("{what} ({error})"));
    let sheet = Texture::read_dds(dds).map_err(|e| failed("Failed to read the sheet", e))?;
    let header = read_header(dds).map_err(|e| failed("Failed to read the sheet", e))?;
    if !is_flat(&sheet.metadata) {
        return Err(TextureError("Cells can only be replaced on 2D textures".into()));
    }
    let Metadata { format, width, height, mip_levels, .. } = sheet.metadata;
    let bits = bits_per_pixel(format);
    let compressed = is_compressed(format);
    if matches!(format.0, dxgi::BC6H_UF16 | dxgi::BC6H_SF16)
        || bits == 0
        || bits > 32
        || (!compressed && !bits.is_multiple_of(8))
    {
        return Err(TextureError(format!("Cells can't be replaced in DXGI format {}", format.0)));
    }
    if !matches!(header.storage, Storage::Plain | Storage::NoAlpha { .. }) {
        return Err(TextureError("Cells can't be replaced in a DDS file of such an old format".into()));
    }

    // The sheet's own colour space is kept, so that no colours are converted.
    let working = DxgiFormat(if is_srgb(format) { dxgi::R8G8B8A8_UNORM_SRGB } else { dxgi::R8G8B8A8_UNORM });
    let decoded = sheet.images.into_iter().next().ok_or(CodecError::FAILED).and_then(|top| {
        if format == working {
            Ok(top)
        } else if compressed {
            decompress(&top, working)
        } else {
            convert(&top, working)
        }
    });
    let mut top = decoded.map_err(|e| failed("Failed to decode the sheet", e))?;
    for patch in patches {
        paste(&mut top, patch).map_err(|e| TextureError(format!("{}: {e}", patch.name)))?;
    }
    let levels = generate_mipmaps(top, mip_levels).map_err(|e| failed("Failed to generate mipmaps", e))?;

    let unit = Unit::of(format);
    let mut output = dds.to_vec();
    let mut rest = &mut output[header.size..];
    for (level, image) in levels.iter().enumerate() {
        let pitch = compute_pitch(format, image.width(), image.height())
            .map_err(|_| TextureError("Failed to compute the sheet's layout".into()))?;
        let (stored, after) = rest.split_at_mut_checked(pitch.slice).ok_or_else(too_short)?;
        rest = after;
        for patch in patches {
            let columns = touched(patch.x, patch.width, level, unit.width, image.width());
            let rows = touched(patch.y, patch.height, level, unit.height, image.height());
            if columns.is_empty() || rows.is_empty() {
                continue;
            }
            let (x, y) = (columns.start / unit.width, rows.start / unit.height);
            let region = image.crop(columns, rows).map_err(|e| failed("Failed to copy a region", e))?;
            let region = if compressed {
                compress(&region, format).map_err(|e| failed("Failed to compress a region", e))?
            } else if format == working {
                region
            } else {
                convert(&region, format).map_err(|e| failed("Failed to convert a region", e))?
            };
            let lines = stored.chunks_exact_mut(pitch.row).skip(y);
            for (line, new) in lines.zip(region.pixels().chunks_exact(region.row_pitch())) {
                line[x * unit.bytes..][..new.len()].copy_from_slice(new);
            }
        }
    }
    Ok(EncodedTexture { dds: output, width, height, mip_levels, format, passed_through: false })
}

fn is_flat(metadata: &Metadata) -> bool {
    metadata.array_size == 1 && metadata.depth == 1 && metadata.dimension == Dimension::Texture2D
}

fn too_short() -> TextureError {
    TextureError("The sheet's data is shorter than its header says".into())
}

/// The pixels of a mip level that a cell covers in one direction, grown to whole units.
fn touched(start: i32, length: i32, level: usize, unit: usize, size: usize) -> std::ops::Range<usize> {
    let (start, end) = (i64::from(start), i64::from(start) + i64::from(length));
    // Negative positions are outside the level.
    let first = (start.max(0) >> level) as usize / unit * unit;
    let end = (end.max(0) as usize).div_ceil(1 << level).div_ceil(unit) * unit;
    first.min(size)..end.min(size)
}

/// Scales an image to its cell and copies what is inside the sheet.
fn paste(sheet: &mut Image, patch: &CellPatch) -> Result<(), TextureError> {
    let decoded;
    let image = match &patch.image {
        CellImage::File { bytes, extension } => {
            decoded = decode_any(bytes, extension)?;
            &decoded
        }
        CellImage::Pixels(image) if matches!(image.format().0, dxgi::R8G8B8A8_UNORM | dxgi::R8G8B8A8_UNORM_SRGB) => {
            image
        }
        CellImage::Pixels(image) => {
            return Err(TextureError(format!("the image has DXGI format {} and not RGBA", image.format().0)));
        }
    };
    let size = usize::try_from(patch.width).ok().zip(usize::try_from(patch.height).ok());
    let Some((width, height)) = size.filter(|&(width, height)| width > 0 && height > 0) else {
        return Err(TextureError("the cell is empty".into()));
    };
    let columns = visible(patch.x, width, sheet.width());
    let rows = visible(patch.y, height, sheet.height());
    if columns.is_empty() || rows.is_empty() {
        return Ok(());
    }

    let (left, top) = (patch.x.max(0) as usize, patch.y.max(0) as usize);
    let row_bytes = columns.len() * 4;
    let pixels = if (image.width(), image.height()) == (width, height) {
        let part = image.crop(columns, rows).map_err(|e| TextureError(format!("Failed to copy a region ({e})")))?;
        part.into_pixels()
    } else {
        resample(image.pixels(), (image.width(), image.height()), (width, height), columns, rows)
    };
    let pitch = sheet.row_pitch();
    for (line, new) in sheet.pixels_mut().chunks_exact_mut(pitch).skip(top).zip(pixels.chunks_exact(row_bytes)) {
        line[left * 4..][..row_bytes].copy_from_slice(new);
    }
    Ok(())
}

/// The part of a cell that is inside the sheet, counted from the start of the cell.
fn visible(position: i32, length: usize, sheet: usize) -> std::ops::Range<usize> {
    let before = if position < 0 { position.unsigned_abs() as usize } else { 0 };
    let after = sheet.saturating_sub(position.max(0) as usize) + before;
    before.min(length)..after.min(length)
}

/// Makes a sheet larger, with the old pixels at the top left and transparent ones elsewhere. No block is encoded anew,
/// and cells keep their positions. Format, header style and number of mip levels stay.
pub fn grow(dds: &[u8], width: usize, height: usize) -> Result<EncodedTexture, TextureError> {
    let header = read_header(dds).map_err(|e| TextureError(format!("Failed to read the sheet ({e})")))?;
    if !is_flat(&header.metadata) {
        return Err(TextureError("Only 2D sheets can grow".into()));
    }
    let Metadata { format, width: old_width, height: old_height, mip_levels, .. } = header.metadata;
    if width < old_width || height < old_height {
        return Err(TextureError("A sheet can only grow".into()));
    }
    if width > MAX_SIZE || height > MAX_SIZE {
        return Err(TextureError(format!("A sheet can't be larger than {MAX_SIZE}x{MAX_SIZE}")));
    }
    let bits = bits_per_pixel(format);
    let compressed = is_compressed(format);
    if bits == 0 || (!compressed && !bits.is_multiple_of(8)) || is_planar(format) {
        return Err(TextureError(format!("DXGI format {} can't grow", format.0)));
    }
    if header.storage.bits().is_some() {
        return Err(TextureError("A DDS file of such an old format can't grow".into()));
    }
    if mip_levels > full_mip_chain(width, height) {
        return Err(TextureError("Too many mip levels for the new size".into()));
    }

    let clear = if compressed {
        let working = if is_srgb(format) { dxgi::R8G8B8A8_UNORM_SRGB } else { dxgi::R8G8B8A8_UNORM };
        Image::zeroed(DxgiFormat(working), 4, 4)
            .and_then(|block| compress(&block, format))
            .map_err(|e| TextureError(format!("Failed to encode a transparent block ({e})")))?
            .into_pixels()
    } else {
        vec![0; bits as usize / 8]
    };

    let levels = (0..mip_levels)
        .map(|level| {
            let pitch =
                |width: usize, height: usize| compute_pitch(format, (width >> level).max(1), (height >> level).max(1));
            Ok((pitch(old_width, old_height)?, pitch(width, height)?))
        })
        .collect::<Result<Vec<(Pitch, Pitch)>, CodecError>>()
        .map_err(|_| TextureError("Failed to compute the sheet's layout".into()))?;
    let old_size: usize = levels.iter().map(|(old, _)| old.slice).sum();
    let new_size: usize = levels.iter().map(|(_, new)| new.slice).sum();
    let mut old = dds[header.size..].get(..old_size).ok_or_else(too_short)?;

    let mut output = Vec::with_capacity(header.size + new_size);
    output.extend_from_slice(&dds[..header.size]);
    let top = levels[0].1;
    let number = |value: usize| (value as u32).to_le_bytes();
    output[0x0C..0x10].copy_from_slice(&number(height));
    output[0x10..0x14].copy_from_slice(&number(width));
    output[0x14..0x18].copy_from_slice(&number(if compressed { top.slice } else { top.row }));
    for (old_pitch, new_pitch) in levels {
        let start = output.len();
        output.resize(start + new_pitch.slice, 0);
        for unit in output[start..].chunks_exact_mut(clear.len()) {
            unit.copy_from_slice(&clear);
        }
        let (stored, after) = old.split_at(old_pitch.slice);
        old = after;
        for (line, stored) in output[start..].chunks_exact_mut(new_pitch.row).zip(stored.chunks_exact(old_pitch.row)) {
            line[..stored.len()].copy_from_slice(stored);
        }
    }
    debug_assert_eq!(output.len(), header.size + new_size);
    Ok(EncodedTexture { dds: output, width, height, mip_levels, format, passed_through: false })
}
