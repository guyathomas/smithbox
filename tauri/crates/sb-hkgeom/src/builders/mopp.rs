//! MOPP byte code (hkpMoppCode): the bounding volume tree of the older (hkp) games' mesh collision.
//!
//! The code works in a quantised space: a point `p` is `(p - offset.xyz) * offset.w`, where `offset.w` is 2^24 over the
//! largest extent, so every coordinate fits 24 bits. Instructions compare one byte of it at a time, the top byte at
//! first; a rescale moves the region's origin and takes a finer byte. Operands are big-endian, and the code is padded
//! with 0xCD to 16 bytes.
//!
//! | Opcode   | Instruction |
//! |----------|-------------|
//! | 01-04    | Rescale: x, y and z of the region in the current byte, then the opcode as more bits of precision |
//! | 05-08    | Jump over a number of bytes, which has 8, 16, 24 or 32 bits |
//! | 09 0A 0B | Add 8, 16 or 32 bits to the terminals that follow |
//! | 10-12    | Split x, y or z: left (next) if the query reaches below byte 1, right (8-bit jump) if above byte 2 |
//! | 13-1C    | Split a diagonal, in the same form |
//! | 20-22    | Split x, y or z at one byte, with an 8-bit jump to the right side |
//! | 23-25    | Split x, y or z in the same way, with 16-bit jumps to both sides |
//! | 26-28    | Cut x, y or z: the query ends here if it is outside the two bytes |
//! | 30-4F    | Terminal (shape key) 0 to 31 |
//! | 50 51 52 | Terminal of 8, 16 or 24 bits |
//! | 70       | Jump to a 32-bit address |

use sb_io::{Error, Result, Vector3, Vector4};

/// The first byte compared is the top one of a coordinate's 24 bits.
const TOP_SHIFT: i32 = 16;

const QUANTA: i32 = 1 << 24;

/// Triangle bounds grow by this many quanta, so that a query's rounding never drops a triangle.
const PAD: i32 = 4;

/// How many right sides may be nested in each other.
const MAX_DEPTH: usize = 4096;

/// A triangle to place, and the terminal the code gives for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub vertices: [Vector3; 3],
    pub key: u32,
}

/// Code, and the space it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Mopp {
    pub code: Vec<u8>,
    /// The origin, and the scale in w, as hkpMoppCode's info holds them.
    pub offset: Vector4,
}

/// Makes the code for triangles: a tree of splits at the median. A query reaches every triangle whose bounds it
/// overlaps.
///
/// Without triangles the code is a single cut, meant to stop every query. One that spans all of x passes it, though,
/// and runs into the padding, which isn't an instruction. C# writes the same.
pub fn compile(triangles: &[Triangle]) -> Mopp {
    let bounds = |t: &Triangle| {
        let [a, b, c] = t.vertices;
        (a.min(b.min(c)), a.max(b.max(c)))
    };
    let all = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
    let (min, max) = match triangles {
        [] => (Vector3::ZERO, Vector3::ONE),
        _ => triangles.iter().map(bounds).fold(all, |(min, max), (lo, hi)| (min.min(lo), max.max(hi))),
    };

    // A small margin around the mesh, as the games' own code has
    let extent = max - min;
    let largest = max_or_nan(extent.x, max_or_nan(extent.y, extent.z));
    let margin = 0.01 + largest * 0.002;
    let origin = min - Vector3::splat(margin);
    let scale = (QUANTA - 1) as f32 / (largest + 2.0 * margin);

    let quantise = |point: Vector3, pad: i32| {
        // Wraps for coordinates far outside, as C# does
        quanta((point - origin) * scale).map(|q| (q as i32).wrapping_add(pad).clamp(0, QUANTA - 1))
    };
    let mut items: Vec<Item> = triangles
        .iter()
        .map(|triangle| {
            let (lo, hi) = bounds(triangle);
            Item { lo: quantise(lo, -PAD), hi: quantise(hi, PAD), key: triangle.key }
        })
        .collect();

    let mut code = Vec::new();
    if items.is_empty() {
        code.extend([0x26, 0xFF, 0x00]);
    } else {
        let frame = Frame { origin: [0; 3], shift: TOP_SHIFT, passed: [(i32::MIN, i32::MAX); 3] };
        emit(&mut items, frame, 0, &mut code);
    }
    code.resize(code.len().next_multiple_of(16), 0xCD);
    Mopp { code, offset: origin.extend(scale) }
}

/// `MathF.Max`: the first one that is NaN, if any. A file with NaN vertices gets its bits.
fn max_or_nan(a: f32, b: f32) -> f32 {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else {
        a.max(b)
    }
}

fn quanta(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z].map(f32::floor)
}

/// A triangle's quantised bounds.
#[derive(Clone, Copy)]
struct Item {
    lo: [i32; 3],
    hi: [i32; 3],
    key: u32,
}

/// The region a node's bytes are in, and what the query already passed.
#[derive(Clone, Copy)]
struct Frame {
    origin: [i32; 3],
    shift: i32,
    /// The bytes of the last cut on each axis.
    passed: [(i32, i32); 3],
}

impl Frame {
    fn byte(&self, quantum: i32, axis: usize) -> i32 {
        (quantum - self.origin[axis]) >> self.shift
    }
}

/// Writes a node: its cuts, a rescale if its bounds allow a finer byte, then a terminal, or a split into two halves.
/// There must be an item. Halving bounds the depth.
fn emit(items: &mut [Item], mut frame: Frame, mut key_base: u32, code: &mut Vec<u8>) {
    let lowest = |items: &[Item], axis: usize| items.iter().map(|i| i.lo[axis]).min().unwrap_or_default();
    let highest = |items: &[Item], axis: usize| items.iter().map(|i| i.hi[axis]).max().unwrap_or_default();
    let node = [0, 1, 2].map(|axis| (lowest(items, axis), highest(items, axis)));

    let ranges = loop {
        let ranges = [0, 1, 2].map(|axis| (frame.byte(node[axis].0, axis), frame.byte(node[axis].1, axis)));

        // Cuts, where the node is tighter than what the query passed
        for (axis, &(lo, hi)) in ranges.iter().enumerate() {
            let passed = &mut frame.passed[axis];
            if lo > passed.0 || hi < passed.1 {
                code.extend([0x26 + axis as u8, lo as u8, hi as u8]);
                *passed = (lo, hi);
            }
        }

        // A finer byte, once the node fits in half the range or less on every axis
        let span = ranges.iter().map(|(lo, hi)| hi - lo + 1).max().unwrap_or_default();
        let Some(bits) = (1..=frame.shift.min(4)).take_while(|bits| span << bits <= 256).last() else {
            break ranges;
        };
        code.push(bits as u8);
        for (axis, (lo, hi)) in ranges.into_iter().enumerate() {
            code.push(lo as u8);
            frame.origin[axis] += lo << frame.shift;
            // A query that passed the coarser cut can reach the region's edges in the finer byte
            frame.passed[axis] = (0, ((hi - lo + 1) << bits) - 1);
        }
        frame.shift -= bits;
    };

    // Terminals are relative to a base, which moves once the keys are far from it
    let lowest_key = items.iter().map(|i| i.key).min().unwrap_or_default();
    let step = lowest_key - key_base;
    if step >= 256 {
        let [a, b, c, d] = step.to_be_bytes();
        match step {
            ..65536 => code.extend([0x0A, c, d]),
            _ => code.extend([0x0B, a, b, c, d]),
        }
        key_base = lowest_key;
    }

    if let [item] = items {
        // Less than 256, or the base would have moved
        match (item.key - key_base) as u8 {
            key @ ..32 => code.push(0x30 + key),
            key => code.extend([0x50, key]),
        }
        return;
    }

    // Split the longest axis at the median of the triangles' middles
    let length = |axis: usize| ranges[axis].1 - ranges[axis].0;
    let mut axis = 0;
    for other in 1..3 {
        if length(other) > length(axis) {
            axis = other;
        }
    }
    let is_one_byte = length(axis) == 0;
    if is_one_byte {
        // There is no finer byte left to tell them apart, so both halves are always visited
        items.sort_by_key(|i| i.key);
    } else {
        items.sort_by_key(|i| (frame.byte(i.lo[axis], axis) + frame.byte(i.hi[axis], axis), i.key));
    }
    let (left, right) = items.split_at_mut(items.len() / 2);
    let (left_hi, right_lo) = match is_one_byte {
        true => (255, 0),
        false => (frame.byte(highest(left, axis), axis), frame.byte(lowest(right, axis), axis)),
    };

    let start = code.len();
    emit(left, frame, key_base, code);
    let length = code.len() - start;
    let [.., b, c, d] = length.to_be_bytes();
    let (axis, left_hi, right_lo) = (axis as u8, left_hi as u8, right_lo as u8);
    let split: &[u8] = match length {
        ..256 => &[0x10 + axis, left_hi, right_lo, d],
        // The left side is next, the right one past it
        256..65536 => &[0x23 + axis, left_hi, right_lo, 0, 0, c, d],
        // The right side goes through a 24-bit jump over the left one. C# doesn't notice more than 16 MB either
        _ => &[0x23 + axis, left_hi, right_lo, 0, 4, 0, 0, 0x07, b, c, d],
    };
    code.splice(start..start, split.iter().copied());
    emit(right, frame, key_base, code);
}

/// The terminals (shape keys) whose region a box reaches. Diagonal splits are taken both ways, so there are more than
/// needed for code that has them. What [`compile`] writes doesn't.
pub fn query(code: &[u8], offset: Vector4, min: Vector3, max: Vector3) -> Result<Vec<u32>> {
    // Stays NaN, then 0, for a coordinate that is one
    let quantise = |p: Vector3| quanta((p - offset.xyz()) * offset.w).map(|q| q.clamp(0.0, (QUANTA - 1) as f32) as i32);
    walk(code, quantise(min), quantise(max))
}

/// Every terminal of the code, by walking both sides of every split.
pub fn all_terminals(code: &[u8]) -> Result<Vec<u32>> {
    walk(code, [i32::MIN / 4; 3], [i32::MAX / 4; 3])
}

fn walk(code: &[u8], min: [i32; 3], max: [i32; 3]) -> Result<Vec<u32>> {
    #[derive(Clone, Copy)]
    struct Region {
        origin: [i32; 3],
        shift: i32,
        key_base: u32,
    }

    let mut terminals = Vec::new();
    let mut region = Region { origin: [0; 3], shift: TOP_SHIFT, key_base: 0 };
    let mut position = 0i64;
    // The left sides still to visit
    let mut waiting: Vec<(i64, Region)> = Vec::new();
    // Damaged code can jump back for ever. Real code passes each instruction about once
    let mut steps = (1 << 20) + 16 * code.len();

    loop {
        let at = usize::try_from(position).unwrap_or(usize::MAX);
        let Some(&opcode) = code.get(at) else {
            return Err(Error::invalid_data(format!("The MOPP code jumps outside, to {position}.")));
        };
        steps = steps.checked_sub(1).ok_or_else(|| Error::invalid_data("The MOPP code never ends."))?;

        // Operands are only read when they matter, so that code cut short fails where it does in C#
        let operand = |first: usize, size: usize| {
            let bytes = code.get(at + first..at + first + size);
            let value = bytes.map(|bytes| bytes.iter().fold(0u32, |value, &byte| value << 8 | u32::from(byte)));
            value.ok_or_else(|| Error::invalid_data("The MOPP code ends within an instruction."))
        };
        let byte = |index: usize| Ok::<_, Error>(operand(index, 1)? as i32);
        let low = |axis: usize| (min[axis] - region.origin[axis]) >> region.shift;
        let high = |axis: usize| (max[axis] - region.origin[axis]) >> region.shift;

        let next = |length: i64| (Some(position + length), None);
        let (left, right) = match opcode {
            0x01..=0x04 => {
                for axis in 0..3 {
                    region.origin[axis] += byte(1 + axis)? << region.shift;
                }
                region.shift -= i32::from(opcode);
                if region.shift < 0 {
                    return Err(Error::invalid_data("The MOPP code is more precise than its coordinates."));
                }
                next(4)
            }
            0x05..=0x08 => {
                let size = usize::from(opcode - 4);
                next(1 + size as i64 + i64::from(operand(1, size)? as i32))
            }
            // The region and base carry into the chunk: resetting either loses triangles in the games' code
            0x70 => (Some(i64::from(operand(1, 4)? as i32)), None),
            // They add up: a 32-bit one gives the subpart, the shorter ones step within it
            0x09..=0x0B => {
                let size = 1 << (opcode - 0x09);
                region.key_base = region.key_base.wrapping_add(operand(1, size)?);
                next(1 + size as i64)
            }
            0x10..=0x1C => {
                let (is_left, is_right) = match usize::from(opcode - 0x10) {
                    axis @ ..3 => (low(axis) <= byte(1)?, high(axis) >= byte(2)?),
                    _ => (true, true),
                };
                let jump = if is_right { Some(byte(3)?) } else { None };
                (is_left.then_some(position + 4), jump.map(|jump| position + 4 + i64::from(jump)))
            }
            0x20..=0x22 => {
                let (axis, plane) = (usize::from(opcode - 0x20), byte(1)?);
                let jump = if high(axis) >= plane { Some(byte(2)?) } else { None };
                ((low(axis) <= plane).then_some(position + 3), jump.map(|jump| position + 3 + i64::from(jump)))
            }
            0x23..=0x25 => {
                let axis = usize::from(opcode - 0x23);
                let (left, right) =
                    (position + 7 + i64::from(operand(3, 2)?), position + 7 + i64::from(operand(5, 2)?));
                ((low(axis) <= byte(1)?).then_some(left), (high(axis) >= byte(2)?).then_some(right))
            }
            0x26..=0x28 => {
                let axis = usize::from(opcode - 0x26);
                let is_outside = high(axis) < byte(1)? || low(axis) > byte(2)?;
                if is_outside {
                    (None, None)
                } else {
                    next(3)
                }
            }
            0x30..=0x52 => {
                let key =
                    if opcode < 0x50 { u32::from(opcode - 0x30) } else { operand(1, usize::from(opcode - 0x4F))? };
                terminals.push(region.key_base.wrapping_add(key));
                (None, None)
            }
            _ => return Err(Error::invalid_data(format!("The MOPP opcode {opcode:02X} at {position} isn't known."))),
        };

        position = match (left, right) {
            (Some(left), Some(right)) => {
                waiting.push((left, region));
                if waiting.len() > MAX_DEPTH {
                    return Err(Error::invalid_data("The MOPP code is nested too deep."));
                }
                right
            }
            (Some(only), None) | (None, Some(only)) => only,
            (None, None) => match waiting.pop() {
                Some((left, its_region)) => {
                    region = its_region;
                    left
                }
                None => return Ok(terminals),
            },
        };
    }
}
