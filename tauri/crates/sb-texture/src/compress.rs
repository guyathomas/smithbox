//! Block compression of whole images.

use rayon::prelude::*;
use sb_assets::tpf::DxgiFormat;

use crate::block::{bc1, bc4, bc6h, bc7, Block};
use crate::convert::pixel::Pixel;
use crate::convert::{convert, convert_row, load_row, row_bytes, store_row, ALPHA_THRESHOLD};
use crate::error::{CodecError, Result};
use crate::format::{
    bits_per_pixel, block_bytes, dxgi, is_compressed, is_palettized, is_planar, is_typeless, is_valid,
};
use crate::image::Image;

/// Compresses an image to BC1 up to BC7. A block at the right or bottom edge that the image doesn't fill repeats
/// pixels. In BC1, pixels with less than half alpha become transparent.
pub fn compress(image: &Image, format: DxgiFormat) -> Result<Image> {
    let source = image.format();
    if is_compressed(source) || !is_compressed(format) {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    if is_typeless(format) || is_typeless(source) || is_planar(source) || is_palettized(source) {
        return Err(CodecError::NOT_SUPPORTED);
    }
    if bits_per_pixel(source) < 8 {
        return Err(CodecError::NOT_SUPPORTED);
    }

    let mut result = Image::zeroed(format, image.width(), image.height())?;
    let out = result.pixels_mut();
    match format.0 {
        dxgi::BC1_UNORM | dxgi::BC1_UNORM_SRGB => {
            encode_blocks(image, format, out, |block| bc1::encode_bc1(block, ALPHA_THRESHOLD))
        }
        dxgi::BC2_UNORM | dxgi::BC2_UNORM_SRGB => encode_blocks(image, format, out, bc1::encode_bc2),
        dxgi::BC3_UNORM | dxgi::BC3_UNORM_SRGB => encode_blocks(image, format, out, bc1::encode_bc3),
        dxgi::BC4_UNORM => encode_blocks(image, format, out, |block| bc4::encode_bc4(block, false)),
        dxgi::BC4_SNORM => encode_blocks(image, format, out, |block| bc4::encode_bc4(block, true)),
        dxgi::BC5_UNORM => encode_blocks(image, format, out, |block| bc4::encode_bc5(block, false)),
        dxgi::BC5_SNORM => encode_blocks(image, format, out, |block| bc4::encode_bc5(block, true)),
        dxgi::BC6H_UF16 | dxgi::BC6H_SF16 => {
            let signed = format.0 == dxgi::BC6H_SF16;
            encode_blocks(image, format, out, |block| bc6h::encode(block, signed))
        }
        // The one place that encodes BC7, which is slow enough to be worth doing on a graphics card
        _ => encode_blocks(image, format, out, |block| {
            bc7::encode(&block.map(|pixel| pixel.map(|value| (value * 255.0 + 0.5) as u8)))
        }),
    }?;
    Ok(result)
}

/// Encodes blocks one at a time, on all processor cores.
fn encode_blocks<const N: usize>(
    image: &Image,
    format: DxgiFormat,
    out: &mut [u8],
    encode: impl Fn(&Block<f32>) -> [u8; N] + Sync,
) -> Result<()> {
    let columns = image.width().div_ceil(4);
    out.par_chunks_exact_mut(columns * N).enumerate().try_for_each_init(
        || vec![[0.0; 4]; columns * 16],
        |rows, (y, out)| {
            load_blocks(image, format, y, rows)?;
            for (x, bytes) in out.as_chunks_mut::<N>().0.iter_mut().enumerate() {
                *bytes = encode(&block_at(rows, columns, x));
            }
            Ok(())
        },
    )
}

/// Loads the 4 rows of pixels of a row of blocks, converted for `format`. Where the image ends within a block, its
/// first two columns or rows are repeated.
fn load_blocks(image: &Image, format: DxgiFormat, y: usize, rows: &mut [Pixel]) -> Result<()> {
    const REPEATED: [usize; 4] = [0, 0, 0, 1];
    let stride = rows.len() / 4;
    let pitch = row_bytes(image)?;
    let sources = image.pixels().chunks_exact(pitch).skip(y * 4).take(4);
    let height = sources.len();
    for (source, row) in sources.zip(rows.chunks_exact_mut(stride)) {
        load_row(image.format(), source, &mut row[..image.width()])?;
        for x in image.width()..stride {
            row[x] = row[stride - 4 + REPEATED[x % 4]];
        }
        if image.format() != format {
            convert_row(image.format(), format, true, row)?;
        }
    }
    for (y, &repeated) in REPEATED.iter().enumerate().skip(height) {
        let from = repeated * stride;
        rows.copy_within(from..from + stride, y * stride);
    }
    Ok(())
}

fn block_at(rows: &[Pixel], columns: usize, x: usize) -> Block<f32> {
    std::array::from_fn(|i| rows[(i / 4) * columns * 4 + x * 4 + i % 4])
}

/// Decompresses an image to any uncompressed format.
pub fn decompress(image: &Image, format: DxgiFormat) -> Result<Image> {
    if !is_compressed(image.format()) || is_compressed(format) || !is_valid(format) {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    if is_typeless(format) || is_planar(format) || is_palettized(format) || bits_per_pixel(format) < 8 {
        return Err(CodecError::NOT_SUPPORTED);
    }
    let source = DxgiFormat(match image.format().0 {
        dxgi::BC1_TYPELESS => dxgi::BC1_UNORM,
        dxgi::BC2_TYPELESS => dxgi::BC2_UNORM,
        dxgi::BC3_TYPELESS => dxgi::BC3_UNORM,
        dxgi::BC4_TYPELESS => dxgi::BC4_UNORM,
        dxgi::BC5_TYPELESS => dxgi::BC5_UNORM,
        dxgi::BC6H_TYPELESS => dxgi::BC6H_UF16,
        dxgi::BC7_TYPELESS => dxgi::BC7_UNORM,
        other => other,
    });

    let mut result = Image::zeroed(format, image.width(), image.height())?;
    let (width, pitch) = (image.width(), row_bytes(&result)?);
    let columns = width.div_ceil(4);
    let block_rows = image.pixels().par_chunks_exact(columns * block_bytes(source) as usize);
    block_rows.zip(result.pixels_mut().par_chunks_mut(pitch * 4)).try_for_each_init(
        || vec![[0.0; 4]; columns * 16],
        |rows, (blocks, out)| {
            decode_blocks(source, blocks, rows)?;
            for (row, out) in rows.chunks_exact_mut(columns * 4).zip(out.chunks_exact_mut(pitch)) {
                let row = &mut row[..width];
                convert_row(source, format, false, row)?;
                // Any alpha at all is opaque here, unlike when converting
                store_row(format, row, out, 0.0)?;
            }
            Ok(())
        },
    )?;
    Ok(result)
}

/// The image in an uncompressed format, whether it is compressed now or not.
pub(crate) fn uncompressed(image: Image, format: DxgiFormat) -> Result<Image> {
    if image.format() == format {
        Ok(image)
    } else if is_compressed(image.format()) {
        decompress(&image, format)
    } else {
        convert(&image, format)
    }
}

/// Decodes a row of blocks into 4 rows of pixels.
fn decode_blocks(format: DxgiFormat, blocks: &[u8], rows: &mut [Pixel]) -> Result<()> {
    match format.0 {
        dxgi::BC1_UNORM | dxgi::BC1_UNORM_SRGB => scatter(blocks, rows, bc1::decode_bc1),
        dxgi::BC2_UNORM | dxgi::BC2_UNORM_SRGB => scatter(blocks, rows, bc1::decode_bc2),
        dxgi::BC3_UNORM | dxgi::BC3_UNORM_SRGB => scatter(blocks, rows, bc1::decode_bc3),
        dxgi::BC4_UNORM => scatter(blocks, rows, |block| bc4::decode_bc4(block, false)),
        dxgi::BC4_SNORM => scatter(blocks, rows, |block| bc4::decode_bc4(block, true)),
        dxgi::BC5_UNORM => scatter(blocks, rows, |block| bc4::decode_bc5(block, false)),
        dxgi::BC5_SNORM => scatter(blocks, rows, |block| bc4::decode_bc5(block, true)),
        dxgi::BC6H_UF16 => scatter(blocks, rows, |block| bc6h::decode(block, false)),
        dxgi::BC6H_SF16 => scatter(blocks, rows, |block| bc6h::decode(block, true)),
        dxgi::BC7_UNORM | dxgi::BC7_UNORM_SRGB => scatter(blocks, rows, |block| {
            bc7::decode(block).map(|pixel| pixel.map(|value| f32::from(value) * (1.0 / 255.0)))
        }),
        _ => return Err(CodecError::NOT_SUPPORTED),
    }
    Ok(())
}

fn scatter<const N: usize>(blocks: &[u8], rows: &mut [Pixel], decode: impl Fn(&[u8; N]) -> Block<f32>) {
    let stride = rows.len() / 4;
    for (x, block) in blocks.as_chunks::<N>().0.iter().enumerate() {
        let pixels = decode(block);
        for (y, pixels) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let start = y * stride + x * 4;
            rows[start..start + 4].copy_from_slice(pixels);
        }
    }
}
