//! Block compression: 4 x 4 pixels at a time.

pub(crate) mod bc1;
pub(crate) mod bc4;
pub(crate) mod bc6h;
pub(crate) mod bc7;
mod bptc;
mod fit;

/// The 16 pixels of a block, row by row, as RGBA.
pub(crate) type Block<T> = [[T; 4]; 16];

fn halves(block: &[u8; 16]) -> [[u8; 8]; 2] {
    [0, 8].map(|start| std::array::from_fn(|i| block[start + i]))
}

fn join(first: [u8; 8], second: [u8; 8]) -> [u8; 16] {
    std::array::from_fn(|i| if i < 8 { first[i] } else { second[i - 8] })
}

/// The values between two ends that a compressed channel can have: the ends first, then `STEPS` - 2 between them.
/// With 6 steps, `low` and `high` are the last two of the 8.
fn channel_steps(ends: [f32; 2], six: bool, low: f32, divide: impl Fn(f32, f32) -> f32) -> [f32; 8] {
    let mut steps = [ends[0], ends[1], 0.0, 0.0, 0.0, 0.0, low, 1.0];
    let last = if six { 5 } else { 7 };
    for i in 1..last {
        steps[i + 1] = divide(ends[0] * (last - i) as f32 + ends[1] * i as f32, last as f32);
    }
    steps
}

/// Finds the two ends whose steps between them fit the values best, by Newton's method. With 6 steps, 1 and `low` are
/// left out, as they have codes of their own.
fn fit_channel(points: &[f32; 16], six: bool, low: f32) -> [f32; 2] {
    let last = if six { 5 } else { 7 };
    let weights: [f32; 8] = std::array::from_fn(|i| i as f32 / last as f32);
    let step_count = last as f32;

    let (mut start, mut end) = (1.0, low);
    for &point in points {
        if point < start && (!six || point > low) {
            start = point;
        }
        if point > end && (!six || point < 1.0) {
            end = point;
        }
    }
    if six && start == end {
        end = 1.0;
    }

    for _ in 0..8 {
        if end - start < 1.0 / 256.0 {
            break;
        }
        let scale = step_count / (end - start);
        // The error's slope and curve at both ends
        let (mut start_slope, mut end_slope) = (0.0, 0.0);
        let (mut start_curve, mut end_curve) = (0.0, 0.0);
        for &point in points {
            let position = (point - start) * scale;
            let step = if position <= 0.0 {
                if six && point <= (start + low) * 0.5 {
                    continue;
                }
                0
            } else if position >= step_count {
                if six && point >= (end + 1.0) * 0.5 {
                    continue;
                }
                last
            } else {
                (position + 0.5) as usize
            };
            let (start_weight, end_weight) = (weights[last - step], weights[step]);
            let difference = start_weight * start + end_weight * end - point;
            start_slope += start_weight * difference;
            start_curve += start_weight * start_weight;
            end_slope += end_weight * difference;
            end_curve += end_weight * end_weight;
        }

        if start_curve > 0.0 {
            start -= start_slope / start_curve;
        }
        if end_curve > 0.0 {
            end -= end_slope / end_curve;
        }
        if start > end {
            std::mem::swap(&mut start, &mut end);
        }
        if start_slope * start_slope < 1.0 / 64.0 && end_slope * end_slope < 1.0 / 64.0 {
            break;
        }
    }
    [start.clamp(low, 1.0), end.clamp(low, 1.0)]
}

/// Numbers below a limit that look random but are the same in every run.
#[cfg(test)]
fn random_numbers() -> impl FnMut(u32) -> u32 {
    let mut state = 1u32;
    move |below| {
        state = state.wrapping_mul(0x915F77F5).wrapping_add(1);
        (state >> 16) % below
    }
}
