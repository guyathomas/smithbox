//! BC6H: half floats without alpha.

mod encode;

use half::f16;
use rayon::prelude::*;

use super::bptc::{steps, BitReader, Partition};
use super::Block;

/// What a block of a mode holds.
struct Mode {
    /// The bits a block begins with: 2 if they are 00 or 01, otherwise 5.
    prefix: u32,
    subsets: usize,
    /// Whether the endpoints after the first are stored as their distance from it.
    relative: bool,
    /// The bits of the first endpoint's channels.
    bits: u32,
    /// The bits of the other endpoints' channels.
    other_bits: [u32; 3],
    /// Where the bits are, from the end of the prefix to the indices.
    layout: &'static [Run],
}

/// Bits that follow each other in a block: the number they belong to, the first and the last bit of it. They count
/// downwards if the first is above the last.
type Run = (usize, u32, u32);

// The numbers of a block, as the format's documentation calls them: red, green and blue of the four endpoints w to z
const RW: usize = 0;
const GW: usize = 1;
const BW: usize = 2;
const RX: usize = 3;
const GX: usize = 4;
const BX: usize = 5;
const RY: usize = 6;
const GY: usize = 7;
const BY: usize = 8;
const RZ: usize = 9;
const GZ: usize = 10;
const BZ: usize = 11;
/// The way the block is divided in two.
const SHAPE: usize = 12;

#[rustfmt::skip]
const MODES: [Mode; 14] = [
    Mode { prefix: 0x00, subsets: 2, relative: true, bits: 10, other_bits: [5, 5, 5], layout: &[
        (GY, 4, 4), (BY, 4, 4), (BZ, 4, 4), (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 4), (GZ, 4, 4), (GY, 0, 3),
        (GX, 0, 4), (BZ, 0, 0), (GZ, 0, 3), (BX, 0, 4), (BZ, 1, 1), (BY, 0, 3), (RY, 0, 4), (BZ, 2, 2), (RZ, 0, 4),
        (BZ, 3, 3), (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x01, subsets: 2, relative: true, bits: 7, other_bits: [6, 6, 6], layout: &[
        (GY, 5, 5), (GZ, 4, 5), (RW, 0, 6), (BZ, 0, 1), (BY, 4, 4), (GW, 0, 6), (BY, 5, 5), (BZ, 2, 2), (GY, 4, 4),
        (BW, 0, 6), (BZ, 3, 3), (BZ, 5, 4), (RX, 0, 5), (GY, 0, 3), (GX, 0, 5), (GZ, 0, 3), (BX, 0, 5), (BY, 0, 3),
        (RY, 0, 5), (RZ, 0, 5), (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x02, subsets: 2, relative: true, bits: 11, other_bits: [5, 4, 4], layout: &[
        (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 4), (RW, 10, 10), (GY, 0, 3), (GX, 0, 3), (GW, 10, 10), (BZ, 0, 0),
        (GZ, 0, 3), (BX, 0, 3), (BW, 10, 10), (BZ, 1, 1), (BY, 0, 3), (RY, 0, 4), (BZ, 2, 2), (RZ, 0, 4), (BZ, 3, 3),
        (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x06, subsets: 2, relative: true, bits: 11, other_bits: [4, 5, 4], layout: &[
        (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 3), (RW, 10, 10), (GZ, 4, 4), (GY, 0, 3), (GX, 0, 4), (GW, 10, 10),
        (GZ, 0, 3), (BX, 0, 3), (BW, 10, 10), (BZ, 1, 1), (BY, 0, 3), (RY, 0, 3), (BZ, 0, 0), (BZ, 2, 2), (RZ, 0, 3),
        (GY, 4, 4), (BZ, 3, 3), (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x0A, subsets: 2, relative: true, bits: 11, other_bits: [4, 4, 5], layout: &[
        (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 3), (RW, 10, 10), (BY, 4, 4), (GY, 0, 3), (GX, 0, 3), (GW, 10, 10),
        (BZ, 0, 0), (GZ, 0, 3), (BX, 0, 4), (BW, 10, 10), (BY, 0, 3), (RY, 0, 3), (BZ, 1, 2), (RZ, 0, 3), (BZ, 4, 3),
        (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x0E, subsets: 2, relative: true, bits: 9, other_bits: [5, 5, 5], layout: &[
        (RW, 0, 8), (BY, 4, 4), (GW, 0, 8), (GY, 4, 4), (BW, 0, 8), (BZ, 4, 4), (RX, 0, 4), (GZ, 4, 4), (GY, 0, 3),
        (GX, 0, 4), (BZ, 0, 0), (GZ, 0, 3), (BX, 0, 4), (BZ, 1, 1), (BY, 0, 3), (RY, 0, 4), (BZ, 2, 2), (RZ, 0, 4),
        (BZ, 3, 3), (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x12, subsets: 2, relative: true, bits: 8, other_bits: [6, 5, 5], layout: &[
        (RW, 0, 7), (GZ, 4, 4), (BY, 4, 4), (GW, 0, 7), (BZ, 2, 2), (GY, 4, 4), (BW, 0, 7), (BZ, 3, 4), (RX, 0, 5),
        (GY, 0, 3), (GX, 0, 4), (BZ, 0, 0), (GZ, 0, 3), (BX, 0, 4), (BZ, 1, 1), (BY, 0, 3), (RY, 0, 5), (RZ, 0, 5),
        (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x16, subsets: 2, relative: true, bits: 8, other_bits: [5, 6, 5], layout: &[
        (RW, 0, 7), (BZ, 0, 0), (BY, 4, 4), (GW, 0, 7), (GY, 5, 4), (BW, 0, 7), (GZ, 5, 5), (BZ, 4, 4), (RX, 0, 4),
        (GZ, 4, 4), (GY, 0, 3), (GX, 0, 5), (GZ, 0, 3), (BX, 0, 4), (BZ, 1, 1), (BY, 0, 3), (RY, 0, 4), (BZ, 2, 2),
        (RZ, 0, 4), (BZ, 3, 3), (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x1A, subsets: 2, relative: true, bits: 8, other_bits: [5, 5, 6], layout: &[
        (RW, 0, 7), (BZ, 1, 1), (BY, 4, 4), (GW, 0, 7), (BY, 5, 5), (GY, 4, 4), (BW, 0, 7), (BZ, 5, 4), (RX, 0, 4),
        (GZ, 4, 4), (GY, 0, 3), (GX, 0, 4), (BZ, 0, 0), (GZ, 0, 3), (BX, 0, 5), (BY, 0, 3), (RY, 0, 4), (BZ, 2, 2),
        (RZ, 0, 4), (BZ, 3, 3), (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x1E, subsets: 2, relative: false, bits: 6, other_bits: [6, 6, 6], layout: &[
        (RW, 0, 5), (GZ, 4, 4), (BZ, 0, 1), (BY, 4, 4), (GW, 0, 5), (GY, 5, 5), (BY, 5, 5), (BZ, 2, 2), (GY, 4, 4),
        (BW, 0, 5), (GZ, 5, 5), (BZ, 3, 3), (BZ, 5, 4), (RX, 0, 5), (GY, 0, 3), (GX, 0, 5), (GZ, 0, 3), (BX, 0, 5),
        (BY, 0, 3), (RY, 0, 5), (RZ, 0, 5), (SHAPE, 0, 4),
    ] },
    Mode { prefix: 0x03, subsets: 1, relative: false, bits: 10, other_bits: [10, 10, 10], layout: &[
        (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 9), (GX, 0, 9), (BX, 0, 9),
    ] },
    Mode { prefix: 0x07, subsets: 1, relative: true, bits: 11, other_bits: [9, 9, 9], layout: &[
        (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 8), (RW, 10, 10), (GX, 0, 8), (GW, 10, 10), (BX, 0, 8),
        (BW, 10, 10),
    ] },
    Mode { prefix: 0x0B, subsets: 1, relative: true, bits: 12, other_bits: [8, 8, 8], layout: &[
        (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 7), (RW, 11, 10), (GX, 0, 7), (GW, 11, 10), (BX, 0, 7),
        (BW, 11, 10),
    ] },
    Mode { prefix: 0x0F, subsets: 1, relative: true, bits: 16, other_bits: [4, 4, 4], layout: &[
        (RW, 0, 9), (GW, 0, 9), (BW, 0, 9), (RX, 0, 3), (RW, 15, 10), (GX, 0, 3), (GW, 15, 10), (BX, 0, 3),
        (BW, 15, 10),
    ] },
];

const NO_MODE: usize = MODES.len();

/// The place in the table for each value of the first 5 bits.
const MODE_BY_PREFIX: [usize; 32] = {
    let mut modes = [NO_MODE; 32];
    let mut bits = 0;
    while bits < 32 {
        let mut mode = 0;
        while mode < MODES.len() {
            if bits & ((1 << MODES[mode].prefix_bits()) - 1) == MODES[mode].prefix {
                modes[bits as usize] = mode;
            }
            mode += 1;
        }
        bits += 1;
    }
    modes
};

impl Mode {
    const fn prefix_bits(&self) -> u32 {
        if self.prefix < 2 {
            2
        } else {
            5
        }
    }

    const fn index_bits(&self) -> u32 {
        if self.subsets == 2 {
            3
        } else {
            4
        }
    }
}

/// Decodes a block as DirectXTex does. Alpha is 1.
pub fn decode(block: &[u8; 16], signed: bool) -> Block<f32> {
    let Some(mode) = MODES.get(MODE_BY_PREFIX[usize::from(block[0] & 31)]) else {
        // The reserved modes are opaque black
        return [[0.0, 0.0, 0.0, 1.0]; 16];
    };

    // Each mode fills the block exactly, so its data can't end early whatever the bits are
    let mut bits = BitReader::new(block);
    bits.take(mode.prefix_bits());
    let mut numbers = [0; 13];
    for &(number, first, last) in mode.layout {
        let count = first.abs_diff(last) + 1;
        let value = bits.take(count);
        numbers[number] |= if first > last { value.reverse_bits() >> (32 - count) << last } else { value << first };
    }

    let partition = Partition::new(mode.subsets, numbers[SHAPE] as usize);
    let endpoints = endpoints(mode, &numbers, signed);

    let index_bits = mode.index_bits();
    let steps = steps(index_bits);
    let mut pixels = [[1.0; 4]; 16];
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let weight = i32::from(steps[bits.take(index_bits - partition.is_anchor(i)) as usize]);
        let subset = partition.subset(i);
        let (a, b) = (endpoints[2 * subset], endpoints[2 * subset + 1]);
        for channel in 0..3 {
            let half = interpolate(a[channel], b[channel], weight, signed);
            pixel[channel] = to_half(half).to_f32_const();
        }
    }
    pixels
}

/// The endpoints of the subsets with 16 bits a channel, or 15 and a sign.
fn endpoints(mode: &Mode, numbers: &[u32; 13], signed: bool) -> [[i32; 3]; 4] {
    let mut endpoints = [[0; 3]; 4];
    for channel in 0..3 {
        let first = if signed { sign_extend(numbers[channel], mode.bits) } else { numbers[channel] as i32 };
        endpoints[0][channel] = unquantize(first, mode.bits, signed);
        for (i, endpoint) in endpoints.iter_mut().enumerate().skip(1) {
            let stored = numbers[3 * i + channel];
            let mut value = stored as i32;
            if signed || mode.relative {
                value = sign_extend(stored, mode.other_bits[channel]);
            }
            if mode.relative {
                // Wraps around within the bits of the first endpoint
                let sum = (first + value) as u32 & ((1 << mode.bits) - 1);
                value = if signed { sign_extend(sum, mode.bits) } else { sum as i32 };
            }
            endpoint[channel] = unquantize(value, mode.bits, signed);
        }
    }
    endpoints
}

fn sign_extend(value: u32, bits: u32) -> i32 {
    (value << (32 - bits)) as i32 >> (32 - bits)
}

/// Spreads a channel of an endpoint over 16 bits, or over 15 and a sign.
fn unquantize(value: i32, bits: u32, signed: bool) -> i32 {
    if signed {
        if bits >= 16 {
            return value;
        }
        let magnitude = value.abs();
        let magnitude = if magnitude == 0 {
            0
        } else if magnitude >= (1 << (bits - 1)) - 1 {
            0x7FFF
        } else {
            ((magnitude << 15) + 0x4000) >> (bits - 1)
        };
        if value < 0 {
            -magnitude
        } else {
            magnitude
        }
    } else if bits >= 15 || value == 0 {
        value
    } else if value == (1 << bits) - 1 {
        0xFFFF
    } else {
        ((value << 16) + 0x8000) >> bits
    }
}

/// A value between two endpoints: the bits of a half float, negative for a negative one. They are scaled so that the
/// highest endpoint gives the highest half.
#[inline(always)]
fn interpolate(a: i32, b: i32, weight: i32, signed: bool) -> i32 {
    let value = (a * (64 - weight) + b * weight + 32) >> 6;
    if !signed {
        (value * 31) >> 6
    } else if value < 0 {
        -((-value * 31) >> 5)
    } else {
        (value * 31) >> 5
    }
}

/// The lowest endpoint of a signed mode with 16 bits gives negative infinity.
fn to_half(value: i32) -> f16 {
    let sign = if value < 0 { 0x8000 } else { 0 };
    f16::from_bits(sign | value.unsigned_abs() as u16)
}

/// Encodes blocks, on all processor cores. The result doesn't depend on their number. Alpha is ignored.
///
/// Values that the format can't hold become the nearest it can, and what isn't a number becomes 0. A block of a single
/// colour stays exactly that, as half floats.
pub fn encode(blocks: &[Block<f32>], signed: bool) -> Vec<[u8; 16]> {
    blocks.par_iter().map(|block| encode::encode(block, signed)).collect()
}
