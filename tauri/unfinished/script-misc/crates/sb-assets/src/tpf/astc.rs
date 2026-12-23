//! Decodes ASTC blocks to R8G8B8A8, for Switch 2 textures: desktop graphics cards mostly can't. Only 2D blocks without
//! HDR; HDR endpoints, reserved modes and malformed blocks become magenta, as the ASTC specification has it.

use super::DxgiFormat;
use rayon::prelude::*;
use sb_io::{Error, Result};

const BLOCK_BYTES: usize = 16;
const ERROR_COLOR: [u8; 4] = [0xFF, 0, 0xFF, 0xFF];

/// The numbers of texels in a block, in the order of the DXGI formats.
const BLOCK_SIZES: [(usize, usize); 14] = [
    (4, 4),
    (5, 4),
    (5, 5),
    (6, 5),
    (6, 6),
    (8, 5),
    (8, 6),
    (8, 8),
    (10, 5),
    (10, 6),
    (10, 8),
    (10, 10),
    (12, 10),
    (12, 12),
];

/// What a DXGI format number says about ASTC data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct AstcFormat {
    pub block_width: usize,
    pub block_height: usize,
    pub is_srgb: bool,
}

impl AstcFormat {
    /// None if the format isn't an ASTC one (133 to 187).
    pub fn of(format: DxgiFormat) -> Option<Self> {
        // For each size: typeless, unorm, srgb and an unused number
        let index = format.0.checked_sub(133)? as usize;
        let &(block_width, block_height) = BLOCK_SIZES.get(index / 4)?;
        (index % 4 != 3).then_some(Self { block_width, block_height, is_srgb: index % 4 == 2 })
    }
}

/// Decodes the blocks of an image, row after row, to R8G8B8A8. Texels of blocks that are missing stay 0.
pub fn decode(data: &[u8], width: usize, height: usize, format: AstcFormat) -> Result<Vec<u8>> {
    let length = width.checked_mul(height).and_then(|texels| texels.checked_mul(4));
    let length = length
        .filter(|&length| length <= i32::MAX as usize)
        .ok_or_else(|| Error::invalid_data(format!("A texture is too large: {width} x {height}")))?;
    let mut image = vec![0; length];
    let blocks_per_row = width.div_ceil(format.block_width);
    let row_length = blocks_per_row * BLOCK_BYTES;
    if image.is_empty() {
        return Ok(image);
    }

    let decode_row = |(blocks, texels): (&[u8], &mut [u8])| decode_block_row(blocks, texels, width, format);
    let texel_rows_length = width * 4 * format.block_height;
    if data.len() / BLOCK_BYTES >= 4096 {
        data.par_chunks(row_length).zip(image.par_chunks_mut(texel_rows_length)).for_each(decode_row);
    } else {
        data.chunks(row_length).zip(image.chunks_mut(texel_rows_length)).for_each(decode_row);
    }
    Ok(image)
}

fn decode_block_row(blocks: &[u8], image: &mut [u8], width: usize, format: AstcFormat) {
    let mut texels = [[0; 4]; 12 * 12];
    for (i, block) in blocks.as_chunks().0.iter().enumerate() {
        decode_block(u128::from_le_bytes(*block), format, &mut texels);
        let left = i * format.block_width;
        let columns = format.block_width.min(width - left);
        for (row, texels) in image.chunks_exact_mut(width * 4).zip(texels.chunks_exact(format.block_width)) {
            row[left * 4..(left + columns) * 4].copy_from_slice(texels[..columns].as_flattened());
        }
    }
}

/// Bits of a block from the given one on; those past the end are 0.
fn bits(block: u128, start: i32, count: i32) -> i32 {
    if start >= 128 {
        return 0;
    }
    ((block >> start) & ((1 << count) - 1)) as i32
}

fn bit(value: i32, index: i32) -> i32 {
    (value >> index) & 1
}

// ----------------------------------------------------------------------------------------- Integer sequence encoding

/// How a range of numbers is stored: some bits each, and for ranges that aren't a power of two also a trit (0 to 2) or
/// a quint (0 to 4), of which several are packed together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Bits(i32),
    Trits(i32),
    Quints(i32),
}

use Encoding::{Bits, Quints, Trits};

impl Encoding {
    /// The length of a sequence in bits.
    fn length(self, count: i32) -> i32 {
        match self {
            Bits(bits) => count * bits,
            Trits(bits) => count * bits + (count * 8 + 4) / 5,
            Quints(bits) => count * bits + (count * 7 + 2) / 3,
        }
    }
}

/// A number of a sequence.
#[derive(Debug, Clone, Copy, Default)]
struct Number {
    /// The trit or quint, or 0.
    high: i32,
    low: i32,
}

/// Reads a sequence. Bits past its length are 0.
fn read_sequence(block: u128, start: i32, length: i32, encoding: Encoding, numbers: &mut [Number]) {
    let end = start + length;
    let mut position = start;
    let mut read = |count: i32| {
        let available = count.min(end - position).max(0);
        let value = bits(block, position, available);
        position += count;
        value
    };
    match encoding {
        Bits(bits) => numbers.iter_mut().for_each(|number| *number = Number { high: 0, low: read(bits) }),
        Trits(bits) => {
            for group in numbers.chunks_mut(5) {
                let mut packed = 0;
                let low = [(2, 0), (2, 2), (1, 4), (2, 5), (1, 7)].map(|(count, shift)| {
                    let low = read(bits);
                    packed |= read(count) << shift;
                    low
                });
                let trits = unpack_trits(packed);
                group.iter_mut().zip(trits.into_iter().zip(low)).for_each(|(n, (high, low))| *n = Number { high, low });
            }
        }
        Quints(bits) => {
            for group in numbers.chunks_mut(3) {
                let mut packed = 0;
                let low = [(3, 0), (2, 3), (2, 5)].map(|(count, shift)| {
                    let low = read(bits);
                    packed |= read(count) << shift;
                    low
                });
                let quints = unpack_quints(packed);
                group
                    .iter_mut()
                    .zip(quints.into_iter().zip(low))
                    .for_each(|(n, (high, low))| *n = Number { high, low });
            }
        }
    }
}

fn unpack_trits(t: i32) -> [i32; 5] {
    let (c, t3, t4);
    if (t >> 2) & 7 == 7 {
        c = ((t >> 5) & 7) << 2 | (t & 3);
        (t3, t4) = (2, 2);
    } else {
        c = t & 0x1F;
        (t3, t4) = if (t >> 5) & 3 == 3 { (bit(t, 7), 2) } else { ((t >> 5) & 3, bit(t, 7)) };
    }
    let (t0, t1, t2) = if c & 3 == 3 {
        (bit(c, 3) << 1 | (bit(c, 2) & !bit(c, 3)), bit(c, 4), 2)
    } else if (c >> 2) & 3 == 3 {
        (c & 3, 2, 2)
    } else {
        (bit(c, 1) << 1 | (bit(c, 0) & !bit(c, 1)), (c >> 2) & 3, bit(c, 4))
    };
    [t0, t1, t2, t3, t4]
}

fn unpack_quints(q: i32) -> [i32; 3] {
    let is_large = (q >> 1) & 3 == 3;
    if is_large && (q >> 5) & 3 == 0 {
        let q0 = bit(q, 0);
        return [4, 4, q0 << 2 | (bit(q, 4) & !q0) << 1 | (bit(q, 3) & !q0)];
    }
    let (c, q2) =
        if is_large { (((q >> 3) & 3) << 3 | (!(q >> 5) & 3) << 1 | (q & 1), 4) } else { (q & 0x1F, (q >> 5) & 3) };
    if c & 7 == 5 {
        [(c >> 3) & 3, 4, q2]
    } else {
        [c & 7, (c >> 3) & 3, q2]
    }
}

// ----------------------------------------------------------------------------------------------------- Unquantization

/// Scales a color value to 0 to 255.
fn unquantize_color(number: Number, encoding: Encoding) -> i32 {
    let Number { high, low } = number;
    // The bits above the lowest
    let x = low >> 1;
    let (b, c) = match encoding {
        Bits(bits) => {
            let value = low << (8 - bits);
            let repeated = (1..8).map(|i| i * bits).take_while(|&shift| shift < 8);
            return repeated.fold(value, |result, shift| result | value >> shift);
        }
        Trits(1) => (0, 204),
        Trits(2) => (x << 8 | x << 4 | x << 2 | x << 1, 93),
        Trits(3) => (x << 7 | x << 2 | x, 44),
        Trits(4) => (x << 6 | x, 22),
        Trits(5) => (x << 5 | x >> 2, 11),
        Trits(_) => (x << 4 | x >> 4, 5),
        Quints(1) => (0, 113),
        Quints(2) => (x << 8 | x << 3 | x << 2, 54),
        Quints(3) => (x << 7 | x << 1 | x >> 1, 26),
        Quints(4) => (x << 6 | x >> 1, 13),
        Quints(_) => (x << 5 | x >> 3, 6),
    };
    let a = if low & 1 != 0 { 0x1FF } else { 0 };
    let t = (high * c + b) ^ a;
    (a & 0x80) | t >> 2
}

/// Scales a weight to 0 to 64.
fn unquantize_weight(number: Number, encoding: Encoding) -> i32 {
    let Number { high, low } = number;
    let x = low >> 1;
    let scaled = |b: i32, c: i32| {
        let a = if low & 1 != 0 { 0x7F } else { 0 };
        let t = (high * c + b) ^ a;
        (a & 0x20) | t >> 2
    };
    let result = match encoding {
        Bits(1) => low * 63,
        Bits(2) => low << 4 | low << 2 | low,
        Bits(3) => low << 3 | low,
        Bits(4) => low << 2 | low >> 2,
        Bits(_) => low << 1 | low >> 4,
        Trits(0) => [0, 32, 63][high as usize],
        Quints(0) => [0, 16, 32, 47, 63][high as usize],
        Trits(1) => scaled(0, 50),
        Trits(2) => scaled(x << 6 | x << 2 | x, 23),
        Trits(_) => scaled(x << 5 | x, 11),
        Quints(1) => scaled(0, 28),
        Quints(_) => scaled(x << 6 | x << 1, 13),
    };
    result + i32::from(result > 32)
}

// ------------------------------------------------------------------------------------------------------------- Blocks

/// The encodings of color values, from the largest range (0 to 255) to the smallest (0 to 5).
const COLOR_ENCODINGS: [Encoding; 17] = [
    Bits(8),
    Trits(6),
    Quints(5),
    Bits(7),
    Trits(5),
    Quints(4),
    Bits(6),
    Trits(4),
    Quints(3),
    Bits(5),
    Trits(3),
    Quints(2),
    Bits(4),
    Trits(2),
    Quints(1),
    Bits(3),
    Trits(1),
];

type Color = [i32; 4];

fn decode_block(block: u128, format: AstcFormat, texels: &mut [[u8; 4]]) {
    if bits(block, 0, 9) == 0x1FC {
        texels.fill(decode_constant(block));
    } else if decode_weighted(block, format, texels).is_none() {
        texels.fill(ERROR_COLOR);
    }
}

/// A block of a single color ("void extent").
fn decode_constant(block: u128) -> [u8; 4] {
    let is_hdr = bits(block, 9, 1) != 0;
    [0, 1, 2, 3].map(|i| {
        let value = (block >> (64 + i * 16)) as u16;
        if is_hdr {
            half_to_unorm8(value)
        } else {
            (value >> 8) as u8
        }
    })
}

fn half_to_unorm8(half: u16) -> u8 {
    let exponent = i32::from(half >> 10) & 0x1F;
    let mantissa = f32::from(half & 0x3FF);
    let is_nan = exponent == 0x1F && mantissa != 0.0;
    if half & 0x8000 != 0 || is_nan {
        0
    } else if exponent >= 15 {
        255
    } else {
        let value = match exponent {
            0 => mantissa * 2f32.powi(-24),
            _ => (mantissa + 1024.0) * 2f32.powi(exponent - 25),
        };
        (value * 255.0 + 0.5) as u8
    }
}

struct BlockMode {
    /// The size of the grid of weights, which are spread over the texels.
    width: i32,
    height: i32,
    encoding: Encoding,
    /// Whether one of the channels has its own weights.
    is_dual_plane: bool,
}

impl BlockMode {
    /// None for reserved modes.
    fn read(block: u128) -> Option<Self> {
        let a = bits(block, 5, 2);
        let b = bits(block, 7, 2);
        let mut is_high_precision = bits(block, 9, 1) != 0;
        let mut is_dual_plane = bits(block, 10, 1) != 0;
        let (width, height, range);
        if bits(block, 0, 2) != 0 {
            range = bits(block, 0, 2) << 1 | bits(block, 4, 1);
            (width, height) = match bits(block, 2, 2) {
                0 => (b + 4, a + 2),
                1 => (b + 8, a + 2),
                2 => (a + 2, b + 8),
                _ if b < 2 => (a + 2, b + 6),
                _ => (b, a + 2),
            };
        } else {
            range = bits(block, 2, 2) << 1 | bits(block, 4, 1);
            (width, height) = match (b, a) {
                (0, _) => (12, a + 2),
                (1, _) => (a + 2, 12),
                (3, 0) => (6, 10),
                (3, 1) => (10, 6),
                (3, _) => return None,
                _ => {
                    (is_high_precision, is_dual_plane) = (false, false);
                    (a + 6, bits(block, 9, 2) + 6)
                }
            };
        }
        let encoding = match (range, is_high_precision) {
            (2, false) => Bits(1),
            (3, false) => Trits(0),
            (4, false) => Bits(2),
            (5, false) => Quints(0),
            (6, false) => Trits(1),
            (7, false) => Bits(3),
            (2, true) => Quints(1),
            (3, true) => Trits(2),
            (4, true) => Bits(4),
            (5, true) => Quints(2),
            (6, true) => Trits(3),
            (7, true) => Bits(5),
            _ => return None,
        };
        Some(Self { width, height, encoding, is_dual_plane })
    }
}

/// None for blocks that aren't valid.
fn decode_weighted(block: u128, format: AstcFormat, texels: &mut [[u8; 4]]) -> Option<()> {
    let mode = BlockMode::read(block)?;
    let (block_width, block_height) = (format.block_width as i32, format.block_height as i32);
    let planes = if mode.is_dual_plane { 2 } else { 1 };
    let weight_count = mode.width * mode.height * planes;
    let weight_length = mode.encoding.length(weight_count);
    let partitions = bits(block, 11, 2) + 1;
    if weight_count > 64
        || !(24..=96).contains(&weight_length)
        || mode.width > block_width
        || mode.height > block_height
        || mode.is_dual_plane && partitions == 4
    {
        return None;
    }

    // How each partition's endpoints are stored
    let mut endpoint_modes = [0; 4];
    let mut color_start = 17;
    let mut extra_mode_length = 0;
    if partitions == 1 {
        endpoint_modes[0] = bits(block, 13, 4);
    } else {
        color_start = 29;
        let modes = bits(block, 23, 6);
        if modes & 3 == 0 {
            endpoint_modes = [modes >> 2; 4];
        } else {
            // The rest is below the weights
            extra_mode_length = 3 * partitions - 4;
            let modes = modes | bits(block, 128 - weight_length - extra_mode_length, extra_mode_length) << 6;
            let base_class = (modes & 3) - 1;
            for (p, mode) in (0..partitions).zip(&mut endpoint_modes) {
                let class = base_class + bit(modes, 2 + p);
                *mode = class << 2 | (modes >> (2 + partitions + p * 2)) & 3;
            }
        }
    }
    let endpoint_modes = &endpoint_modes[..partitions as usize];

    let color_end = 128 - weight_length - extra_mode_length - if mode.is_dual_plane { 2 } else { 0 };
    let second_plane_channel = if mode.is_dual_plane { bits(block, color_end, 2) } else { -1 };

    // Colors are stored as exactly as there is room for
    let color_count: i32 = endpoint_modes.iter().map(|&mode| endpoint_value_count(mode)).sum();
    let color_length = color_end - color_start;
    if color_count > 18 || color_length <= 0 {
        return None;
    }
    let color_encoding = COLOR_ENCODINGS.into_iter().find(|encoding| encoding.length(color_count) <= color_length)?;
    let mut colors = [Number::default(); 18];
    let colors = &mut colors[..color_count as usize];
    read_sequence(block, color_start, color_length, color_encoding, colors);
    let mut color_values = [0; 18];
    for (value, &mut number) in color_values.iter_mut().zip(colors) {
        *value = unquantize_color(number, color_encoding);
    }
    let mut endpoints = [[[0; 4]; 2]; 4];
    let mut color_values = &color_values[..];
    for (&mode, endpoints) in endpoint_modes.iter().zip(&mut endpoints) {
        let values = color_values.split_off(..endpoint_value_count(mode) as usize)?;
        *endpoints = decode_endpoints(mode, values)?;
    }

    // Weights are stored from the other end, in reverse
    let mut weights = [Number::default(); 64];
    let weights = &mut weights[..weight_count as usize];
    read_sequence(block.reverse_bits(), 0, weight_length, mode.encoding, weights);
    let mut grid = [0; 64];
    for (value, &mut number) in grid.iter_mut().zip(weights) {
        *value = unquantize_weight(number, mode.encoding);
    }
    let grid_weight = |index: i32, plane: i32| grid.get((index * planes + plane) as usize).copied().unwrap_or(0);

    let partition_seed = bits(block, 13, 10);
    let is_small = block_width * block_height < 31;
    let x_scale = (1024 + block_width / 2) / (block_width - 1);
    let y_scale = (1024 + block_height / 2) / (block_height - 1);
    for (i, texel) in (0..block_width * block_height).zip(texels) {
        let (x, y) = (i % block_width, i / block_width);
        let partition = if partitions == 1 { 0 } else { select_partition(partition_seed, x, y, partitions, is_small) };
        let [low, high] = endpoints[partition];

        // The place in the grid, in sixteenths, between four weights
        let grid_x = (x_scale * x * (mode.width - 1) + 32) >> 6;
        let grid_y = (y_scale * y * (mode.height - 1) + 32) >> 6;
        let (part_x, part_y) = (grid_x & 0xF, grid_y & 0xF);
        let first = (grid_x >> 4) + (grid_y >> 4) * mode.width;
        let bottom_right = (part_x * part_y + 8) >> 4;
        let corners = [
            (first, 16 - part_x - part_y + bottom_right),
            (first + 1, part_x - bottom_right),
            (first + mode.width, part_y - bottom_right),
            (first + mode.width + 1, bottom_right),
        ];
        let weight = |plane| (corners.iter().map(|&(i, share)| grid_weight(i, plane) * share).sum::<i32>() + 8) >> 4;
        let first_weight = weight(0);
        let second_weight = if mode.is_dual_plane { weight(1) } else { 0 };

        *texel = [0, 1, 2, 3].map(|channel| {
            let weight = if channel == second_plane_channel { second_weight } else { first_weight };
            let expand = |value: i32| value << 8 | if format.is_srgb { 0x80 } else { value };
            let (low, high) = (expand(low[channel as usize]), expand(high[channel as usize]));
            ((low * (64 - weight) + high * weight + 32) >> 14) as u8
        });
    }
    Some(())
}

fn endpoint_value_count(mode: i32) -> i32 {
    ((mode >> 2) + 1) * 2
}

/// Moves a bit from the first value to the second, and makes the first signed.
fn transfer_bit(a: i32, b: i32) -> (i32, i32) {
    let signed = (a >> 1) & 0x3F;
    (if signed & 0x20 != 0 { signed - 0x40 } else { signed }, b >> 1 | a & 0x80)
}

/// The two colors that a partition's texels are between. None for HDR modes.
fn decode_endpoints(mode: i32, v: &[i32]) -> Option<[Color; 2]> {
    let gray = |value, alpha| [value, value, value, alpha];
    let blue_contract = |[r, g, b, a]: Color| [(r + b) >> 1, (g + b) >> 1, b, a];
    let endpoints = match (mode, v) {
        (0, &[v0, v1]) => [gray(v0, 0xFF), gray(v1, 0xFF)],
        (1, &[v0, v1]) => {
            let low = v0 >> 2 | v1 & 0xC0;
            [gray(low, 0xFF), gray(low + (v1 & 0x3F), 0xFF)]
        }
        (4, &[v0, v1, v2, v3]) => [gray(v0, v2), gray(v1, v3)],
        (5, &[v0, v1, v2, v3]) => {
            let (change, value) = transfer_bit(v1, v0);
            let (alpha_change, alpha) = transfer_bit(v3, v2);
            [gray(value, alpha), gray(value + change, alpha + alpha_change)]
        }
        (6, &[r, g, b, scale]) => [[(r * scale) >> 8, (g * scale) >> 8, (b * scale) >> 8, 0xFF], [r, g, b, 0xFF]],
        (10, &[r, g, b, scale, a0, a1]) => [[(r * scale) >> 8, (g * scale) >> 8, (b * scale) >> 8, a0], [r, g, b, a1]],
        (8 | 12, &[r0, r1, g0, g1, b0, b1, ref alpha @ ..]) => {
            let (a0, a1) = if let &[a0, a1] = alpha { (a0, a1) } else { (0xFF, 0xFF) };
            let (first, second) = ([r0, g0, b0, a0], [r1, g1, b1, a1]);
            if r1 + g1 + b1 >= r0 + g0 + b0 {
                [first, second]
            } else {
                [blue_contract(second), blue_contract(first)]
            }
        }
        (9 | 13, &[v0, v1, v2, v3, v4, v5, ref alpha @ ..]) => {
            let ((r_change, r), (g_change, g), (b_change, b)) =
                (transfer_bit(v1, v0), transfer_bit(v3, v2), transfer_bit(v5, v4));
            let (a_change, a) = if let &[v6, v7] = alpha { transfer_bit(v7, v6) } else { (0, 0xFF) };
            let (first, second) = ([r, g, b, a], [r + r_change, g + g_change, b + b_change, a + a_change]);
            if r_change + g_change + b_change >= 0 {
                [first, second]
            } else {
                [blue_contract(second), blue_contract(first)]
            }
        }
        _ => return None,
    };
    Some(endpoints.map(|color| color.map(|channel| channel.clamp(0, 0xFF))))
}

/// The partition a texel is in, from a pattern that the specification defines by this function.
fn select_partition(seed: i32, x: i32, y: i32, partitions: i32, is_small: bool) -> usize {
    let (x, y) = if is_small { (x as u32 * 2, y as u32 * 2) } else { (x as u32, y as u32) };
    let seed = seed + (partitions - 1) * 1024;
    let random = hash52(seed as u32);

    let (mut shift1, mut shift2) = (if seed & 2 != 0 { 4 } else { 5 }, if partitions == 3 { 6 } else { 5 });
    if seed & 1 == 0 {
        std::mem::swap(&mut shift1, &mut shift2);
    }
    // The four partitions compete; which one is highest depends on the place
    let height = |index: u32| {
        let slope = |nibble: u32, shift: u32| ((random >> (nibble * 4)) & 0xF).pow(2) >> shift;
        let start = random >> (14 - index * 4);
        (slope(index * 2, shift1) * x + slope(index * 2 + 1, shift2) * y).wrapping_add(start) & 0x3F
    };
    let a = height(0);
    let b = height(1);
    let c = if partitions < 3 { 0 } else { height(2) };
    let d = if partitions < 4 { 0 } else { height(3) };
    if a >= b && a >= c && a >= d {
        0
    } else if b >= c && b >= d {
        1
    } else if c >= d {
        2
    } else {
        3
    }
}

fn hash52(mut p: u32) -> u32 {
    p ^= p >> 15;
    p = p.wrapping_sub(p << 17);
    p = p.wrapping_add(p << 7);
    p = p.wrapping_add(p << 4);
    p ^= p >> 5;
    p = p.wrapping_add(p << 16);
    p ^= p >> 7;
    p ^= p >> 3;
    p ^= p << 6;
    p ^= p >> 17;
    p
}
