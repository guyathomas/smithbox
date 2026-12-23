//! The arithmetic of .NET that decides the last bit of a clip's values. Everything here gives the bits .NET 10 gives on
//! x64, found by comparing random values. Which NaN comes out of a calculation isn't kept.

use sb_io::{Quaternion, Vector3};

pub(crate) fn vector3([x, y, z]: [f32; 3]) -> Vector3 {
    Vector3 { x, y, z }
}

pub(crate) fn quaternion([x, y, z, w]: [f32; 4]) -> Quaternion {
    Quaternion { x, y, z, w }
}

pub(crate) fn components(q: Quaternion) -> [f32; 4] {
    [q.x, q.y, q.z, q.w]
}

/// Quaternion.Dot. The products are added in pairs, not from left to right.
pub(crate) fn dot(a: Quaternion, b: Quaternion) -> f32 {
    (a.x * b.x + a.y * b.y) + (a.z * b.z + a.w * b.w)
}

pub(crate) fn length_squared(q: Quaternion) -> f32 {
    dot(q, q)
}

pub(crate) fn length(q: Quaternion) -> f32 {
    length_squared(q).sqrt()
}

/// Quaternion.Normalize. A quaternion of length 0 gives NaN.
pub(crate) fn normalize(q: Quaternion) -> Quaternion {
    let length = length(q);
    quaternion(components(q).map(|v| v / length))
}

/// Keeps a track's rotations in one hemisphere, so that neighbouring keys blend the short way.
pub(crate) fn same_hemisphere(q: Quaternion, previous: &mut Option<Quaternion>) -> Quaternion {
    let turn = previous.is_some_and(|previous| dot(q, previous) < 0.0);
    let q = if turn { quaternion(components(q).map(|v| -v)) } else { q };
    *previous = Some(q);
    q
}

/// Math.Min: NaN if either is, and -0 below 0. Rust's own `min` gives the other value for NaN.
pub(crate) fn min(a: f64, b: f64) -> f64 {
    if a < b || a.is_nan() || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// Math.Max: NaN if either is, and 0 above -0.
pub(crate) fn max(a: f64, b: f64) -> f64 {
    if a > b || a.is_nan() || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/// A quaternion from three components and the one that was left out.
pub(crate) fn insert([a, b, c]: [f32; 3], at: usize, value: f32) -> Quaternion {
    quaternion(match at {
        0 => [value, a, b, c],
        1 => [a, value, b, c],
        2 => [a, b, value, c],
        _ => [a, b, c, value],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_and_max_are_those_of_dotnet() {
        let cases = [(1.0, 2.0, 1.0, 2.0), (-0.0, 0.0, -0.0, 0.0), (0.0, 0.0, 0.0, 0.0), (-0.0, -0.0, -0.0, -0.0)];
        for (a, b, low, high) in cases {
            for (a, b) in [(a, b), (b, a)] {
                assert_eq!((min(a, b).to_bits(), max(a, b).to_bits()), (f64::to_bits(low), f64::to_bits(high)));
                assert!([min(a, f64::NAN), min(f64::NAN, a), max(a, f64::NAN), max(f64::NAN, a)]
                    .iter()
                    .all(|v| v.is_nan()));
            }
        }
    }
}
