//! BC7: 8-bit RGBA.

mod encode;

use rayon::prelude::*;

use super::bptc::{steps, BitReader, Partition};
use super::Block;

/// What a block of a mode holds, in the order in which it is stored.
struct Mode {
    subsets: usize,
    partition_bits: u32,
    rotation_bits: u32,
    selector_bits: u32,
    color_bits: u32,
    /// 0 for a mode without alpha, which is opaque.
    alpha_bits: u32,
    parity: Parity,
    index_bits: u32,
    /// Of the second set of indices, for modes that have one for colour and one for alpha. Otherwise 0.
    second_index_bits: u32,
}

/// The bit that all channels of an endpoint share as their lowest.
#[derive(PartialEq)]
enum Parity {
    None,
    PerEndpoint,
    PerSubset,
}

#[rustfmt::skip]
const MODES: [Mode; 8] = [
    Mode { subsets: 3, partition_bits: 4, rotation_bits: 0, selector_bits: 0, color_bits: 4, alpha_bits: 0,
        parity: Parity::PerEndpoint, index_bits: 3, second_index_bits: 0 },
    Mode { subsets: 2, partition_bits: 6, rotation_bits: 0, selector_bits: 0, color_bits: 6, alpha_bits: 0,
        parity: Parity::PerSubset, index_bits: 3, second_index_bits: 0 },
    Mode { subsets: 3, partition_bits: 6, rotation_bits: 0, selector_bits: 0, color_bits: 5, alpha_bits: 0,
        parity: Parity::None, index_bits: 2, second_index_bits: 0 },
    Mode { subsets: 2, partition_bits: 6, rotation_bits: 0, selector_bits: 0, color_bits: 7, alpha_bits: 0,
        parity: Parity::PerEndpoint, index_bits: 2, second_index_bits: 0 },
    Mode { subsets: 1, partition_bits: 0, rotation_bits: 2, selector_bits: 1, color_bits: 5, alpha_bits: 6,
        parity: Parity::None, index_bits: 2, second_index_bits: 3 },
    Mode { subsets: 1, partition_bits: 0, rotation_bits: 2, selector_bits: 0, color_bits: 7, alpha_bits: 8,
        parity: Parity::None, index_bits: 2, second_index_bits: 2 },
    Mode { subsets: 1, partition_bits: 0, rotation_bits: 0, selector_bits: 0, color_bits: 7, alpha_bits: 7,
        parity: Parity::PerEndpoint, index_bits: 4, second_index_bits: 0 },
    Mode { subsets: 2, partition_bits: 6, rotation_bits: 0, selector_bits: 0, color_bits: 5, alpha_bits: 5,
        parity: Parity::PerEndpoint, index_bits: 2, second_index_bits: 0 },
];

/// Decodes a block as DirectXTex does.
pub fn decode(block: &[u8; 16]) -> Block<u8> {
    // Each mode fills the block exactly, so its data can't end early whatever the bits are
    match block[0].trailing_zeros() {
        0 => decode_mode(&MODES[0], 1, block),
        1 => decode_mode(&MODES[1], 2, block),
        2 => decode_mode(&MODES[2], 3, block),
        3 => decode_mode(&MODES[3], 4, block),
        4 => decode_mode(&MODES[4], 5, block),
        5 => decode_mode(&MODES[5], 6, block),
        6 => decode_mode(&MODES[6], 7, block),
        7 => decode_mode(&MODES[7], 8, block),
        // The reserved mode is transparent black
        _ => [[0; 4]; 16],
    }
}

/// Inlined for each mode, so that the compiler can unroll it.
#[inline(always)]
fn decode_mode(mode: &Mode, mode_bits: u32, block: &[u8; 16]) -> Block<u8> {
    let mut bits = BitReader::new(block);
    bits.take(mode_bits);
    let partition = Partition::new(mode.subsets, bits.take(mode.partition_bits) as usize);
    let rotation = bits.take(mode.rotation_bits) as usize;
    let swap_indices = bits.take(mode.selector_bits) == 1;

    let endpoint_count = 2 * mode.subsets;
    let mut endpoints = [[0; 4]; 6];
    for channel in 0..4 {
        for endpoint in &mut endpoints[..endpoint_count] {
            endpoint[channel] = bits.take(if channel == 3 { mode.alpha_bits } else { mode.color_bits });
        }
    }

    let mut parity = [0; 6];
    match mode.parity {
        Parity::None => {}
        Parity::PerEndpoint => parity[..endpoint_count].iter_mut().for_each(|bit| *bit = bits.take(1)),
        Parity::PerSubset => {
            parity.as_chunks_mut::<2>().0[..mode.subsets].iter_mut().for_each(|pair| pair.fill(bits.take(1)))
        }
    }

    for (endpoint, parity) in endpoints[..endpoint_count].iter_mut().zip(parity) {
        for (channel, value) in endpoint.iter_mut().enumerate() {
            let stored = if channel == 3 { mode.alpha_bits } else { mode.color_bits };
            *value = if stored == 0 {
                255
            } else if mode.parity == Parity::None {
                expand(*value, stored)
            } else {
                expand(*value << 1 | parity, stored + 1)
            };
        }
    }

    let mut indices = [[0; 16]; 2];
    for (pixel, index) in indices[0].iter_mut().enumerate() {
        *index = bits.take(mode.index_bits - partition.is_anchor(pixel)) as u8;
    }
    if mode.second_index_bits > 0 {
        for (pixel, index) in indices[1].iter_mut().enumerate() {
            *index = bits.take(mode.second_index_bits - partition.is_anchor(pixel)) as u8;
        }
    }

    let first = (&indices[0], steps(mode.index_bits));
    let second = (&indices[1], steps(mode.second_index_bits));
    let (color, alpha) = match (mode.second_index_bits > 0, swap_indices) {
        (false, _) => (first, first),
        (true, false) => (first, second),
        (true, true) => (second, first),
    };

    let mut pixels = [[0; 4]; 16];
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let subset = partition.subset(i);
        let (a, b) = (endpoints[2 * subset], endpoints[2 * subset + 1]);
        let color_weight = u32::from(color.1[color.0[i] as usize]);
        let alpha_weight = u32::from(alpha.1[alpha.0[i] as usize]);
        for channel in 0..4 {
            let weight = if channel == 3 { alpha_weight } else { color_weight };
            pixel[channel] = mix(a[channel], b[channel], weight) as u8;
        }
        if rotation > 0 {
            pixel.swap(rotation - 1, 3);
        }
    }
    pixels
}

/// A value between two, for the weight of the second one of 64.
#[inline(always)]
fn mix(a: u32, b: u32, weight: u32) -> u32 {
    (a * (64 - weight) + b * weight + 32) >> 6
}

/// Repeats the highest bits of a value below its lowest, to get 8.
#[inline(always)]
fn expand(value: u32, bits: u32) -> u32 {
    let value = value << (8 - bits);
    value | value >> bits
}

/// Encodes blocks, on all processor cores. The result doesn't depend on their number.
///
/// A block of a single colour stays exactly that. In a block that is opaque or fully transparent throughout, alpha is
/// exact.
pub fn encode(blocks: &[Block<u8>]) -> Vec<[u8; 16]> {
    blocks.par_iter().map(encode::encode).collect()
}
