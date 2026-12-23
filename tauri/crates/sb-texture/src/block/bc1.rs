//! BC1, BC2 and BC3: a line of 4 colours between two of 16 bits each, with alpha as one bit, 4 bits or a line of 8.

use super::{channel_steps, fit_channel, Block};

/// How much each channel matters to the eye, with green as 1.
const LUMINANCE: [f32; 3] = [0.2125 / 0.7154, 1.0, 0.0721 / 0.7154];
const LUMINANCE_INVERSE: [f32; 3] = [0.7154 / 0.2125, 1.0, 0.7154 / 0.0721];

type Color = [f32; 3];

pub(crate) fn decode_bc1(block: &[u8; 8]) -> Block<f32> {
    decode_color(block, true)
}

pub(crate) fn decode_bc2(block: &[u8; 16]) -> Block<f32> {
    let (alpha, color) = halves(block);
    let mut pixels = decode_color(&color, false);
    let mut bits = u64::from_le_bytes(alpha);
    for pixel in &mut pixels {
        pixel[3] = (bits & 0xF) as f32 * (1.0 / 15.0);
        bits >>= 4;
    }
    pixels
}

pub(crate) fn decode_bc3(block: &[u8; 16]) -> Block<f32> {
    let (alpha, color) = halves(block);
    let mut pixels = decode_color(&color, false);
    let steps = alpha_steps([alpha[0], alpha[1]], alpha[0] <= alpha[1]);
    let mut bits = u64::from_le_bytes(alpha) >> 16;
    for pixel in &mut pixels {
        pixel[3] = steps[(bits & 7) as usize];
        bits >>= 3;
    }
    pixels
}

/// Pixels whose alpha is less than `threshold` become transparent black.
pub(crate) fn encode_bc1(pixels: &Block<f32>, threshold: f32) -> [u8; 8] {
    encode_color(pixels, Some(threshold))
}

pub(crate) fn encode_bc2(pixels: &Block<f32>) -> [u8; 16] {
    let mut alpha = 0;
    for pixel in pixels.iter().rev() {
        alpha = (alpha << 4) | (u64::from((pixel[3] * 15.0 + 0.5) as u32) & 0xF);
    }
    join(alpha.to_le_bytes(), encode_color(pixels, None))
}

pub(crate) fn encode_bc3(pixels: &Block<f32>) -> [u8; 16] {
    join(encode_alpha(&pixels.map(|pixel| pixel[3])), encode_color(pixels, None))
}

fn halves(block: &[u8; 16]) -> ([u8; 8], [u8; 8]) {
    let [first, second] = [0, 8].map(|start| std::array::from_fn(|i| block[start + i]));
    (first, second)
}

pub(super) fn join(first: [u8; 8], second: [u8; 8]) -> [u8; 16] {
    std::array::from_fn(|i| if i < 8 { first[i] } else { second[i - 8] })
}

/// Reads a colour of 5, 6 and 5 bits.
fn unpack(color: u16) -> Color {
    [
        f32::from(color >> 11) * (1.0 / 31.0),
        f32::from((color >> 5) & 0x3F) * (1.0 / 63.0),
        f32::from(color & 0x1F) * (1.0 / 31.0),
    ]
}

fn pack(color: Color) -> u16 {
    let [red, green, blue] = color.map(|value| value.clamp(0.0, 1.0));
    let bits = |value: f32, largest: f32| (value * largest + 0.5) as u16;
    (bits(red, 31.0) << 11) | (bits(green, 63.0) << 5) | bits(blue, 31.0)
}

fn weigh(color: Color, weights: &Color) -> Color {
    std::array::from_fn(|i| color[i] * weights[i])
}

fn mix(a: Color, b: Color, amount: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * amount)
}

fn dot(a: Color, b: Color) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn subtract(a: Color, b: Color) -> Color {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Decodes the colours. With `key`, the order of the two ends says whether one of the 4 is transparent.
fn decode_color(block: &[u8; 8], key: bool) -> Block<f32> {
    let ends = [u16::from_le_bytes([block[0], block[1]]), u16::from_le_bytes([block[2], block[3]])];
    let [first, second] = ends.map(unpack);
    let opaque = |[red, green, blue]: Color| [red, green, blue, 1.0];
    let colors = if key && ends[0] <= ends[1] {
        [opaque(first), opaque(second), opaque(mix(first, second, 0.5)), [0.0; 4]]
    } else {
        [first, second, mix(first, second, 1.0 / 3.0), mix(first, second, 2.0 / 3.0)].map(opaque)
    };
    let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    std::array::from_fn(|i| colors[((bits >> (2 * i)) & 3) as usize])
}

/// Encodes the colours. With a threshold, a block that has pixels with less alpha than that is made of 3 colours and a
/// transparent one.
fn encode_color(pixels: &Block<f32>, threshold: Option<f32>) -> [u8; 8] {
    let is_clear = |pixel: &[f32; 4]| threshold.is_some_and(|threshold| pixel[3] < threshold);
    let clear = pixels.iter().filter(|pixel| is_clear(pixel)).count();
    if clear == pixels.len() {
        return [0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
    }
    let steps = if clear > 0 { 3 } else { 4 };

    let quantized = pixels.map(|[red, green, blue, _]| {
        let quantize = |value: f32, largest: f32| ((value * largest + 0.5) as i32) as f32 * (1.0 / largest);
        weigh([quantize(red, 31.0), quantize(green, 63.0), quantize(blue, 31.0)], &LUMINANCE)
    });
    let [start, end] = fit_colors(&quantized, steps).map(|color| pack(weigh(color, &LUMINANCE_INVERSE)));
    if steps == 4 && start == end {
        return write(start, end, 0);
    }

    // The order of the ends says how many steps there are.
    let (first, second) = if (steps == 3) == (start <= end) { (start, end) } else { (end, start) };
    let origin = weigh(unpack(first), &LUMINANCE);
    let direction = subtract(weigh(unpack(second), &LUMINANCE), origin);
    let last = (steps - 1) as f32;
    let scale = if start == end { 0.0 } else { last / dot(direction, direction) };
    let direction = direction.map(|value| value * scale);

    let codes: &[u32] = if steps == 3 { &[0, 2, 1] } else { &[0, 2, 3, 1] };
    let mut bits = 0;
    for pixel in pixels.iter().rev() {
        let code = if is_clear(pixel) {
            3
        } else {
            let color = weigh([pixel[0], pixel[1], pixel[2]], &LUMINANCE);
            let position = dot(subtract(color, origin), direction);
            if position <= 0.0 {
                0
            } else if position >= last {
                1
            } else {
                codes[(position + 0.5) as usize]
            }
        };
        bits = (bits << 2) | code;
    }
    write(first, second, bits)
}

fn write(first: u16, second: u16, bits: u32) -> [u8; 8] {
    (u64::from(first) | (u64::from(second) << 16) | (u64::from(bits) << 32)).to_le_bytes()
}

/// Finds the two ends whose steps between them fit the colours best, by Newton's method.
fn fit_colors(points: &[Color; 16], steps: usize) -> [Color; 2] {
    let last = steps - 1;
    let weights: [f32; 4] = std::array::from_fn(|i| i as f32 / last as f32);

    let (mut start, mut end) = (LUMINANCE, [0.0; 3]);
    for point in points {
        for i in 0..3 {
            if point[i] < start[i] {
                start[i] = point[i];
            }
            if point[i] > end[i] {
                end[i] = point[i];
            }
        }
    }
    let diagonal = subtract(end, start);
    let length = dot(diagonal, diagonal);
    if length < f32::MIN_POSITIVE {
        return [start, end];
    }

    // The colours may lie along any of the four diagonals of their box.
    let inverse = 1.0 / length;
    let direction = diagonal.map(|value| value * inverse);
    let middle: Color = std::array::from_fn(|i| (start[i] + end[i]) * 0.5);
    let mut spread = [0.0f32; 4];
    for point in points {
        let [red, green, blue] = weigh(subtract(*point, middle), &direction);
        let sums = [red + green + blue, red + green - blue, red - green + blue, red - green - blue];
        for (spread, sum) in spread.iter_mut().zip(sums) {
            *spread += sum * sum;
        }
    }
    let mut widest = 0;
    for i in 1..4 {
        if spread[i] > spread[widest] {
            widest = i;
        }
    }
    if widest & 2 != 0 {
        std::mem::swap(&mut start[1], &mut end[1]);
    }
    if widest & 1 != 0 {
        std::mem::swap(&mut start[2], &mut end[2]);
    }
    if length < 1.0 / 4096.0 {
        return [start, end];
    }

    const SMALL: f32 = (0.25 / 64.0) * (0.25 / 64.0);
    for _ in 0..8 {
        let colors: [Color; 4] = std::array::from_fn(|step| {
            let weight = weights[step.min(last)];
            let other = weights[last - step.min(last)];
            std::array::from_fn(|i| start[i] * other + end[i] * weight)
        });
        let direction = subtract(end, start);
        let length = dot(direction, direction);
        if length < 1.0 / 4096.0 {
            break;
        }
        let scale = last as f32 / length;
        let direction = direction.map(|value| value * scale);

        // The error's slope and curve at both ends.
        let (mut start_slope, mut end_slope) = ([0.0; 3], [0.0; 3]);
        let (mut start_curve, mut end_curve) = (0.0, 0.0);
        for point in points {
            let position = dot(subtract(*point, start), direction);
            let step = if position <= 0.0 {
                0
            } else if position >= last as f32 {
                last
            } else {
                (position + 0.5) as usize
            };
            let difference = subtract(colors[step], *point);
            let (start_weight, end_weight) = (weights[last - step], weights[step]);
            let (start_part, end_part) = (start_weight * (1.0 / 8.0), end_weight * (1.0 / 8.0));
            start_curve += start_part * start_weight;
            end_curve += end_part * end_weight;
            for i in 0..3 {
                start_slope[i] += start_part * difference[i];
                end_slope[i] += end_part * difference[i];
            }
        }

        if start_curve > 0.0 {
            let factor = -1.0 / start_curve;
            for i in 0..3 {
                start[i] += start_slope[i] * factor;
            }
        }
        if end_curve > 0.0 {
            let factor = -1.0 / end_curve;
            for i in 0..3 {
                end[i] += end_slope[i] * factor;
            }
        }
        if start_slope.iter().chain(&end_slope).all(|slope| slope * slope < SMALL) {
            break;
        }
    }
    [start, end]
}

/// The 8 alphas a block can have.
fn alpha_steps(ends: [u8; 2], six: bool) -> [f32; 8] {
    let ends = ends.map(|end| f32::from(end) * (1.0 / 255.0));
    channel_steps(ends, six, 0.0, |value, steps| value * (1.0 / steps))
}

fn encode_alpha(alpha: &[f32; 16]) -> [u8; 8] {
    let quantized = alpha.map(|value| ((value * 255.0 + 0.5) as i32) as f32 * (1.0 / 255.0));
    // Starts from the first alpha as it is, which can lie outside of the rounded ones.
    let (mut lowest, mut highest) = (alpha[0], alpha[0]);
    for value in quantized {
        if value < lowest {
            lowest = value;
        } else if value > highest {
            highest = value;
        }
    }
    if lowest == 1.0 {
        return [0xFF, 0xFF, 0, 0, 0, 0, 0, 0];
    }

    let six = lowest == 0.0 || highest == 1.0;
    let [start, end] = fit_channel(&quantized, six, 0.0).map(|value| (value * 255.0 + 0.5) as u8);
    if !six && start == end {
        return [start, end, 0, 0, 0, 0, 0, 0];
    }
    // The order of the ends says how many steps there are.
    let ends = if six { [start, end] } else { [end, start] };
    let steps = alpha_steps(ends, six);
    let last = if six { 5.0 } else { 7.0 };
    let scale = if steps[0] == steps[1] { 0.0 } else { last / (steps[1] - steps[0]) };
    let codes: &[u64] = if six { &[0, 2, 3, 4, 5, 1] } else { &[0, 2, 3, 4, 5, 6, 7, 1] };

    let mut bits = 0;
    for &value in alpha.iter().rev() {
        let position = (value - steps[0]) * scale;
        let code = if position <= 0.0 {
            if six && value <= steps[0] * 0.5 {
                6
            } else {
                0
            }
        } else if position >= last {
            if six && value >= (steps[1] + 1.0) * 0.5 {
                7
            } else {
                1
            }
        } else {
            codes[(position + 0.5) as usize]
        };
        bits = (bits << 3) | code;
    }
    (u64::from(ends[0]) | (u64::from(ends[1]) << 8) | (bits << 16)).to_le_bytes()
}
