//! Scaling as ImageSharp does it: bicubic, on colours multiplied by their alpha.

use std::ops::Range;

use rayon::prelude::*;

use crate::convert::pixel::Pixel;

/// How many rows are made at once. Each batch calculates the rows of the source it needs for itself.
const BATCH: usize = 64;
/// How many pixels of a batch are kept between the two directions. Batches that need more, as when a large image becomes
/// a small one, are made in several pieces side by side.
const KEPT: usize = 1 << 20;

/// The pixels of the source that make up one of the target, along one direction.
struct Kernel {
    start: usize,
    weights: Vec<f32>,
}

impl Kernel {
    fn end(&self) -> usize {
        self.start + self.weights.len()
    }
}

/// Scales an RGBA image to `target` and returns the part of it within `columns` and `rows`.
pub(crate) fn resample(
    pixels: &[u8],
    (width, height): (usize, usize),
    target: (usize, usize),
    columns: Range<usize>,
    rows: Range<usize>,
) -> Vec<u8> {
    let row_bytes = columns.len() * 4;
    let mut result = vec![0; row_bytes * rows.len()];
    if result.is_empty() {
        return result;
    }
    let across = kernels(width, target.0, columns);
    let down = kernels(height, target.1, rows);

    result.par_chunks_mut(row_bytes * BATCH).zip(down.par_chunks(BATCH)).for_each(|(out, down)| {
        let needed = span(down);
        let piece = (KEPT / needed.len()).max(1);
        for (i, across) in across.chunks(piece).enumerate() {
            // The rows scaled across, with each column in one piece.
            let mut scaled = vec![[0.0; 4]; across.len() * needed.len()];
            let used = span(across);
            let mut row = vec![[0.0; 4]; used.len()];
            for (y, line) in needed.clone().enumerate() {
                let start = (line * width + used.start) * 4;
                for (pixel, bytes) in row.iter_mut().zip(pixels[start..].as_chunks::<4>().0) {
                    *pixel = load(bytes);
                }
                for (column, kernel) in scaled.chunks_exact_mut(needed.len()).zip(across) {
                    column[y] = combine(&kernel.weights, &row[kernel.start - used.start..]);
                }
            }
            for (out, kernel) in out.chunks_exact_mut(row_bytes).zip(down) {
                let out = out[i * piece * 4..].as_chunks_mut::<4>().0;
                for (bytes, column) in out.iter_mut().zip(scaled.chunks_exact(needed.len())) {
                    *bytes = store(combine(&kernel.weights, &column[kernel.start - needed.start..]));
                }
            }
        }
    });
    result
}

/// Everything that the kernels use of the source.
fn span(kernels: &[Kernel]) -> Range<usize> {
    let start = kernels.iter().map(|kernel| kernel.start).min().unwrap_or(0);
    let end = kernels.iter().map(Kernel::end).max().unwrap_or(0);
    start..end
}

fn load(bytes: &[u8; 4]) -> Pixel {
    let [red, green, blue, alpha] = bytes.map(|value| f32::from(value) / 255.0);
    [red * alpha, green * alpha, blue * alpha, alpha]
}

fn store([red, green, blue, alpha]: Pixel) -> [u8; 4] {
    let pixel =
        if alpha == 0.0 { [red, green, blue, alpha] } else { [red / alpha, green / alpha, blue / alpha, alpha] };
    pixel.map(|value| (value * 255.0 + 0.5) as u8)
}

/// Adds up the pixels by their weights, in the order ImageSharp's vectors do: four sums side by side, which are added at
/// the end.
fn combine(weights: &[f32], pixels: &[Pixel]) -> Pixel {
    let pixels = &pixels[..weights.len()];
    let (four_weights, rest_weights) = weights.as_chunks::<4>();
    let (four_pixels, rest_pixels) = pixels.as_chunks::<4>();
    let mut sums = [[0.0; 4]; 4];
    for (weights, pixels) in four_weights.iter().zip(four_pixels) {
        for i in 0..4 {
            sums[i] = add_part(sums[i], weights[i], &pixels[i]);
        }
    }
    let [mut even, mut odd] = [add(sums[0], sums[2]), add(sums[1], sums[3])];
    let (two_weights, last_weight) = rest_weights.as_chunks::<2>();
    let (two_pixels, last_pixel) = rest_pixels.as_chunks::<2>();
    for (weights, pixels) in two_weights.iter().zip(two_pixels) {
        even = add_part(even, weights[0], &pixels[0]);
        odd = add_part(odd, weights[1], &pixels[1]);
    }
    let mut sum = add(even, odd);
    for (weight, pixel) in last_weight.iter().zip(last_pixel) {
        sum = add_part(sum, *weight, pixel);
    }
    sum
}

fn add(a: Pixel, b: Pixel) -> Pixel {
    std::array::from_fn(|i| a[i] + b[i])
}

/// ImageSharp multiplies and adds with a single rounding. A double holds the exact product, so this does the same without
/// asking for a processor that can.
fn add_part(sum: Pixel, weight: f32, pixel: &Pixel) -> Pixel {
    std::array::from_fn(|i| (f64::from(weight) * f64::from(pixel[i]) + f64::from(sum[i])) as f32)
}

/// The kernels of the pixels within `wanted`.
fn kernels(source: usize, target: usize, wanted: Range<usize>) -> Vec<Kernel> {
    let ratio = source as f64 / target as f64;
    let scale = ratio.max(1.0);
    let radius = ceil(scale * 2.0);

    // The weights repeat, but for those near both ends, which lack pixels on one side. ImageSharp calculates the first
    // ones and uses them again. Calculating every one would round otherwise.
    let divisor = greatest_common_divisor(source, target);
    let (period, source_period) = (target / divisor, source / divisor);
    let first_whole = (radius - (ratio - 1.0) * 0.5 - 1.0) / ratio;
    let mut corner = ceil(first_whole);
    if is_zero(first_whole - corner) {
        corner += 1.0;
    }
    let corner = corner as usize;
    let repeats = 2 * (corner + period) < target;

    wanted
        .map(|position| {
            let repetitions = if repeats && position >= corner + period && position < target - corner {
                (position - corner) / period
            } else {
                0
            };
            let mut kernel = kernel(source, ratio, scale, radius, position - repetitions * period);
            kernel.start += repetitions * source_period;
            kernel
        })
        .collect()
}

fn kernel(source: usize, ratio: f64, scale: f64, radius: f64, position: usize) -> Kernel {
    let center = (position as f64 + 0.5) * ratio - 0.5;
    let start = ceil(center - radius).max(0.0) as usize;
    let end = (floor(center + radius) as usize).min(source - 1);
    let mut weights: Vec<f32> = (start..=end).map(|at| bicubic(((at as f64 - center) / scale) as f32)).collect();
    let sum: f32 = weights.iter().sum();
    if sum > 0.0 {
        weights.iter_mut().for_each(|weight| *weight /= sum);
    }
    Kernel { start, weights }
}

fn bicubic(distance: f32) -> f32 {
    let x = distance.abs();
    if x <= 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

fn is_zero(value: f64) -> bool {
    value.abs() < 1e-8
}

/// Rounds up, but takes a number that is nearly whole as whole.
fn ceil(value: f64) -> f64 {
    let whole = value.round_ties_even();
    if is_zero(value - whole) {
        whole
    } else {
        value.ceil()
    }
}

/// Rounds down, but takes a number that is nearly whole as whole.
fn floor(value: f64) -> f64 {
    let whole = value.round_ties_even();
    if is_zero(value - whole) {
        whole
    } else {
        value.floor()
    }
}

fn greatest_common_divisor(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        greatest_common_divisor(b, a % b)
    }
}
