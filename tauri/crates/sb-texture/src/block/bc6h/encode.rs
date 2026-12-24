//! The encoder of BC6H. It fits lines to the pixels in every mode, for the shapes that look promising, and keeps the
//! best.

use super::{endpoints, interpolate, Mode, MODES, SHAPE};
use crate::block::bptc::{steps, BitWriter, Partition};
use crate::block::fit::{least_squares, nearest, principal_line, rank_shapes};
use crate::block::Block;
use crate::convert::pixel::float_to_half;

/// How often endpoints are improved for the indices found with them.
const REFINEMENTS: usize = 2;

/// How many of the 32 ways to divide a block in two are tried.
const SHAPES_TRIED: usize = 4;

/// Encodes a block. Alpha is ignored.
///
/// Values that the format can't hold become the nearest it can, and what isn't a number becomes 0. A block of a single
/// colour stays exactly that, as half floats.
pub(crate) fn encode(block: &Block<f32>, signed: bool) -> [u8; 16] {
    search(block, signed).write()
}

fn search(block: &Block<f32>, signed: bool) -> Candidate {
    let mut encoder = Encoder::new(block, signed);
    encoder.try_shape::<16>(1, 0);
    if encoder.best.error > 0.0 {
        let halves = encoder.halves.map(|pixel| pixel.map(|half| half as f32));
        for &(distance, shape) in &rank_shapes::<3, 32>(&halves, 2)[..SHAPES_TRIED] {
            if distance >= encoder.best.error {
                break;
            }
            encoder.try_shape::<8>(2, shape);
        }
    }
    encoder.best
}

/// An encoding of a block.
struct Candidate {
    error: f32,
    mode: &'static Mode,
    shape: usize,
    /// The endpoints as the mode stores them.
    stored: [[i32; 3]; 4],
    indices: [u8; 16],
}

impl Candidate {
    fn write(&self) -> [u8; 16] {
        let mode = self.mode;
        let numbers = numbers(mode, &self.stored, self.shape);
        let mut bits = BitWriter::default();
        bits.put(mode.prefix, mode.prefix_bits());
        for &(number, first, last) in mode.layout {
            let count = first.abs_diff(last) + 1;
            let value = numbers[number] >> first.min(last);
            bits.put(if first > last { value.reverse_bits() >> (32 - count) } else { value }, count);
        }

        let partition = Partition::new(mode.subsets, self.shape);
        for (pixel, index) in self.indices.iter().enumerate() {
            bits.put(u32::from(*index), mode.index_bits() - partition.is_anchor(pixel));
        }
        bits.finish()
    }
}

/// Cuts the numbers of an encoding to their size, in the order that a mode's layout refers to.
fn numbers(mode: &Mode, stored: &[[i32; 3]; 4], shape: usize) -> [u32; 13] {
    let mut numbers = [0; 13];
    for (i, (number, value)) in numbers.iter_mut().zip(stored.as_flattened()).enumerate() {
        let bits = if i < 3 { mode.bits } else { mode.other_bits[i % 3] };
        *number = *value as u32 & ((1 << bits) - 1);
    }
    numbers[SHAPE] = shape as u32;
    numbers
}

struct Encoder {
    signed: bool,
    /// The bits of the half floats, negative for a negative one, as `interpolate` gives them. Errors are measured in
    /// these.
    halves: [[i32; 3]; 16],
    best: Candidate,
}

/// The pixels of a subset.
struct Subset {
    count: usize,
    pixels: [usize; 16],
    /// The endpoint that would give each of the pixels.
    points: [[f32; 3]; 16],
}

impl Encoder {
    fn new(block: &Block<f32>, signed: bool) -> Self {
        let half = |value: f32| {
            // Infinity is one step above the highest number. What isn't a number fails both comparisons
            let magnitude = float_to_half(value.abs());
            if value > 0.0 {
                i32::from(magnitude)
            } else if value < 0.0 && signed {
                -i32::from(magnitude)
            } else {
                0
            }
        };
        let halves = block.map(|[r, g, b, _]| [half(r), half(g), half(b)]);
        let best = Candidate { error: f32::INFINITY, mode: &MODES[0], shape: 0, stored: [[0; 3]; 4], indices: [0; 16] };
        Self { signed, halves, best }
    }

    fn subset(&self, partition: Partition, subset: usize) -> Subset {
        let mut result = Subset { count: 0, pixels: [0; 16], points: [[0.0; 3]; 16] };
        for pixel in (0..16).filter(|pixel| partition.subset(*pixel) == subset) {
            result.pixels[result.count] = pixel;
            result.points[result.count] = self.point(pixel);
            result.count += 1;
        }
        result
    }

    /// The endpoint in the middle of those that give a pixel, the opposite of the scaling in `interpolate`.
    fn point(&self, pixel: usize) -> [f32; 3] {
        self.halves[pixel].map(|half| {
            let scaled = if self.signed { half * 32 + 16 * half.signum() } else { half * 64 + 32 };
            scaled as f32 / 31.0
        })
    }

    /// Tries all modes with a number of subsets. `STEPS` is that of their indices.
    fn try_shape<const STEPS: usize>(&mut self, subsets: usize, shape: usize) {
        let partition = Partition::new(subsets, shape);
        let parts: [Subset; 2] = std::array::from_fn(|subset| self.subset(partition, subset));
        let parts = &parts[..subsets];

        let mut first_lines = [[[0.0; 3]; 2]; 2];
        for (subset, part) in parts.iter().enumerate() {
            let [a, b] = principal_line(&part.points[..part.count]);
            // The index of the anchor must be in the lower half
            let anchor = self.point(partition.anchor(subset));
            let distance = |end: &[f32; 3]| (0..3).map(|c| (anchor[c] - end[c]) * (anchor[c] - end[c])).sum::<f32>();
            first_lines[subset] = if distance(&a) <= distance(&b) { [a, b] } else { [b, a] };
        }

        for mode in MODES.iter().filter(|mode| mode.subsets == subsets) {
            let step = (1 << (16 - mode.bits)) as f32;
            let mut lines = first_lines;
            let mut best_of_mode = f32::INFINITY;
            for _ in 0..=REFINEMENTS {
                // Endpoints that lie close together can round to the same number, with nothing left between them.
                // Rounding them away from each other helps then. With two subsets it isn't worth the time.
                let [a, b] = &lines[0];
                let close = subsets == 1 && (0..3).all(|c| (a[c] - b[c]).abs() < 16.0 * step);
                let roundings: &[f32] = if close { &[0.0, 0.5 * step] } else { &[0.0] };
                let rounded = roundings.iter().filter_map(|apart| self.round::<STEPS>(mode, shape, &lines, *apart));
                let Some(candidate) = rounded.min_by(|a, b| a.error.total_cmp(&b.error)) else { break };
                let (error, indices) = (candidate.error, candidate.indices);
                if error < self.best.error {
                    self.best = candidate;
                }
                if error >= best_of_mode || error == 0.0 {
                    break;
                }
                best_of_mode = error;

                for (line, part) in lines.iter_mut().zip(parts) {
                    let steps = steps(mode.index_bits());
                    let positions = part.pixels.map(|pixel| steps[usize::from(indices[pixel])]);
                    if let Some(fitted) = least_squares(&part.points[..part.count], &positions) {
                        *line = fitted;
                    }
                }
            }
        }
    }

    /// Rounds endpoints to what a mode can store and finds the best index of each pixel. None if they are too far apart
    /// for the mode. The two of a subset are first moved away from each other by `apart` each.
    fn round<const STEPS: usize>(
        &self,
        mode: &'static Mode,
        shape: usize,
        lines: &[[[f32; 3]; 2]; 2],
        apart: f32,
    ) -> Option<Candidate> {
        let partition = Partition::new(mode.subsets, shape);
        let mut stored = [[0; 3]; 4];
        let points = lines.as_flattened();
        for (i, point) in points[..2 * mode.subsets].iter().enumerate() {
            let other = points[i ^ 1];
            for c in 0..3 {
                let away = if point[c] > other[c] {
                    apart
                } else if point[c] < other[c] {
                    -apart
                } else {
                    0.0
                };
                stored[i][c] = quantize(point[c] + away, mode.bits, self.signed);
                if mode.relative && i > 0 {
                    stored[i][c] -= stored[0][c];
                    let limit = 1 << (mode.other_bits[c] - 1);
                    if !(-limit..limit).contains(&stored[i][c]) {
                        return None;
                    }
                }
            }
        }

        let ends = endpoints(mode, &numbers(mode, &stored, shape), self.signed);
        let steps = steps(mode.index_bits());
        let palettes: [[[f32; STEPS]; 3]; 2] = std::array::from_fn(|subset| {
            let [a, b] = [ends[2 * subset], ends[2 * subset + 1]];
            std::array::from_fn(|c| {
                std::array::from_fn(|i| interpolate(a[c], b[c], i32::from(steps[i]), self.signed) as f32)
            })
        });

        let mut error = 0.0;
        let mut indices = [0; 16];
        for (pixel, index) in indices.iter_mut().enumerate() {
            let half = self.halves[pixel].map(|half| half as f32);
            // The highest bit of an anchor's index isn't stored, so it must be 0
            let choices = STEPS >> partition.is_anchor(pixel);
            let (step, distance) = nearest(&half, &[1.0; 3], &palettes[partition.subset(pixel)], choices);
            *index = step as u8;
            error += distance;
        }
        Some(Candidate { error, mode, shape, stored, indices })
    }
}

/// Rounds an endpoint to the bits of a mode, so that `unquantize` gives the nearest.
fn quantize(value: f32, bits: u32, signed: bool) -> i32 {
    // The other modes stand for the middle of a step, so for them the fraction is cut off
    let value = if bits == 16 { value.round_ties_even() } else { value / (1 << (16 - bits)) as f32 };
    let highest = if signed { (1 << (bits - 1)) - 1 } else { (1 << bits) - 1 };
    (value as i32).clamp(if signed { -highest } else { 0 }, highest)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::block::{bc6h::decode, random_numbers};
    use crate::convert::pixel::half_to_float;

    /// The decoder is checked against DirectXTex, so what it reads must be what the search meant to write.
    #[test]
    fn writes_what_it_found() {
        let mut random = random_numbers();
        for signed in [false, true] {
            let mut used = BTreeSet::new();
            for _ in 0..1000 {
                // One or two colours with some noise, from which each channel has its share
                let colors: [[u32; 3]; 2] = std::array::from_fn(|_| std::array::from_fn(|_| random(0x7000)));
                let near = random(2) == 0;
                let spreads: [u32; 3] = std::array::from_fn(|_| 1 << random(12));
                let block: Block<f32> = std::array::from_fn(|_| {
                    let second = random(2) as usize;
                    let mut half = |c: usize| {
                        let base = if near { colors[0][c] + second as u32 * spreads[c] * 2 } else { colors[second][c] };
                        let sign = if signed && c == 1 { 0x8000 } else { 0 };
                        half_to_float((sign | (base + random(spreads[c])).min(0x7BFF)) as u16)
                    };
                    [half(0), half(1), half(2), 1.0]
                });

                let candidate = search(&block, signed);
                let (error, prefix) = (candidate.error, candidate.mode.prefix);
                used.insert(prefix);

                let (halves, decoded) = (
                    Encoder::new(&block, signed).halves,
                    Encoder::new(&decode(&candidate.write(), signed), signed).halves,
                );
                let differences = halves.as_flattened().iter().zip(decoded.as_flattened()).map(|(a, b)| (a - b) as f32);
                let decoded_error: f32 = differences.map(|difference| difference * difference).sum();
                assert!(
                    (decoded_error - error).abs() <= error * 1e-4,
                    "mode {prefix:#x} {decoded_error} {error}: {block:?}"
                );
            }
            assert_eq!(used, MODES.iter().map(|mode| mode.prefix).collect(), "signed {signed}");
        }
    }
}
