//! The order consoles store texels in: a Z-order curve through the whole image on PS3, and through tiles of 8 x 8 on
//! PS4. The results match those of the DrSwizzler library that SoulsFormats uses, also for sizes that aren't powers
//! of two and for data that is too short.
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

/// Cuts an image of the given size out of the top left of a wider one.
pub(super) fn extract_tile(
    data: &[u8],
    data_width: i64,
    width: i64,
    height: i64,
    size: ElementSize,
) -> Result<Vec<u8>> {
    let bytes = size.image_size(width, height);
    let mut image = vec![0; usize::try_from(bytes).map_err(|_| Error::invalid_data("Negative texture size"))?];
    let columns = width / size.block;
    for row in 0..height / size.block {
        let from = size.index(row * (data_width / size.block));
        copy(data, from, &mut image, size.index(row * columns), size.index(columns))?;
    }
    Ok(image)
}
