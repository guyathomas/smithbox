//! The encoder of BC7. It fits lines to the pixels for the modes and shapes that look promising and keeps the best.

use super::{expand, mix, Parity, MODES};
use crate::block::bptc::{steps, BitWriter, Partition};
use crate::block::fit::{least_squares, nearest, principal_line, rank_shapes};
use crate::block::Block;

/// How often endpoints are improved for the indices found with them.
const REFINEMENTS: usize = 2;

/// How many of the ways to divide a block are tried in each mode.
const SHAPES_TRIED: usize = 4;

/// The squared error of a block that isn't worth improving, an eighth for each value.
const GOOD_ENOUGH: f32 = 8.0;

/// The squared error of an opaque block from which on three subsets are tried.
const HARD: f32 = 300.0;

/// How much more an error of alpha counts where alpha is 0 or 255. A background that isn't quite transparent is worse
/// than an edge that is a bit off.
const EXTREME_ALPHA_WEIGHT: f32 = 16.0;

/// The same in a block where alpha is 0 or 255 throughout. No gain in colour makes up for this.
const UNIFORM_ALPHA_WEIGHT: f32 = 1e9;

/// Encodes a block. One of a single colour stays exactly that. In a block that is opaque or fully transparent
/// throughout, alpha is exact.
pub(crate) fn encode(block: &Block<u8>) -> [u8; 16] {
    search(block).write()
}

fn search(block: &Block<u8>) -> Candidate {
    if block.iter().all(|pixel| *pixel == block[0]) {
        return single_color(block[0]);
    }

    let mut encoder = Encoder::new(block);
    encoder.try_shapes(6, &[(0.0, 0)]);
    if encoder.best.error <= GOOD_ENOUGH {
        return encoder.best;
    }

    if encoder.opaque {
        let colors = encoder.pixels.map(|[r, g, b, _]| [r, g, b]);
        let shapes = rank_shapes::<3, 64>(&colors, 2);
        encoder.try_shapes(1, &shapes);
        encoder.try_shapes(3, &shapes);
        encoder.try_separate_channel();
        if encoder.best.error > HARD {
            // Mode 0 has the first 16 shapes only
            encoder.try_shapes(0, &rank_shapes::<3, 16>(&colors, 3));
            encoder.try_shapes(2, &rank_shapes::<3, 64>(&colors, 3));
        }
    } else {
        encoder.try_shapes(7, &rank_shapes::<4, 64>(&encoder.pixels, 2));
        encoder.try_separate_channel();
    }
    encoder.best
}

/// Mode 5 has a pair of endpoints for every 8-bit value a third of the way between them, and alpha with 8 bits.
fn single_color(color: [u8; 4]) -> Candidate {
    let mut result = Candidate { error: 0.0, mode: 5, indices: [[1; 16], [0; 16]], ..Candidate::NONE };
    for channel in 0..3 {
        let value = u32::from(color[channel]);
        let near = value / 2;
        let pairs = (near.saturating_sub(1)..=near).flat_map(|a| (a..128.min(a + 4)).map(move |b| [a, b]));
        let error = |[a, b]: &[u32; 2]| mix(expand(*a, 7), expand(*b, 7), 21).abs_diff(value);
        if let Some([a, b]) = pairs.min_by_key(error) {
            result.ends[0][channel] = a;
            result.ends[1][channel] = b;
        }
    }
    result.ends[0][3] = color[3].into();
    result.ends[1][3] = color[3].into();
    result
}

/// An encoding of a block.
struct Candidate {
    error: f32,
    mode: usize,
    shape: usize,
    /// 0, or 1 more than the channel that has changed places with alpha.
    rotation: usize,
    /// Whether colour has the second set of indices and alpha the first.
    swap_indices: bool,
    /// As stored, two for each subset.
    ends: [[u32; 4]; 6],
    parity: [u32; 6],
    indices: [[u8; 16]; 2],
}

impl Candidate {
    const NONE: Self = Self {
        error: f32::INFINITY,
        mode: 6,
        shape: 0,
        rotation: 0,
        swap_indices: false,
        ends: [[0; 4]; 6],
        parity: [0; 6],
        indices: [[0; 16]; 2],
    };

    fn write(mut self) -> [u8; 16] {
        let mode = &MODES[self.mode];
        let partition = Partition::new(mode.subsets, self.shape);
        for subset in 0..mode.subsets {
            if mode.second_index_bits == 0 {
                self.order_ends(0, mode.index_bits, partition, subset, 0..4);
            } else {
                let (first, second) = if self.swap_indices { (3..4, 0..3) } else { (0..3, 3..4) };
                self.order_ends(0, mode.index_bits, partition, subset, first);
                self.order_ends(1, mode.second_index_bits, partition, subset, second);
            }
        }

        let ends = &self.ends[..2 * mode.subsets];
        let parity = &self.parity[..2 * mode.subsets];
        let mut bits = BitWriter::default();
        bits.put(1 << self.mode, self.mode as u32 + 1);
        bits.put(self.shape as u32, mode.partition_bits);
        bits.put(self.rotation as u32, mode.rotation_bits);
        bits.put(self.swap_indices.into(), mode.selector_bits);
        for channel in 0..4 {
            for end in ends {
                bits.put(end[channel], if channel == 3 { mode.alpha_bits } else { mode.color_bits });
            }
        }
        match mode.parity {
            Parity::None => {}
            Parity::PerEndpoint => parity.iter().for_each(|bit| bits.put(*bit, 1)),
            Parity::PerSubset => parity.iter().step_by(2).for_each(|bit| bits.put(*bit, 1)),
        }
        for (indices, index_bits) in self.indices.iter().zip([mode.index_bits, mode.second_index_bits]) {
            if index_bits > 0 {
                for (pixel, index) in indices.iter().enumerate() {
                    bits.put(u32::from(*index), index_bits - partition.is_anchor(pixel));
                }
            }
        }
        bits.finish()
    }

    /// Lets the two endpoints of a subset change places if the index of its anchor is in the upper half, because the
    /// highest bit of that isn't stored.
    fn order_ends(
        &mut self,
        set: usize,
        index_bits: u32,
        partition: Partition,
        subset: usize,
        channels: std::ops::Range<usize>,
    ) {
        let highest = (1u8 << index_bits) - 1;
        let indices = &mut self.indices[set];
        if indices[partition.anchor(subset)] <= highest / 2 {
            return;
        }
        for (pixel, index) in indices.iter_mut().enumerate() {
            if partition.subset(pixel) == subset {
                *index = highest - *index;
            }
        }
        let [a, b] = [2 * subset, 2 * subset + 1];
        for channel in channels {
            (self.ends[a][channel], self.ends[b][channel]) = (self.ends[b][channel], self.ends[a][channel]);
        }
        // All 0 in the modes where this is called twice
        self.parity.swap(a, b);
    }
}

struct Encoder {
    pixels: [[f32; 4]; 16],
    /// How much an error of each value counts.
    weights: [[f32; 4]; 16],
    opaque: bool,
    best: Candidate,
}

impl Encoder {
    fn new(block: &Block<u8>) -> Self {
        let uniform = block.iter().all(|pixel| pixel[3] == block[0][3]);
        let weight = |alpha: u8| match alpha {
            0 | 255 if uniform => UNIFORM_ALPHA_WEIGHT,
            0 | 255 => EXTREME_ALPHA_WEIGHT,
            _ => 1.0,
        };
        Self {
            pixels: block.map(|pixel| pixel.map(f32::from)),
            weights: block.map(|pixel| [1.0, 1.0, 1.0, weight(pixel[3])]),
            opaque: uniform && block[0][3] == 255,
            best: Candidate::NONE,
        }
    }

    /// Tries a mode that has a single index for each pixel, with the best shapes of `rank_shapes`.
    fn try_shapes(&mut self, mode: usize, shapes: &[(f32, usize)]) {
        for &(distance, shape) in shapes.iter().take(SHAPES_TRIED) {
            if distance >= self.best.error {
                break;
            }
            if MODES[mode].alpha_bits > 0 {
                self.try_shape::<4>(mode, shape);
            } else {
                self.try_shape::<3>(mode, shape);
            }
        }
    }

    fn try_shape<const N: usize>(&mut self, mode: usize, shape: usize) {
        let format = &MODES[mode];
        let partition = Partition::new(format.subsets, shape);
        let mut candidate = Candidate { error: 0.0, mode, shape, ..Candidate::NONE };

        for subset in 0..format.subsets {
            let (mut points, mut weights, mut pixels) = ([[0.0; N]; 16], [[0.0; N]; 16], [0; 16]);
            let mut count = 0;
            for pixel in (0..16).filter(|pixel| partition.subset(*pixel) == subset) {
                points[count] = std::array::from_fn(|c| self.pixels[pixel][c]);
                weights[count] = std::array::from_fn(|c| self.weights[pixel][c]);
                pixels[count] = pixel;
                count += 1;
            }

            let bits = [format.color_bits; N];
            let fit = fit_line(&points[..count], &weights[..count], bits, &format.parity, format.index_bits);
            candidate.error += fit.error;
            if candidate.error >= self.best.error {
                return;
            }
            for (i, end) in fit.ends.iter().enumerate() {
                candidate.ends[2 * subset + i][..N].copy_from_slice(end);
                candidate.parity[2 * subset + i] = fit.parity[i];
            }
            for (pixel, index) in pixels[..count].iter().zip(fit.indices) {
                candidate.indices[0][*pixel] = index;
            }
        }
        self.best = candidate;
    }

    /// Tries modes 4 and 5, in which alpha or a channel in its place has endpoints and indices of its own.
    fn try_separate_channel(&mut self) {
        // The alpha of an opaque block needs nothing of its own
        for rotation in usize::from(self.opaque)..4 {
            let rotate = |mut values: [f32; 4]| {
                if rotation > 0 {
                    values.swap(rotation - 1, 3);
                }
                values
            };
            let (pixels, weights) = (self.pixels.map(rotate), self.weights.map(rotate));
            let (colors, color_weights) = (pixels.map(|[r, g, b, _]| [r, g, b]), weights.map(|[r, g, b, _]| [r, g, b]));
            let (alphas, alpha_weights) = (pixels.map(|[.., a]| [a]), weights.map(|[.., a]| [a]));

            for (mode, swap_indices) in [(4, false), (4, true), (5, false)] {
                let format = &MODES[mode];
                let (color_index_bits, alpha_index_bits) = if swap_indices {
                    (format.second_index_bits, format.index_bits)
                } else {
                    (format.index_bits, format.second_index_bits)
                };
                let alpha = fit_line(&alphas, &alpha_weights, [format.alpha_bits], &Parity::None, alpha_index_bits);
                if alpha.error >= self.best.error {
                    continue;
                }
                let color = fit_line(&colors, &color_weights, [format.color_bits; 3], &Parity::None, color_index_bits);
                let error = alpha.error + color.error;
                if error >= self.best.error {
                    continue;
                }

                let mut ends = [[0; 4]; 6];
                for i in 0..2 {
                    ends[i][..3].copy_from_slice(&color.ends[i]);
                    ends[i][3] = alpha.ends[i][0];
                }
                let indices =
                    if swap_indices { [alpha.indices, color.indices] } else { [color.indices, alpha.indices] };
                self.best = Candidate { error, mode, rotation, swap_indices, ends, indices, ..Candidate::NONE };
            }
        }
    }
}

/// Endpoints for some pixels and some channels.
struct Fit<const N: usize> {
    error: f32,
    /// As stored.
    ends: [[u32; N]; 2],
    parity: [u32; 2],
    /// In the order of the points.
    indices: [u8; 16],
}

/// Finds endpoints with the given bits, and the index of each point between them.
fn fit_line<const N: usize>(
    points: &[[f32; N]],
    weights: &[[f32; N]],
    bits: [u32; N],
    parity: &Parity,
    index_bits: u32,
) -> Fit<N> {
    let parities: &[[Option<u32>; 2]] = match parity {
        Parity::None => &[[None, None]],
        Parity::PerSubset => &[[Some(0), Some(0)], [Some(1), Some(1)]],
        Parity::PerEndpoint => &[[Some(0), Some(0)], [Some(1), Some(1)], [Some(0), Some(1)], [Some(1), Some(0)]],
    };
    let mut line = principal_line(points);
    let mut best = Fit { error: f32::INFINITY, ends: [[0; N]; 2], parity: [0; 2], indices: [0; 16] };

    for _ in 0..=REFINEMENTS {
        let mut improved = false;
        for parity in parities {
            let (mut ends, mut values) = ([[0; N]; 2], [[0; N]; 2]);
            for i in 0..2 {
                for c in 0..N {
                    (ends[i][c], values[i][c]) = quantize(line[i][c], bits[c], parity[i]);
                }
            }
            let (error, indices) = match index_bits {
                2 => nearest_indices::<N, 4>(points, weights, &values),
                3 => nearest_indices::<N, 8>(points, weights, &values),
                _ => nearest_indices::<N, 16>(points, weights, &values),
            };
            if error < best.error {
                best = Fit { error, ends, parity: parity.map(Option::unwrap_or_default), indices };
                improved = true;
            }
        }
        if !improved || best.error == 0.0 {
            break;
        }

        let positions = best.indices.map(|index| steps(index_bits)[usize::from(index)]);
        let Some(fitted) = least_squares(points, &positions) else { break };
        line = fitted;
    }
    best
}

/// Rounds a value to what an endpoint can hold. Returns what is stored, without the parity bit, and what it stands for.
#[inline(always)]
fn quantize(value: f32, bits: u32, parity: Option<u32>) -> (u32, u32) {
    let highest = ((1 << bits) - 1) as f32;
    match parity {
        None => {
            let stored = (value / 255.0 * highest + 0.5).clamp(0.0, highest) as u32;
            (stored, expand(stored, bits))
        }
        Some(parity) => {
            let scaled = value / 255.0 * (2.0 * highest + 1.0);
            let stored = ((scaled - parity as f32) / 2.0 + 0.5).clamp(0.0, highest) as u32;
            (stored, expand(stored << 1 | parity, bits + 1))
        }
    }
}

/// The index of the nearest step between two endpoints for each point, and the sum of the squared distances.
#[inline(always)]
fn nearest_indices<const N: usize, const STEPS: usize>(
    points: &[[f32; N]],
    weights: &[[f32; N]],
    ends: &[[u32; N]; 2],
) -> (f32, [u8; 16]) {
    let steps = steps(STEPS.ilog2());
    let palette: [[f32; STEPS]; N] =
        std::array::from_fn(|c| std::array::from_fn(|i| mix(ends[0][c], ends[1][c], steps[i].into()) as f32));

    let mut error = 0.0;
    let mut indices = [0; 16];
    for ((point, weights), index) in points.iter().zip(weights).zip(&mut indices) {
        let (step, distance) = nearest(point, weights, &palette, STEPS);
        *index = step as u8;
        error += distance;
    }
    (error, indices)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::block::{bc7::decode, random_numbers};

    /// The decoder is checked against DirectXTex, so what it reads must be what the search meant to write.
    #[test]
    fn writes_what_it_found() {
        let mut random = random_numbers();
        let mut used = BTreeSet::new();
        for i in 0..1000 {
            // Up to three colours with some noise, opaque or not
            let colors: [[u32; 4]; 3] = std::array::from_fn(|_| std::array::from_fn(|_| random(256)));
            let (count, spread) = (random(3) + 1, 1 << random(8));
            let block: Block<u8> = std::array::from_fn(|_| {
                let color = colors[random(count) as usize];
                let mut pixel = color.map(|value| (value + random(spread)).min(255) as u8);
                if i % 2 == 0 {
                    pixel[3] = 255;
                }
                pixel
            });

            let candidate = search(&block);
            let (error, mode) = (candidate.error, candidate.mode);
            used.insert((mode, candidate.rotation, candidate.swap_indices));

            let decoded = decode(&candidate.write());
            let differences = block.as_flattened().iter().zip(decoded.as_flattened()).map(|(a, b)| a.abs_diff(*b));
            let weights = Encoder::new(&block).weights;
            let decoded_error: f32 =
                differences.zip(weights.as_flattened()).map(|(d, weight)| f32::from(d) * f32::from(d) * weight).sum();
            assert_eq!(decoded_error, error, "mode {mode}: {block:?}");
        }

        for mode in [0, 1, 2, 3, 6, 7] {
            assert!(used.contains(&(mode, 0, false)), "mode {mode} isn't used");
        }
        for rotation in 0..4 {
            for (mode, swap_indices) in [(4, false), (4, true), (5, false)] {
                assert!(used.contains(&(mode, rotation, swap_indices)), "mode {mode} {rotation} {swap_indices}");
            }
        }
    }
}
