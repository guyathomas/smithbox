//! Switch 2 textures (The Duskbloods). Their data is in the Tegra's block linear layout: GOBs of 64 bytes by 8 rows,
//! stacked into blocks of a power of two of GOBs, which gets smaller for mipmaps that fit in half a block. Each image
//! has all of its mipmaps, padded to the block size of the first.

use super::astc::{self, AstcFormat};
use super::{Dds, DxgiFormat, HeaderDxt10, PixelFormat, TexHeader, TexType, Texture};
use sb_io::{Error, Result};

const GOB_WIDTH: i64 = 64;
const GOB_HEIGHT: i64 = 8;
const GOB_SIZE: i64 = GOB_WIDTH * GOB_HEIGHT;

/// The highest block height that SoulsFormats can calculate with. The games have at most 4 or 5.
const MAX_BLOCK_HEIGHT_LOG2: i32 = 22;

/// The largest result, in bytes, that may be mostly blank because its data is missing.
const MAX_BLANK_SIZE: i64 = 1 << 28;

/// The size of a format's smallest unit: a block of texels, or a single one.
#[derive(Debug, Clone, Copy)]
struct Unit {
    width: i64,
    height: i64,
    bytes: i64,
}

impl Unit {
    fn of(format: DxgiFormat) -> Option<Self> {
        if let Some(astc) = AstcFormat::of(format) {
            return Some(Self { width: astc.block_width as i64, height: astc.block_height as i64, bytes: 16 });
        }
        let (size, bytes) = match format.0 {
            70..=72 | 79..=81 => (4, 8),                                    // BC1 and BC4
            73..=78 | 82..=84 | 94..=99 => (4, 16),                         // The other BC formats
            61 | 65 => (1, 1),                                              // R8, A8
            49 | 54 | 56 | 85 | 86 => (1, 2),                               // R8G8, R16, B5G6R5, B5G5R5A1
            24 | 26 | 27..=29 | 34 | 35 | 41 | 87 | 88 | 90..=93 => (1, 4), // R10G10B10A2, R8G8B8A8, R16G16, R32...
            10 | 11 | 16 => (1, 8),                                         // R16G16B16A16, R32G32
            2 => (1, 16),                                                   // R32G32B32A32
            _ => return None,
        };
        Some(Self { width: size, height: size, bytes })
    }
}

/// A mipmap's size in units, and its place in an image's data.
struct Mip {
    width: usize,
    height: usize,
    row_bytes: i64,
    rows: i64,
    block_height_log2: i32,
    offset: i64,
}

/// Makes a DDS file of a texture. ASTC, which PC graphics cards can't read, becomes R8G8B8A8.
pub(super) fn headerize(texture: &Texture, header: &TexHeader) -> Result<Vec<u8>> {
    let format = DxgiFormat(header.dxgi_format as u32);
    let astc = AstcFormat::of(format);
    let unit = Unit::of(format)
        .ok_or_else(|| Error::unsupported(format!("Unsupported Switch 2 texture format: {}", header.dxgi_format)))?;
    let is_cubemap = texture.r#type == TexType::Cubemap;
    let image_count = i64::from(header.texture_count.max(1)) * if is_cubemap { 6 } else { 1 };
    let base_log2 = header.unk2;
    if !(0..=MAX_BLOCK_HEIGHT_LOG2).contains(&base_log2) {
        return Err(Error::invalid_data(format!("Unexpected block height: {base_log2}")));
    }

    let (width, height) = (i32::from(header.width), i32::from(header.height));
    let mut mips = Vec::new();
    let mut image_size = 0;
    for level in 0..u32::from(texture.mipmaps.max(1)) {
        // More than 32 mipmaps start over with the full size, as in C#
        let mip_size = |value: i32| i64::from(value.wrapping_shr(level).max(1));
        let (width, height) = (mip_size(width), mip_size(height));
        let row_bytes = (width + unit.width - 1) / unit.width * unit.bytes;
        let rows = (height + unit.height - 1) / unit.height;

        let mut block_height_log2 = base_log2;
        while block_height_log2 > 0 && rows <= GOB_HEIGHT << (block_height_log2 - 1) {
            block_height_log2 -= 1;
        }
        let blocks = rows.div_ceil_positive(GOB_HEIGHT << block_height_log2);
        mips.push(Mip {
            width: width as usize,
            height: height as usize,
            row_bytes,
            rows,
            block_height_log2,
            offset: image_size,
        });
        image_size += row_bytes.div_ceil_positive(GOB_WIDTH) * blocks * (GOB_SIZE << block_height_log2);
    }
    let alignment = GOB_SIZE << base_log2;
    let image_stride = image_size.div_ceil_positive(alignment) * alignment;

    // Missing data leaves a part of the texture blank. When most of it is missing the size is likely wrong, but the
    // number of images may be too, with the first ones intact. Only what would take up a lot of memory fails
    let sum = |size: &dyn Fn(&Mip) -> i64| mips.iter().map(size).sum::<i64>().saturating_mul(image_count);
    let linear_size = sum(&|mip| mip.row_bytes * mip.rows);
    let result_size = if astc.is_some() { sum(&|mip| (mip.width * mip.height * 4) as i64) } else { linear_size };
    let last_start =
        ((image_count - 1).saturating_mul(image_stride)).saturating_add(mips.last().map_or(0, |mip| mip.offset));
    if result_size.max(last_start) > i32::MAX.into() {
        return Err(Error::invalid_data("The texture is too large"));
    }
    if result_size > MAX_BLANK_SIZE && linear_size > texture.bytes.len() as i64 * 2 {
        return Err(Error::invalid_data("The texture's data is much too short for its size"));
    }

    let mut pixels = Vec::with_capacity(result_size as usize);
    for image in 0..image_count {
        let image_start = image * image_stride;
        if image > 0 && image_start - image_stride >= texture.bytes.len() as i64 {
            // The image before was blank already, and this one is the same
            pixels.extend_from_within(pixels.len() - result_size as usize / image_count as usize..);
            continue;
        }
        for mip in &mips {
            let start = image_start + mip.offset;
            let linear = deswizzle(texture.bytes.get(start as usize..).unwrap_or_default(), mip);
            match astc {
                Some(astc) => pixels.extend(astc::decode(&linear, mip.width, mip.height, astc)?),
                None => pixels.extend(linear),
            }
        }
    }

    let mip_count = mips.len() as i32;
    let is_block_compressed = astc.is_none() && unit.width > 1;
    let mut dds = Dds { dw_width: width, dw_height: height, dw_mip_map_count: mip_count, ..Dds::default() };
    dds.dw_flags |= Dds::DDSD_MIPMAPCOUNT;
    let bytes = unit.bytes as i32;
    if is_block_compressed {
        dds.dw_flags |= Dds::DDSD_LINEARSIZE;
        dds.dw_pitch_or_linear_size = ((width + 3) / 4).max(1) * ((height + 3) / 4).max(1) * bytes;
    } else {
        dds.dw_flags |= Dds::DDSD_PITCH;
        dds.dw_pitch_or_linear_size = width * if astc.is_some() { 4 } else { bytes };
    }
    if mip_count > 1 {
        dds.dw_caps |= Dds::DDSCAPS_COMPLEX | Dds::DDSCAPS_MIPMAP;
    }
    if is_cubemap {
        dds.dw_caps |= Dds::DDSCAPS_COMPLEX;
        dds.dw_caps2 = Dds::DDSCAPS2_CUBEMAP_ALLFACES;
    }
    dds.ddspf = PixelFormat { dw_flags: PixelFormat::DDPF_FOURCC, dw_four_cc: "DX10".into(), ..PixelFormat::default() };
    dds.header10 = Some(HeaderDxt10 {
        dxgi_format: match astc {
            Some(AstcFormat { is_srgb: true, .. }) => DxgiFormat::R8G8B8A8_UNORM_SRGB,
            Some(_) => DxgiFormat::R8G8B8A8_UNORM,
            None => format,
        },
        misc_flag: if is_cubemap { HeaderDxt10::TEXTURECUBE } else { 0 },
        array_size: (if is_cubemap { image_count / 6 } else { image_count }) as u32,
        ..HeaderDxt10::default()
    });
    dds.write(&pixels)
}

trait DivCeil {
    /// For values that aren't negative.
    fn div_ceil_positive(self, by: Self) -> Self;
}

impl DivCeil for i64 {
    fn div_ceil_positive(self, by: i64) -> i64 {
        (self + by - 1) / by
    }
}

/// Puts a mipmap's rows of units one after another.
fn deswizzle(data: &[u8], mip: &Mip) -> Vec<u8> {
    let mut image = vec![0; (mip.row_bytes * mip.rows) as usize];
    let block_rows = GOB_HEIGHT << mip.block_height_log2;
    let block_size = GOB_SIZE << mip.block_height_log2;
    let row_of_blocks_size = mip.row_bytes.div_ceil_positive(GOB_WIDTH) * block_size;

    for (y, row) in (0..).zip(image.chunks_exact_mut(mip.row_bytes as usize)) {
        let y_in_gob = y % GOB_HEIGHT;
        // The bits of an address in a GOB are x0-3, y0-1, x4, y2, x5. Earlier Tegras have x0-3, y0, x4, y1-2, x5
        let row_start = y / block_rows * row_of_blocks_size
            + y % block_rows / GOB_HEIGHT * GOB_SIZE
            + ((y_in_gob & 3) << 4)
            + ((y_in_gob >> 2) << 7);
        for (x, run) in (0..).step_by(16).zip(row.chunks_mut(16)) {
            let x_in_gob = x % GOB_WIDTH;
            let start = row_start + x / GOB_WIDTH * block_size + (((x_in_gob >> 4) & 1) << 6) + ((x_in_gob >> 5) << 8);
            if let Some(source) = data.get(start as usize..start as usize + run.len()) {
                run.copy_from_slice(source);
            }
        }
    }
    image
}
