//! Turns console textures, which are stored without a header and in the console's own order, into DDS files, and DDS
//! files into those.

use super::swizzle::{
    extract_tile, ps3_deswizzle, ps4_deswizzle, ps4_swizzle, ps5_deswizzle, xbox360_deswizzle, ElementSize,
};
use super::{switch2, Dds, DxgiFormat, HeaderDxt10, PixelFormat, Platform, TexType, Texture};
use sb_io::{Error, Reader, Result, Writer};
use std::sync::Arc;

/// The mipmaps of one image, or for volume textures the images of one mipmap level.
pub(super) type Image = Vec<Vec<u8>>;

/// What a texture's data is once it has a header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderizedType {
    Dds,
    /// The PS4's own file format, which is left as it is.
    Gnf,
}

impl HeaderizedType {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Dds => ".dds",
            Self::Gnf => ".gnf",
        }
    }
}

/// The pixel format of a TPF's format number.
pub fn texture_format(format: u8) -> Option<DxgiFormat> {
    Some(match format {
        0 | 1 | 25 | 29 | 108 | 109 => DxgiFormat::BC1_UNORM,
        3 => DxgiFormat::BC2_UNORM,
        5 | 23 | 33 | 110 => DxgiFormat::BC3_UNORM,
        6 => DxgiFormat::B5G5R5A1_UNORM,
        8 | 10 | 105 => DxgiFormat::R8G8B8A8_UNORM,
        9 => DxgiFormat::B8G8R8A8_UNORM,
        16 | 26 => DxgiFormat::A8_UNORM,
        22 => DxgiFormat::R16G16B16A16_UNORM,
        24 | 103 => DxgiFormat::BC4_UNORM,
        100 | 113 | 115 => DxgiFormat::BC6H_UF16,
        102 | 106 | 107 => DxgiFormat::BC7_UNORM,
        104 => DxgiFormat::BC5_UNORM,
        112 => DxgiFormat::BC7_UNORM_SRGB,
        _ => return None,
    })
}

fn compressed_bytes_per_block(format: u8) -> Option<i32> {
    match format {
        0 | 1 | 24 | 25 | 29 | 103 | 108 | 109 => Some(8),
        3 | 5 | 23 | 33 | 100 | 102 | 104 | 106 | 107 | 110 | 112 | 113 | 115 => Some(16),
        _ => None,
    }
}

fn uncompressed_bytes_per_pixel(format: u8) -> Option<i32> {
    match format {
        16 | 26 => Some(1),
        6 => Some(2),
        8 | 9 | 10 | 105 => Some(4),
        22 => Some(8),
        _ => None,
    }
}

fn four_cc(format: u8) -> Option<&'static str> {
    match format {
        0 | 1 | 25 | 29 | 108 | 109 => Some("DXT1"),
        3 => Some("DXT3"),
        5 | 23 | 33 | 110 => Some("DXT5"),
        22 => Some("q\0\0\0"),
        24 | 103 => Some("ATI1"),
        104 => Some("ATI2"),
        _ => None,
    }
}

/// Whether the format needs a DX10 header.
fn is_dx10(format: DxgiFormat) -> bool {
    matches!(format.0 & 0xFF, 29 | 72 | 75 | 78 | 86 | 91 | 93..=99)
}

/// Gives the texture's data a DDS header, unless it already has one or is a GNF file. Works for every
/// platform but the Xbox One.
pub fn headerize(texture: &Texture) -> Result<(Arc<[u8]>, HeaderizedType)> {
    match texture.bytes.get(..4) {
        Some(b"DDS ") => return Ok((texture.bytes.clone(), HeaderizedType::Dds)),
        Some(b"GNF ") => return Ok((texture.bytes.clone(), HeaderizedType::Gnf)),
        Some(_) => (),
        None => return Err(Error::invalid_data("The texture has no data")),
    }
    let header = texture
        .header
        .as_ref()
        .ok_or_else(|| Error::invalid_data("The texture has neither a DDS header nor the information to make one"))?;
    let dxgi_format = DxgiFormat(header.dxgi_format as u32);
    if dxgi_format == DxgiFormat::UNKNOWN {
        return Err(Error::invalid_operation("Cannot headerize a texture with an unknown format."));
    }

    if texture.platform == Platform::NintendoSwitch2 {
        return Ok((switch2::headerize(texture, header)?.into(), HeaderizedType::Dds));
    }

    let format = texture.format;
    let (width, height) = (i32::from(header.width), i32::from(header.height));
    let depth = match (header.texture_count, texture.r#type) {
        (count @ 1.., _) => count,
        (_, TexType::Cubemap) => 6,
        _ => 1,
    };
    let mip_count = match texture.mipmaps {
        0 => determine_mip_count(width, height),
        count => count.into(),
    };

    let mut dds = Dds { dw_height: height, dw_width: width, dw_mip_map_count: mip_count, ..Dds::default() };
    dds.dw_flags |= Dds::DDSD_MIPMAPCOUNT;
    if let Some(bytes) = compressed_bytes_per_block(format) {
        dds.dw_flags |= Dds::DDSD_LINEARSIZE;
        dds.dw_pitch_or_linear_size = ((width + 3) / 4).max(1) * bytes;
    } else if let Some(bytes) = uncompressed_bytes_per_pixel(format) {
        dds.dw_flags |= Dds::DDSD_PITCH;
        // An eighth of the right value, but nothing reads it
        dds.dw_pitch_or_linear_size = (width * bytes + 7) / 8;
    }
    if matches!(texture.r#type, TexType::Volume | TexType::TextureArray) {
        dds.dw_depth = depth;
    }
    if texture.r#type == TexType::Cubemap {
        dds.dw_caps |= Dds::DDSCAPS_COMPLEX;
        dds.dw_caps2 = Dds::DDSCAPS2_CUBEMAP_ALLFACES;
    } else if texture.r#type == TexType::Volume {
        dds.dw_caps2 = Dds::DDSCAPS2_VOLUME;
    }
    if mip_count > 1 {
        dds.dw_caps |= Dds::DDSCAPS_COMPLEX | Dds::DDSCAPS_MIPMAP;
    }
    dds.ddspf = pixel_format(format, dxgi_format);
    if is_dx10(dxgi_format) {
        dds.header10 = Some(HeaderDxt10 {
            dxgi_format,
            misc_flag: if texture.r#type == TexType::Cubemap { HeaderDxt10::TEXTURECUBE } else { 0 },
            ..HeaderDxt10::default()
        });
    }

    let size = ElementSize::of(dxgi_format);
    let layout =
        PixelLayout { width: width.into(), height: height.into(), depth: depth.into(), mip_count, dxgi_format, size };
    let br = &mut Reader::new(false, &texture.bytes);
    let mut pixels = match texture.platform {
        Platform::Xbone | Platform::NintendoSwitch2 => {
            return Err(Error::unsupported("Xbox One textures can't be turned into DDS files"))
        }
        // Without a width or height there are none to count
        _ if mip_count <= 0 => Vec::new(),
        Platform::Pc | Platform::Ps3 => read_ps3_images(br, &layout, format)?,
        Platform::Ps4 => read_ps4_images(br, &layout, texture.r#type)?,
        Platform::Xbox360 => read_xbox360_images(br, &layout)?,
        Platform::Ps5 => read_ps5_images(br, &layout)?,
    };
    dds.dw_mip_map_count = mip_count.max(0);
    if texture.platform == Platform::Ps5 {
        // SoulsFormats adds this for textures that somehow don't have enough data
        pixels.resize(pixels.len() + 0x100, 0);
    }
    Ok((dds.write(&pixels)?.into(), HeaderizedType::Dds))
}

fn pixel_format(format: u8, dxgi_format: DxgiFormat) -> PixelFormat {
    let mut ddspf = PixelFormat::default();
    if four_cc(format).is_some() || is_dx10(dxgi_format) {
        ddspf.dw_flags = PixelFormat::DDPF_FOURCC;
    }
    if is_dx10(dxgi_format) {
        ddspf.dw_four_cc = "DX10".into();
    } else if let Some(four_cc) = four_cc(format) {
        ddspf.dw_four_cc = four_cc.into();
    }

    const RGBA: u32 = PixelFormat::DDPF_ALPHAPIXELS | PixelFormat::DDPF_RGB;
    let (flags, bit_count, masks) = match format {
        6 => (RGBA, 16, [0x7C00, 0x3E0, 0x1F, 0x8000]),
        8 | 9 => (RGBA, 32, [0xFF0000, 0xFF00, 0xFF, 0xFF000000]),
        // The PS3's textures of this format really have 32 bits per pixel
        10 => (PixelFormat::DDPF_RGB, 24, [0xFF0000, 0xFF00, 0xFF, 0]),
        16 => (PixelFormat::DDPF_ALPHA, 8, [0, 0, 0, 0xFF]),
        105 => (RGBA, 32, [0xFF, 0xFF00, 0xFF0000, 0xFF000000]),
        _ => return ddspf,
    };
    ddspf.dw_flags |= flags;
    ddspf.dw_rgb_bit_count = bit_count;
    [ddspf.dw_r_bit_mask, ddspf.dw_g_bit_mask, ddspf.dw_b_bit_mask, ddspf.dw_a_bit_mask] = masks;
    ddspf
}

/// Rounds up, so that sizes which aren't powers of two get one mipmap too many.
pub(super) fn determine_mip_count(width: i32, height: i32) -> i32 {
    let levels = f64::from(width.max(height)).ln() / 2f64.ln();
    (levels.ceil() as i32).saturating_add(1)
}

struct PixelLayout {
    width: i64,
    height: i64,
    /// At least 1, but otherwise anything in damaged files.
    depth: i64,
    /// At least 1.
    mip_count: i32,
    dxgi_format: DxgiFormat,
    size: ElementSize,
}

impl PixelLayout {
    /// Whether the images are all empty, as in a format of unknown size. There can then be any number of them.
    fn is_empty(&self) -> bool {
        let (width, height) = (pad_to_block(self.width, self.size), pad_to_block(self.height, self.size));
        self.size.image_size(width, height).max(self.size.bytes) == 0
    }
}

fn pad_to_block(value: i64, size: ElementSize) -> i64 {
    ((value + size.block - 1).div_euclid(size.block) * size.block).max(size.block)
}

fn read_ps3_images(br: &mut Reader, layout: &PixelLayout, format: u8) -> Result<Vec<u8>> {
    let size = layout.size;
    let mut pixels = Vec::new();
    if layout.is_empty() {
        return Ok(pixels);
    }
    for _ in 0..layout.depth {
        br.pad(0x80)?;
        for level in 0..layout.mip_count {
            let scale = 1i64 << level.min(31);
            let (width, height) = (pad_to_block(layout.width / scale, size), pad_to_block(layout.height / scale, size));
            let mip = read_bytes(br, size.image_size(width, height).max(size.bytes))?;
            pixels.extend(if layout.dxgi_format == DxgiFormat::R8G8B8A8_UNORM || matches!(format, 9 | 26) {
                ps3_deswizzle(mip, width, height, size)?
            } else {
                mip
            });
        }
    }
    Ok(pixels)
}

fn read_bytes(br: &mut Reader, count: i64) -> Result<Vec<u8>> {
    let count = usize::try_from(count).map_err(|_| Error::invalid_data("A texture has a negative size"))?;
    Ok(br.read_bytes(count)?.to_vec())
}

/// The images one after another, each starting at a multiple of 0x80. Nothing is swizzled, although reading undoes
/// that for uncompressed formats: SoulsFormats doesn't either.
pub(super) fn write_ps3_images(images: &[Image]) -> Result<Vec<u8>> {
    let mut bw = Writer::new(false);
    for image in images {
        bw.pad(0x80)?;
        image.iter().for_each(|mip| bw.write_bytes(mip));
    }
    bw.finish()
}

/// As in SoulsFormats, a size of zero or below is taken up to a tile as well.
fn pad_to_tile(value: i64, tile: i64) -> i64 {
    (if value % tile != 0 { value + tile - value % tile } else { value }).max(tile)
}

/// The size a PS4 mipmap is swizzled at: whole tiles of 8 x 8 elements.
fn swizzled_size(width: i64, height: i64, size: ElementSize) -> (i64, i64, i64) {
    let (width, height) = (pad_to_tile(width, 8 * size.block), pad_to_tile(height, 8 * size.block));
    (width, height, size.image_size(width, height))
}

fn next_mip_size(value: i64, least: i64) -> i64 {
    if value > least {
        value / 2
    } else {
        least
    }
}

/// The images of a level all come before those of the next.
fn read_ps4_images(br: &mut Reader, layout: &PixelLayout, r#type: TexType) -> Result<Vec<u8>> {
    let &PixelLayout { mut width, mut height, depth, mip_count, size, .. } = layout;
    // Each has a buffer of its own, also in a format of unknown size, unless there is only one
    if depth > br.length() {
        return Err(Error::invalid_data(format!("The texture is too short for {depth} images")));
    }
    let mut images = vec![Image::new(); usize::try_from(depth).unwrap_or(0)];
    let mut buffer_used = 0;
    let least = if depth > 1 { 0x400 } else { size.bytes * 0x40 };

    // Swizzling can go outside the bounds of the texture, so a single mipmap has the whole buffer
    let mut buffer_length = if mip_count == 1 { br.length() / depth } else { size.image_size(width, height) };
    buffer_length = buffer_length.max(least);
    for level in 0..mip_count {
        if level != 0 && buffer_length != least {
            buffer_length = (buffer_length / 4).max(least);
        }
        let (swizzled_width, swizzled_height, swizzled_length) = swizzled_size(width, height, size);
        buffer_length = buffer_length.max(swizzled_length);

        for image in &mut images {
            br.set_position(buffer_used);
            let mut mip = read_bytes(br, buffer_length)?;
            buffer_used += buffer_length;
            if size.image_size(width, height) <= size.bytes {
                mip.resize(size.bytes as usize, 0);
            } else {
                mip = ps4_deswizzle(mip, swizzled_width, swizzled_height, size)?;
                if (swizzled_width, swizzled_height) != (width, height) {
                    mip = extract_tile(&mip, swizzled_width, width, height, size)?;
                }
            }
            image.push(mip);
        }
        width = next_mip_size(width, size.block);
        height = next_mip_size(height, size.block);

        // Cubemaps seem to pad to the size of 8 textures
        if r#type == TexType::Cubemap {
            buffer_used += (8 - depth) * buffer_length;
        }
    }
    Ok(images.concat().concat())
}

/// The images one after another, without padding. Only the largest mipmaps are right: small ones share a tile, which
/// SoulsFormats doesn't know either.
fn read_xbox360_images(br: &mut Reader, layout: &PixelLayout) -> Result<Vec<u8>> {
    let size = layout.size;
    let mut pixels = Vec::new();
    if layout.is_empty() {
        return Ok(pixels);
    }
    for _ in 0..layout.depth {
        for level in 0..layout.mip_count {
            let scale = 1i64 << level.min(31);
            let (width, height) = (pad_to_block(layout.width / scale, size), pad_to_block(layout.height / scale, size));
            let mip = read_bytes(br, size.image_size(width, height).max(size.bytes))?;
            let mip = xbox360_deswizzle(mip, width, height, layout.dxgi_format, size)?;
            pixels.extend(extract_tile(&mip, width, width, height, size)?);
        }
    }
    Ok(pixels)
}

/// A mipmap's part of an image on PS5, counted from the end.
struct Ps5Mip {
    width: i64,
    height: i64,
    buffer_length: i64,
    /// The length of this buffer and those after it.
    buffer_end: i64,
}

/// The images one after another, in parts of the same length. Each has its largest mipmap last, in a buffer half as
/// long as the image. Each next one has half the length, halved again if that is 0x400 or at least 0x10000.
fn read_ps5_images(br: &mut Reader, layout: &PixelLayout) -> Result<Vec<u8>> {
    let &PixelLayout { mut width, mut height, depth, mip_count, size, .. } = layout;
    let slice_length = br.length() / depth;
    let mut buffer_length = if mip_count > 1 { slice_length / 2 } else { slice_length };
    buffer_length = buffer_length.max(size.image_size(width, height));

    let mut mips = Vec::new();
    let mut buffer_end = 0;
    for level in 0..mip_count {
        if level != 0 && buffer_length != 0x100 {
            buffer_length /= 2;
            if buffer_length == 0x400 || buffer_length >= 0x10000 {
                buffer_length /= 2;
            }
        }
        // Tiles of 8 x 8 pixels here, not blocks
        let (tile_width, tile_height) = (pad_to_tile(width, 8), pad_to_tile(height, 8));
        buffer_length = buffer_length.max(size.image_size(tile_width, tile_height));
        buffer_end += buffer_length;
        if buffer_end > slice_length {
            return Err(Error::invalid_data("The texture is too short for its mipmaps"));
        }
        mips.push(Ps5Mip { width, height, buffer_length, buffer_end });
        width = next_mip_size(width, size.block);
        height = next_mip_size(height, size.block);
    }

    let mut pixels = Vec::new();
    if size.bits_per_pixel == 0 {
        return Ok(pixels);
    }
    for image in 0..depth {
        for &Ps5Mip { width, height, buffer_length, buffer_end } in &mips {
            br.set_position(slice_length * (depth - image) - buffer_end);
            let mut data = read_bytes(br, buffer_length)?;
            if size.image_size(width, height) <= size.bytes {
                data.resize(size.bytes as usize, 0);
            } else {
                let (tile_width, tile_height) = (pad_to_tile(width, 8), pad_to_tile(height, 8));
                data = ps5_deswizzle(data, tile_width, tile_height, size)?;
                if (tile_width, tile_height) != (width, height) {
                    data = extract_tile(&data, tile_width, width, height, size)?;
                }
            }
            pixels.extend(data);
        }
    }
    Ok(pixels)
}

/// The inverse of [`read_ps4_images`].
pub(super) fn write_ps4_images(mut images: Vec<Image>, dds: &Dds, r#type: TexType) -> Result<Vec<u8>> {
    if r#type == TexType::Cubemap && images.len() < 8 {
        let padding = images.first().map(|image| image.iter().map(|mip| vec![0; mip.len()]).collect());
        images.resize(8, padding.unwrap_or_default());
    }
    let max_mip_count = images.iter().map(Vec::len).max().unwrap_or(0);

    let size = ElementSize::of(dds.dxgi_format());
    let (mut width, mut height) = (i64::from(dds.dw_width), i64::from(dds.dw_height));

    // Each mipmap's buffer is sized as the read expects it: a quarter of the one before, no less than the slice
    // minimum or the swizzle tile. The mipmap's own size only agrees with that for square textures
    let least = if images.len() > 1 { 0x400 } else { size.bytes * 0x40 };
    let mut buffer_length = size.image_size(width, height).max(least);
    let mut bw = Writer::new(false);
    for level in 0..max_mip_count {
        let (swizzled_width, swizzled_height, swizzled_length) = swizzled_size(width, height, size);
        if level > 0 && buffer_length != least {
            buffer_length = (buffer_length / 4).max(least);
        }
        buffer_length = buffer_length.max(swizzled_length);
        // A single mipmap has its own size
        let mip_length = if max_mip_count > 1 { buffer_length } else { swizzled_length };

        for mip in images.iter_mut().filter_map(|image| image.get_mut(level)) {
            // One block or less is stored as it is, and what is smaller than the swizzle tile is placed in a
            // tile-sized image first; swizzled at its own size, the game's small mipmaps would be blank
            let mut buffer = std::mem::take(mip);
            if size.image_size(width, height) > size.bytes {
                if (swizzled_width, swizzled_height) != (width, height) {
                    buffer = expand_to_tile(&buffer, width, height, swizzled_width, swizzled_length, size)?;
                }
                buffer = ps4_swizzle(buffer, swizzled_width, swizzled_height, size, swizzled_length)?;
            }
            bw.write_bytes(&buffer);
            bw.write_pattern(usize::try_from(mip_length - buffer.len() as i64).unwrap_or(0), 0);
        }
        width = next_mip_size(width, size.block);
        height = next_mip_size(height, size.block);
    }
    bw.finish()
}

/// Copies an image to the top left of a larger one.
fn expand_to_tile(
    mip: &[u8],
    width: i64,
    height: i64,
    tile_width: i64,
    tile_length: i64,
    size: ElementSize,
) -> Result<Vec<u8>> {
    let too_large = |_| Error::invalid_data("A texture has a negative size");
    let mut tile = vec![0; usize::try_from(tile_length).map_err(too_large)?];
    let row_length = usize::try_from(width / size.block * size.bytes).map_err(too_large)?;
    let tile_row_length = usize::try_from(tile_width / size.block * size.bytes).map_err(too_large)?;
    if row_length > 0 && tile_row_length > 0 {
        let rows = usize::try_from(height / size.block).unwrap_or(0);
        for (row, tile_row) in mip.chunks_exact(row_length).zip(tile.chunks_exact_mut(tile_row_length)).take(rows) {
            tile_row[..row_length].copy_from_slice(row);
        }
    }
    Ok(tile)
}

/// The images of a DDS file, without its header.
pub(super) fn read_dds_images(dds: &Dds, bytes: &[u8]) -> Result<Vec<Image>> {
    let size = ElementSize::of(dds.dxgi_format());
    let sizes = 0..=0x10000;
    if !sizes.contains(&dds.dw_width) || !sizes.contains(&dds.dw_height) {
        return Err(Error::invalid_data(format!("Unexpected DDS size: {} x {}", dds.dw_width, dds.dw_height)));
    }
    let br = &mut Reader::new(false, bytes);
    br.set_position(dds.data_offset() as i64);

    // Damaged counts, in a format of unknown size, whose images would all be empty
    let is_damaged = |images: i64| size.bytes == 0 && images > bytes.len() as i64;

    let mut images = Vec::new();
    if dds.is_volume() {
        // This is SoulsFormats' reading: it makes an image smaller with each slice rather than with each mipmap, so
        // it is only right for volumes of a single slice or mipmap
        let mut depth = dds.dw_depth;
        let mip_count = i64::from(dds.dw_mip_map_count);
        // Volumes without a size or depth have empty images too
        if mip_count > bytes.len() as i64 || is_damaged(mip_count.saturating_mul(depth.into())) {
            return Err(Error::invalid_data("Unexpected DDS image count"));
        }
        for _ in 0..dds.dw_mip_map_count {
            let mut image = Image::new();
            let mut length = size.image_size(dds.dw_width.into(), dds.dw_height.into());
            for _ in 0..depth {
                image.push(read_bytes(br, length)?);
                length = (length / 4).max(size.bytes);
            }
            if depth != 1 {
                depth /= 2;
            }
            images.push(image);
        }
        return Ok(images);
    }

    let depth = match dds.dw_depth {
        _ if dds.is_cubemap() => 6,
        depth => depth.max(1),
    };
    let mip_count = dds.dw_mip_map_count.max(1);
    if is_damaged(i64::from(depth).saturating_mul(mip_count.into())) {
        return Err(Error::invalid_data("Unexpected DDS image count"));
    }
    for _ in 0..depth {
        let mut image = Image::new();
        for level in 0..mip_count {
            let mip_size = |value: i32| i64::from(value.wrapping_shr(level as u32).max(1));
            let (width, height) = (mip_size(dds.dw_width), mip_size(dds.dw_height));
            // Counted in blocks, since a side can reach the size of a block before the other
            let length = if size.block > 1 {
                (width as u64).div_ceil(size.block as u64) as i64
                    * (height as u64).div_ceil(size.block as u64) as i64
                    * size.bytes
            } else {
                size.image_size(width, height).max(size.bytes)
            };
            image.push(read_bytes(br, length)?);
        }
        images.push(image);
    }
    Ok(images)
}
