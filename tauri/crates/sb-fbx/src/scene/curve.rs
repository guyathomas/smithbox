//! Animation curves.

use crate::node::FbxNode;
use crate::TICKS_PER_SECOND;
use sb_io::{Error, Result};
use std::cmp::Ordering;

const CONSTANT: i32 = 0x2;
const LINEAR: i32 = 0x4;
const CUBIC: i32 = 0x8;
/// With `CONSTANT`: the value of the next key instead of this one.
const CONSTANT_NEXT: i32 = 0x100;

/// A curve that keeps its first value before the first key and its last after the last.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FbxCurve {
    /// The value of a curve without keys.
    pub default: f64,
    pub keys: Vec<FbxKey>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FbxKey {
    pub time: i64,
    pub value: f32,
    /// FBX's `KeyAttrFlags`: how the values up to the next key are found.
    pub flags: i32,
    /// The slope at this key, per second.
    pub right_slope: f32,
    /// The slope at the next key, per second.
    pub next_left_slope: f32,
}

impl FbxCurve {
    pub(super) fn read(node: &FbxNode) -> Result<Self> {
        let longs = |name| node.child(name).map(FbxNode::longs).unwrap_or_default();
        let doubles = |name| node.child(name).map(FbxNode::doubles);
        let times = longs("KeyTime");
        let values = doubles("KeyValueFloat").or_else(|| doubles("KeyValueDouble")).unwrap_or_default();
        let default = match node.child_value("Default") {
            Some(value) => {
                value.as_f64().ok_or_else(|| Error::invalid_data("The default of an FBX curve isn't a number."))?
            }
            None => 0.0,
        };

        let key = |(time, value)| FbxKey { time, value, flags: LINEAR, right_slope: 0.0, next_left_slope: 0.0 };
        let mut keys: Vec<FbxKey> = times.into_iter().zip(values.into_iter().map(|v| v as f32)).map(key).collect();

        // Each attribute (flags and four numbers) is for a number of keys in a row
        let data = doubles("KeyAttrDataFloat").unwrap_or_default();
        let key_counts = longs("KeyAttrRefCount");
        let mut rest = &mut keys[..];
        for (attribute, flags) in longs("KeyAttrFlags").into_iter().enumerate() {
            let count = key_counts.get(attribute).map_or(rest.len(), |&n| n.clamp(0, rest.len() as i64) as usize);
            let (keys, others) = rest.split_at_mut(count);
            rest = others;
            let number = |i: usize| data.get(4 * attribute + i).map_or(0.0, |&v| v as f32);
            for key in keys {
                (key.flags, key.right_slope, key.next_left_slope) = (flags as i32, number(0), number(1));
            }
        }
        Ok(Self { default, keys })
    }

    /// The value at a time.
    pub fn evaluate(&self, time: i64) -> f64 {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else {
            return self.default;
        };
        if time <= first.time {
            return first.value.into();
        }
        if time >= last.time {
            return last.value.into();
        }
        match self.search(time) {
            Ok(key) => self.keys[key].value.into(),
            Err(next) => interpolate(&self.keys[next - 1], &self.keys[next], time),
        }
    }

    /// .NET's binary search. Which of several keys at the same time it finds, and what it does with times that aren't
    /// in order, differs from Rust's.
    fn search(&self, time: i64) -> Result<usize, usize> {
        let (mut low, mut high) = (0, self.keys.len());
        while low < high {
            let middle = low + (high - 1 - low) / 2;
            match self.keys[middle].time.cmp(&time) {
                Ordering::Equal => return Ok(middle),
                Ordering::Less => low = middle + 1,
                Ordering::Greater => high = middle,
            }
        }
        Err(low)
    }
}

/// The value between two keys.
fn interpolate(key: &FbxKey, next: &FbxKey, time: i64) -> f64 {
    let (v0, v1) = (f64::from(key.value), f64::from(next.value));
    if key.flags & CONSTANT != 0 {
        return if key.flags & CONSTANT_NEXT != 0 { v1 } else { v0 };
    }
    let span = next.time.wrapping_sub(key.time) as f64;
    let t = time.wrapping_sub(key.time) as f64 / span;
    if key.flags & CUBIC == 0 {
        return v0 + (v1 - v0) * t;
    }

    // Hermite
    let seconds = span / TICKS_PER_SECOND as f64;
    let m0 = f64::from(key.right_slope) * seconds;
    let m1 = f64::from(key.next_left_slope) * seconds;
    let t2 = t * t;
    let t3 = t2 * t;
    (2.0 * t3 - 3.0 * t2 + 1.0) * v0 + (t3 - 2.0 * t2 + t) * m0 + (-2.0 * t3 + 3.0 * t2) * v1 + (t3 - t2) * m1
}
