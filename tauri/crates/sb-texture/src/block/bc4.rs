//! BC4 and BC5: one or two channels, each a line of 8 values between two of 8 bits.

use super::{channel_steps, fit_channel, Block};

/// Reads the red of a block.
pub(crate) fn decode_bc4(block: &[u8; 8], signed: bool) -> Block<f32> {
    decode_channel(block, signed).map(|red| [red, 0.0, 0.0, 1.0])
}

/// Reads the red and green of a block.
pub(crate) fn decode_bc5(block: &[u8; 16], signed: bool) -> Block<f32> {
    let [red, green] = [0, 8].map(|start| decode_channel(&std::array::from_fn(|i| block[start + i]), signed));
    std::array::from_fn(|i| [red[i], green[i], 0.0, 1.0])
}

/// Writes the red of a block.
pub(crate) fn encode_bc4(pixels: &Block<f32>, signed: bool) -> [u8; 8] {
    encode_channel(&pixels.map(|pixel| pixel[0]), signed)
}

/// Writes the red and green of a block.
pub(crate) fn encode_bc5(pixels: &Block<f32>, signed: bool) -> [u8; 16] {
    super::bc1::join(encode_bc4(pixels, signed), encode_channel(&pixels.map(|pixel| pixel[1]), signed))
}

/// The 8 values a block can have. The order of the ends says whether the last two are the limits of the format.
fn steps(ends: [u8; 2], signed: bool) -> [f32; 8] {
    let divide = |value: f32, steps: f32| value / steps;
    if signed {
        // -128 means -1 as -127 does, but still counts as less in the order.
        let values = ends.map(|end| f32::from((end as i8).max(-127)) / 127.0);
        channel_steps(values, ends[0] as i8 <= ends[1] as i8, -1.0, divide)
    } else {
        channel_steps(ends.map(|end| f32::from(end) / 255.0), ends[0] <= ends[1], 0.0, divide)
    }
}

fn decode_channel(block: &[u8; 8], signed: bool) -> [f32; 16] {
    let steps = steps([block[0], block[1]], signed);
    let bits = u64::from_le_bytes(*block) >> 16;
    std::array::from_fn(|i| steps[((bits >> (3 * i)) & 7) as usize])
}

fn encode_channel(values: &[f32; 16], signed: bool) -> [u8; 8] {
    let low = if signed { -1.0 } else { 0.0 };
    let (mut lowest, mut highest) = (values[0], values[0]);
    for &value in values {
        if value < lowest {
            lowest = value;
        } else if value > highest {
            highest = value;
        }
    }
    // With 6 steps the limits of the format have codes of their own.
    let six = lowest == low || highest == 1.0;
    let [start, end] = fit_channel(values, six, low).map(|value| {
        if signed {
            let value = value * 127.0;
            (if value >= 0.0 { value + 0.5 } else { value - 0.5 }) as i8 as u8
        } else {
            (value * 255.0) as u8
        }
    });
    let ends = if six { [start, end] } else { [end, start] };

    let steps = steps(ends, signed);
    let mut bits = 0;
    for value in values.iter().rev() {
        let mut nearest = (0, 100_000.0);
        for (code, step) in (0..).zip(steps) {
            let distance = (step - value).abs();
            if distance < nearest.1 {
                nearest = (code, distance);
            }
        }
        bits = (bits << 3) | nearest.0;
    }
    (u64::from(ends[0]) | (u64::from(ends[1]) << 8) | (bits << 16)).to_le_bytes()
}
