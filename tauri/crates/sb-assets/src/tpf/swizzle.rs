//! The order consoles store texels in: a Z-order curve through the whole image on PS3, through tiles of 8 x 8 on PS4, and
//! nested tiles on Xbox 360 and PS5. The results match those of the DrSwizzler library that SoulsFormats uses, also for
//! sizes that aren't powers of two and for data that is too short.
//!
//! Sizes here are in elements: blocks for compressed formats, else pixels.

use super::DxgiFormat;
use sb_io::{Error, Result};

/// The size of a format's smallest unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ElementSize {
    /// Width and height in pixels: 4 or 1.
    pub block: i64,
    pub bytes: i64,
    pub bits_per_pixel: i64,
}

impl ElementSize {
    pub fn of(format: DxgiFormat) -> Self {
        let bits_per_pixel = i64::from(format.bits_per_pixel());
        let block = if format.is_block_compressed() { 4 } else { 1 };
        Self { block, bytes: bits_per_pixel * block * block / 8, bits_per_pixel }
    }

    /// The bytes of an image, not counting that blocks can't be split.
    pub fn image_size(self, width: i64, height: i64) -> i64 {
        self.bits_per_pixel * width * height / 8
    }

    fn index(self, elements: i64) -> usize {
        (elements * self.bytes) as usize
    }

    fn image(self, width: i64, height: i64, least: i64) -> Result<Vec<u8>> {
        let size = self.image_size(width, height).max(self.bytes).max(least);
        // Images are never larger than what they are read from, but for a multiple in odd sizes
        usize::try_from(size)
            .ok()
            .filter(|&size| size <= i32::MAX as usize)
            .map(|size| vec![0; size])
            .ok_or_else(|| Error::invalid_data(format!("A texture is too large: {width} x {height}")))
    }
}

fn copy(from: &[u8], from_start: usize, to: &mut [u8], to_start: usize, count: usize) -> Result<()> {
    let from = from.get(from_start..from_start + count);
    let to = to.get_mut(to_start..to_start + count);
    match (from, to) {
        (Some(from), Some(to)) => {
            to.copy_from_slice(from);
            Ok(())
        }
        _ => Err(Error::invalid_data("A texture's data is too short for its size")),
    }
}

/// The place in a row-major image of the nth element in Z-order.
fn morton(n: i64, width: i64, height: i64) -> i64 {
    let (mut n, mut width_left, mut height_left) = (n, width, height);
    let (mut x, mut y, mut x_bit, mut y_bit) = (0, 0, 1, 1);
    while width_left > 1 || height_left > 1 {
        if width_left > 1 {
            x += x_bit * (n & 1);
            n >>= 1;
            x_bit *= 2;
            width_left >>= 1;
        }
        if height_left > 1 {
            y += y_bit * (n & 1);
            n >>= 1;
            y_bit *= 2;
            height_left >>= 1;
        }
    }
    y * width + x
}

pub(super) fn ps3_deswizzle(data: Vec<u8>, width: i64, height: i64, size: ElementSize) -> Result<Vec<u8>> {
    if size.bytes >= data.len() as i64 {
        return Ok(data);
    }
    let mut image = size.image(width, height, 0)?;
    let (columns, rows) = (width / size.block, height / size.block);
    for i in 0..columns * rows {
        copy(&data, size.index(i), &mut image, size.index(morton(i, columns, rows)), size.bytes as usize)?;
    }
    Ok(image)
}

/// Calls with the places of each element: in the tiled data and, unless it is only padding, in the image.
fn for_each_ps4_element(
    columns: i64,
    rows: i64,
    mut action: impl FnMut(i64, Option<i64>) -> Result<bool>,
) -> Result<()> {
    let mut position = 0;
    for tile_y in 0..(rows + 7) / 8 {
        for tile_x in 0..(columns + 7) / 8 {
            for i in 0..64 {
                let in_tile = morton(i, 8, 8);
                let (x, y) = (tile_x * 8 + in_tile % 8, tile_y * 8 + in_tile / 8);
                if !action(position, (x < columns && y < rows).then_some(y * columns + x))? {
                    return Ok(());
                }
                position += 1;
            }
        }
    }
    Ok(())
}

pub(super) fn ps4_deswizzle(data: Vec<u8>, width: i64, height: i64, size: ElementSize) -> Result<Vec<u8>> {
    if size.bytes >= data.len() as i64 {
        return Ok(data);
    }
    let mut image = size.image(width, height, 0)?;
    for_each_ps4_element(width / size.block, height / size.block, |tiled, linear| {
        // Data that ends early leaves the rest of the image empty
        if size.index(tiled + 1) > data.len() {
            return Ok(false);
        }
        if let Some(linear) = linear {
            copy(&data, size.index(tiled), &mut image, size.index(linear), size.bytes as usize)?;
        }
        Ok(true)
    })?;
    Ok(image)
}

/// The result has at least the given size.
pub(super) fn ps4_swizzle(
    mut data: Vec<u8>,
    width: i64,
    height: i64,
    size: ElementSize,
    least: i64,
) -> Result<Vec<u8>> {
    let is_single = size.bytes >= data.len() as i64;
    if (data.len() as i64) < least {
        data.resize(least as usize, 0);
    }
    if is_single {
        return Ok(data);
    }
    let mut tiled_data = size.image(width, height, least)?;
    for_each_ps4_element(width / size.block, height / size.block, |tiled, linear| {
        if size.index(tiled + 1) > data.len() {
            return Ok(false);
        }
        if let Some(linear) = linear.filter(|&linear| size.index(linear) < data.len()) {
            copy(&data, size.index(linear), &mut tiled_data, size.index(tiled), size.bytes as usize)?;
        }
        Ok(true)
    })?;
    Ok(tiled_data)
}

/// The sizes in pixels that a texture's sides are multiples of on Xbox 360. SoulsFormats knows none for other formats.
fn xbox360_alignment(format: DxgiFormat) -> Option<(i64, i64)> {
    match format.0 {
        60..=65 => Some((64, 64)),
        48..=51 => Some((64, 32)),
        27..=32 | 87 | 90 | 91 => Some((32, 32)),
        70..=78 => Some((128, 128)),
        _ => None,
    }
}

/// Where an element is in tiles of 32 x 32, which the memory's banks make this complicated.
fn xbox360_offset(x: i64, y: i64, columns: i64, bytes_log2: u32) -> i64 {
    let tiles_per_row = (columns + 31) / 32;
    let macro_tile = ((x >> 5) + (y >> 5) * tiles_per_row) << (bytes_log2 + 7);
    let micro_tile = ((x & 7) + ((y & 0xE) << 2)) << bytes_log2;
    let offset = macro_tile + ((micro_tile & !0xF) << 1) + (micro_tile & 0xF) + ((y & 1) << 4);
    let bank = (((y & 8) >> 2) + (x >> 3)) & 3;
    let address =
        ((offset & !0x1FF) << 3) + ((y & 0x10) << 7) + ((offset & 0x1C0) << 2) + (bank << 6) + (offset & 0x3F);
    address >> bytes_log2
}

/// The data is big endian too. The result is as long as whole tiles are, and its rows as long as the image's.
pub(super) fn xbox360_deswizzle(
    mut data: Vec<u8>,
    width: i64,
    height: i64,
    format: DxgiFormat,
    size: ElementSize,
) -> Result<Vec<u8>> {
    if size.bytes < data.len() as i64 {
        let align = |value: i64, to: i64| (value + to - 1) / to * to;
        let (tiled_width, tiled_height) = match xbox360_alignment(format) {
            Some((x, y)) => (align(width, x), align(height, y)),
            None => (0, 0),
        };
        let (columns, tiled_columns, rows) = (width / size.block, tiled_width / size.block, tiled_height / size.block);
        let bytes = size.bytes as usize;
        let mut image = if rows == 0 { Vec::new() } else { size.image(tiled_width, tiled_height, 0)? };
        let columns_and_rows = (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)));
        for (element, (x, y)) in image.chunks_exact_mut(bytes.max(1)).zip(columns_and_rows) {
            let start = size.index(xbox360_offset(x, y, tiled_columns, size.bytes.ilog2()));
            // What the data doesn't have stays empty, also a part of an element
            let source = data.get(start..).unwrap_or_default();
            let count = source.len().min(bytes);
            element[..count].copy_from_slice(&source[..count]);
        }
        data = image;
    }
    if !data.len().is_multiple_of(2) {
        return Err(Error::invalid_data("A texture's data has an odd length"));
    }
    data.as_chunks_mut::<2>().0.iter_mut().for_each(|pair| pair.reverse());
    Ok(data)
}

/// Calls with the column and row of each element of a PS5 tile, in the order they are stored.
fn for_each_in_ps5_tile(size: ElementSize, mut action: impl FnMut(i64, i64) -> Result<bool>) -> Result<bool> {
    // Cells of 4 columns for pixels, and of 1 to 4 columns by 4 rows for blocks
    if size.block == 1 {
        for cell in 0..512 {
            let cell = morton(cell, 32, 16);
            for i in 0..32 {
                if !action(cell % 32 * 4 + i % 4, cell / 32 * 8 + i / 4)? {
                    return Ok(false);
                }
            }
        }
        return Ok(true);
    }
    let columns = match size.bytes {
        8 => 2,
        4 => 4,
        _ => 1,
    };
    for cell in 0..256 / columns {
        let cell = morton(cell, 16, 16 / columns);
        for i in 0..16 {
            for column in 0..columns {
                if !action((cell / 16 * 4 + i / 4) * columns + column, cell % 16 * 4 + i % 4)? {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

pub(super) fn ps5_deswizzle(data: Vec<u8>, width: i64, height: i64, size: ElementSize) -> Result<Vec<u8>> {
    if size.bytes >= data.len() as i64 {
        return Ok(data);
    }
    let mut image = size.image(width, height, 0)?;
    let (columns, rows) = (width / size.block, height / size.block);
    let tile = if size.block == 1 { 128 } else { 64 };
    let mut position = 0;
    for tile_y in 0..(rows + tile - 1) / tile {
        for tile_x in 0..(columns + tile - 1) / tile {
            let is_complete = for_each_in_ps5_tile(size, |x, y| {
                // The last 16 bytes are never read, which leaves an element empty if there is nothing after it
                if position + 16 >= data.len() {
                    return Ok(false);
                }
                let (x, y) = (tile_x * tile + x, tile_y * tile + y);
                if x < columns && y < rows {
                    copy(&data, position, &mut image, size.index(y * columns + x), size.bytes as usize)?;
                }
                position += size.bytes as usize;
                Ok(true)
            })?;
            if !is_complete {
                return Ok(image);
            }
        }
    }
    Ok(image)
}

/// The most bytes that a blank image of a negative width and height may have.
const MAX_NEGATIVE_SIZE: usize = 1 << 20;

/// Cuts an image of the given size out of the top left of a wider one.
pub(super) fn extract_tile(
    data: &[u8],
    data_width: i64,
    width: i64,
    height: i64,
    size: ElementSize,
) -> Result<Vec<u8>> {
    let bytes = usize::try_from(size.image_size(width, height)).ok();
    // Two negative sides have a positive product, which no data limits. SoulsFormats makes a blank image of them
    let bytes = bytes.filter(|&bytes| bytes <= data.len().max(MAX_NEGATIVE_SIZE));
    let mut image = vec![0; bytes.ok_or_else(|| Error::invalid_data("Negative texture size"))?];
    if size.bytes == 0 {
        return Ok(image);
    }
    let columns = width / size.block;
    for row in 0..height / size.block {
        let from = size.index(row * (data_width / size.block));
        copy(data, from, &mut image, size.index(row * columns), size.index(columns))?;
    }
    Ok(image)
}
