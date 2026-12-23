//! What `sb_io::numerics` doesn't have: C#'s `Math`, and shorthands.

use sb_io::numerics::Matrix4x4;
use sb_io::{Vector3, Vector4};

/// A degree in radians.
pub(crate) const RADIANS: f32 = std::f32::consts::PI / 180.0;

/// `Math.Max` of C#: NaN if either is.
pub(crate) fn max(a: f32, b: f32) -> f32 {
    if a > b || a.is_nan() {
        a
    } else {
        b
    }
}

/// `Math.Min` of C#: NaN if either is.
pub(crate) fn min(a: f32, b: f32) -> f32 {
    if a < b || a.is_nan() {
        a
    } else {
        b
    }
}

/// Each component between 0 and 1. NaN stays.
pub(crate) fn clamp01(v: Vector4) -> Vector4 {
    let clamp = |x| min(max(x, 0.0), 1.0);
    Vector4::new(clamp(v.x), clamp(v.y), clamp(v.z), clamp(v.w))
}

/// The Z axis for a vector without a length.
pub(crate) fn normalize_or_z(v: Vector3) -> Vector3 {
    if v.length_squared() > 1e-12 {
        v.normalize()
    } else {
        Vector3::UNIT_Z
    }
}

/// What the X, Y and Z axes become.
pub(crate) fn from_axes(x: Vector3, y: Vector3, z: Vector3) -> Matrix4x4 {
    Matrix4x4::from_rows([x.extend(0.0), y.extend(0.0), z.extend(0.0), Vector4::UNIT_W])
}

/// Radians, around Z, then X, then Y, as the games turn nodes and models.
pub(crate) fn from_rotation_zxy(angles: Vector3) -> Matrix4x4 {
    let (x, z) = (Matrix4x4::from_rotation_x(angles.x), Matrix4x4::from_rotation_z(angles.z));
    multiply(&multiply(&z, &x), &Matrix4x4::from_rotation_y(angles.y))
}

pub(crate) fn without_translation(m: &Matrix4x4) -> Matrix4x4 {
    let mut rotation = *m;
    rotation.set_translation(Vector3::ZERO);
    rotation
}

// `sb_io` has these bit for bit, with fused multiply-adds, which are library calls unless the build may assume a newer
// processor. The ones here differ from it in the last digits, and are for what is done for each node or particle: with
// the others, the models of 20,000 particles take five times as long and the forces on them twice.

/// `Vector3.Transform`
pub(crate) fn transform(v: Vector3, m: &Matrix4x4) -> Vector3 {
    transform_normal(v, m) + m.translation()
}

/// `Vector3.TransformNormal`
pub(crate) fn transform_normal(v: Vector3, m: &Matrix4x4) -> Vector3 {
    Vector3::new(
        v.x * m.m11 + v.y * m.m21 + v.z * m.m31,
        v.x * m.m12 + v.y * m.m22 + v.z * m.m32,
        v.x * m.m13 + v.y * m.m23 + v.z * m.m33,
    )
}

/// `Matrix4x4.Multiply`
pub(crate) fn multiply(a: &Matrix4x4, b: &Matrix4x4) -> Matrix4x4 {
    let ([x, y, z, w], [r1, r2, r3, r4]) = (b.rows(), a.rows());
    let row = |r: Vector4| x * r.x + y * r.y + z * r.z + w * r.w;
    Matrix4x4::from_rows([row(r1), row(r2), row(r3), row(r4)])
}

/// The product with `Matrix4x4.CreateTranslation`. An infinite offset leaves NaN in the axes, as in C#.
pub(crate) fn translate(m: &Matrix4x4, offset: Vector3) -> Matrix4x4 {
    multiply(m, &Matrix4x4::from_translation(offset))
}
