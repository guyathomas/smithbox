//! Scaling images, and the smaller and smaller copies of a texture that are drawn from afar.

use rayon::prelude::*;

use crate::convert::pixel::{linear_to_srgb, map_color, srgb_to_linear, Pixel};
use crate::convert::{load_row, row_bytes, store_row};
use crate::error::{CodecError, Result};
use crate::format::{full_mip_chain, is_compressed, is_palettized, is_planar, is_srgb, is_typeless};
use crate::image::{Image, MAX_SIZE};

/// Scales an image. An image of exactly twice the size is averaged, any other is interpolated between the two nearest
/// pixels in each direction. The colours of sRGB formats are mixed as light.
pub fn resize(image: &Image, width: usize, height: usize) -> Result<Image> {
    if width == 0 || height == 0 || width > MAX_SIZE || height > MAX_SIZE {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    if is_compressed(image.format()) {
        return Err(CodecError::NOT_SUPPORTED);
    }
    if image.width() == width * 2 && image.height() == height * 2 {
        halve(image, &mut None)
    } else {
        interpolate(image, width, height)
    }
}

/// Makes the mip levels of a texture, each from the one before. The image itself is the first. 0 levels means all of
/// them, down to a single pixel.
pub fn generate_mipmaps(image: Image, levels: usize) -> Result<Vec<Image>> {
    let longest = full_mip_chain(image.width(), image.height());
    let levels = if levels == 0 { longest } else { levels };
    if levels > longest {
        return Err(CodecError::INVALID_ARGUMENT);
    }
    let format = image.format();
    if is_compressed(format) || is_typeless(format) || is_planar(format) || is_palettized(format) {
        return Err(CodecError::NOT_SUPPORTED);
    }

    let halves = image.width().is_power_of_two() && image.height().is_power_of_two();
    let mut last_row = None;
    let mut chain = vec![image];
    while let Some(previous) = chain.last().filter(|_| chain.len() < levels) {
        let next = if halves {
            halve(previous, &mut last_row)?
        } else {
            interpolate(previous, (previous.width() / 2).max(1), (previous.height() / 2).max(1))?
        };
        chain.push(next);
    }
    Ok(chain)
}

/// Loads a row as light.
fn load(image: &Image, y: usize, row: &mut [Pixel]) -> Result<()> {
    let pitch = row_bytes(image)?;
    let source = image.pixels().get(y * pitch..).ok_or(CodecError::FAILED)?;
    load_row(image.format(), &source[..pitch], row)?;
    if is_srgb(image.format()) {
        for pixel in row {
            *pixel = map_color(pixel, srgb_to_linear);
        }
    }
    Ok(())
}

fn store(image: &Image, row: &mut [Pixel], out: &mut [u8]) -> Result<()> {
    if is_srgb(image.format()) {
        for pixel in &mut *row {
            *pixel = map_color(pixel, linear_to_srgb);
        }
    }
    store_row(image.format(), row, out, 0.0)
}

/// Averages 4 pixels to one. A side of one pixel stays.
///
/// DirectXTex has a flaw for wide textures that games' files have too: once the height is 1, the lower right one of the
/// 4 pixels isn't taken from the image, but from the second row of the last image that had two. `last_row` keeps that
/// row from one level to the next.
fn halve(image: &Image, last_row: &mut Option<Vec<Pixel>>) -> Result<Image> {
    let (width, height) = (image.width(), image.height());
    let mut result = Image::zeroed(image.format(), (width / 2).max(1), (height / 2).max(1))?;
    let pitch = row_bytes(&result)?;
    // The pixel to the right.
    let next = usize::from(width > 1);

    if height == 1 {
        let mut row = vec![[0.0; 4]; width];
        load(image, 0, &mut row)?;
        let lower = last_row.as_ref().filter(|_| width > 1).unwrap_or(&row);
        let mut target: Vec<Pixel> = (0..result.width())
            .map(|x| average(row[x * 2], row[x * 2], row[x * 2 + next], lower[x * 2 + next]))
            .collect();
        store(image, &mut target, result.pixels_mut())?;
        return Ok(result);
    }

    result.pixels_mut().par_chunks_exact_mut(pitch).enumerate().try_for_each_init(
        || [vec![[0.0; 4]; width], vec![[0.0; 4]; width], vec![[0.0; 4]; (width / 2).max(1)]],
        |[upper, lower, target], (y, out)| {
            load(image, y * 2, upper)?;
            load(image, y * 2 + 1, lower)?;
            for (x, pixel) in target.iter_mut().enumerate() {
                *pixel = average(upper[x * 2], lower[x * 2], upper[x * 2 + next], lower[x * 2 + next]);
            }
            store(image, target, out)
        },
    )?;
    if height == 2 {
        let mut row = vec![[0.0; 4]; width];
        load(image, 1, &mut row)?;
        *last_row = Some(row);
    }
    Ok(result)
}

fn average(a: Pixel, b: Pixel, c: Pixel, d: Pixel) -> Pixel {
    std::array::from_fn(|i| (a[i] + b[i] + c[i] + d[i]) * 0.25)
}

/// The two pixels of the source next to a pixel of the target, and how much of each it gets.
struct Neighbours {
    first: usize,
    second: usize,
    first_weight: f32,
    second_weight: f32,
}

fn neighbours(source: usize, target: usize) -> impl Fn(usize) -> Neighbours {
    let scale = source as f32 / target as f32;
    move |position| {
        let center = (position as f32 + 0.5) * scale + 0.5;
        let second = center as usize;
        let first_weight = 1.0 + second as f32 - center;
        Neighbours {
            first: second.saturating_sub(1).min(source - 1),
            second: second.min(source - 1),
            first_weight,
            second_weight: 1.0 - first_weight,
        }
    }
}

fn interpolate(image: &Image, width: usize, height: usize) -> Result<Image> {
    let mut result = Image::zeroed(image.format(), width, height)?;
    let pitch = row_bytes(&result)?;
    let columns: Vec<Neighbours> = (0..width).map(neighbours(image.width(), width)).collect();
    let rows = neighbours(image.height(), height);

    // Each thread keeps the two rows it loaded last, as the next one often needs them too.
    let empty = || (usize::MAX, vec![[0.0; 4]; image.width()]);
    result.pixels_mut().par_chunks_exact_mut(pitch).enumerate().try_for_each_init(
        || (empty(), empty(), vec![[0.0; 4]; width]),
        |(upper, lower, target), (y, out)| {
            let row = rows(y);
            if lower.0 == row.first {
                std::mem::swap(upper, lower);
            }
            for (loaded, wanted) in [(&mut *upper, row.first), (&mut *lower, row.second)] {
                if loaded.0 != wanted {
                    load(image, wanted, &mut loaded.1)?;
                    loaded.0 = wanted;
                }
            }
            for (pixel, column) in target.iter_mut().zip(&columns) {
                let [a, b] = [&upper.1, &lower.1].map(|row| (row[column.first], row[column.second]));
                *pixel = std::array::from_fn(|i| {
                    (a.0[i] * column.first_weight + a.1[i] * column.second_weight) * row.first_weight
                        + (b.0[i] * column.first_weight + b.1[i] * column.second_weight) * row.second_weight
                });
            }
            store(image, target, out)
        },
    )?;
    Ok(result)
}
