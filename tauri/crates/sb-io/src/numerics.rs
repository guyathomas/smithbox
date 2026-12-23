//! The arithmetic of .NET's `System.Numerics` on the vector types of this crate, bit for bit.
//!
//! The C# app builds and edits geometry with these functions, and files built from it can only match when every
//! rounding does. Two things decide that:
//!
//! - .NET evaluates `Transform`, `Lerp`, matrix and quaternion products with fused multiply-adds
//!   (`MultiplyAddEstimate`, one rounding), on every processor since 2013. `f32::mul_add` is the same operation.
//!   `Cross`, `CreateFromQuaternion`, `GetDeterminant` and plain operators are not fused.
//! - Dot products add in pairs: `(x + y) + (z + w)`.
//!
//! `System.Numerics` calls the C runtime for `CreateRotationX/Y/Z`, `CreateFromAxisAngle` and `Slerp`, so those
//! differ in the last bit between Windows and Linux in C# as well. `CreateFromYawPitchRoll` doesn't: its sines come
//! from .NET's own vector code, which is ported here.
//!
//! Like in .NET, rows are vectors: `v.transform(m)` is `v * M`, and translation is in the fourth row.

use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

use crate::{Quaternion, Vector2, Vector3, Vector4};

/// `Vector128.Max`: NaN when either is NaN, and +0 above -0.
fn max(x: f32, y: f32) -> f32 {
    if y < x || x.is_nan() || (x == y && y.is_sign_negative()) {
        x
    } else {
        y
    }
}

/// `Vector128.Min`: NaN when either is NaN, and -0 below +0.
fn min(x: f32, y: f32) -> f32 {
    if x < y || x.is_nan() || (x == y && x.is_sign_negative()) {
        x
    } else {
        y
    }
}

fn lerp(x: f32, y: f32, amount: f32) -> f32 {
    x.mul_add(1.0 - amount, y * amount)
}

macro_rules! vector_operators {
    ($type:ident: $($field:ident)+) => {
        impl Add for $type {
            type Output = Self;
            fn add(self, other: Self) -> Self {
                Self { $($field: self.$field + other.$field),+ }
            }
        }
        impl Sub for $type {
            type Output = Self;
            fn sub(self, other: Self) -> Self {
                Self { $($field: self.$field - other.$field),+ }
            }
        }
        impl Mul for $type {
            type Output = Self;
            fn mul(self, other: Self) -> Self {
                Self { $($field: self.$field * other.$field),+ }
            }
        }
        impl Mul<f32> for $type {
            type Output = Self;
            fn mul(self, factor: f32) -> Self {
                Self { $($field: self.$field * factor),+ }
            }
        }
        impl Mul<$type> for f32 {
            type Output = $type;
            fn mul(self, vector: $type) -> $type {
                vector * self
            }
        }
        impl Div for $type {
            type Output = Self;
            fn div(self, other: Self) -> Self {
                Self { $($field: self.$field / other.$field),+ }
            }
        }
        impl Div<f32> for $type {
            type Output = Self;
            fn div(self, divisor: f32) -> Self {
                Self { $($field: self.$field / divisor),+ }
            }
        }
        impl Neg for $type {
            type Output = Self;
            fn neg(self) -> Self {
                Self { $($field: -self.$field),+ }
            }
        }
        impl AddAssign for $type {
            fn add_assign(&mut self, other: Self) {
                *self = *self + other;
            }
        }
        impl SubAssign for $type {
            fn sub_assign(&mut self, other: Self) {
                *self = *self - other;
            }
        }
        impl MulAssign for $type {
            fn mul_assign(&mut self, other: Self) {
                *self = *self * other;
            }
        }
        impl MulAssign<f32> for $type {
            fn mul_assign(&mut self, factor: f32) {
                *self = *self * factor;
            }
        }
        impl DivAssign<f32> for $type {
            fn div_assign(&mut self, divisor: f32) {
                *self = *self / divisor;
            }
        }

        impl $type {
            pub const ZERO: Self = Self::splat(0.0);
            pub const ONE: Self = Self::splat(1.0);

            /// The same value in every component.
            pub const fn splat(value: f32) -> Self {
                Self { $($field: value),+ }
            }

            pub fn length_squared(self) -> f32 {
                self.dot(self)
            }

            pub fn length(self) -> f32 {
                self.length_squared().sqrt()
            }

            /// `self / length`: NaN for a zero vector, as in .NET.
            pub fn normalize(self) -> Self {
                self / self.length()
            }

            pub fn distance_squared(self, other: Self) -> f32 {
                (self - other).length_squared()
            }

            pub fn distance(self, other: Self) -> f32 {
                self.distance_squared(other).sqrt()
            }

            pub fn min(self, other: Self) -> Self {
                Self { $($field: min(self.$field, other.$field)),+ }
            }

            pub fn max(self, other: Self) -> Self {
                Self { $($field: max(self.$field, other.$field)),+ }
            }

            /// `Clamp`: unlike `f32::clamp`, a minimum above the maximum gives the maximum.
            pub fn clamp(self, low: Self, high: Self) -> Self {
                self.max(low).min(high)
            }

            pub fn abs(self) -> Self {
                Self { $($field: self.$field.abs()),+ }
            }

            pub fn lerp(self, other: Self, amount: f32) -> Self {
                Self { $($field: lerp(self.$field, other.$field, amount)),+ }
            }
        }
    };
}

vector_operators!(Vector2: x y);
vector_operators!(Vector3: x y z);
vector_operators!(Vector4: x y z w);

impl Vector2 {
    pub const UNIT_X: Self = Self::new(1.0, 0.0);
    pub const UNIT_Y: Self = Self::new(0.0, 1.0);

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    /// `x1 * y2 - y1 * x2`
    pub fn cross(self, other: Self) -> f32 {
        self.x * other.y - self.y * other.x
    }

    /// `Vector2.Transform(position, matrix)`
    pub fn transform(self, m: &Matrix4x4) -> Self {
        let row = |a: f32, b: f32, d: f32| b.mul_add(self.y, a * self.x) + d;
        Self::new(row(m.m11, m.m21, m.m41), row(m.m12, m.m22, m.m42))
    }
}

impl Vector3 {
    pub const UNIT_X: Self = Self::new(1.0, 0.0, 0.0);
    pub const UNIT_Y: Self = Self::new(0.0, 1.0, 0.0);
    pub const UNIT_Z: Self = Self::new(0.0, 0.0, 1.0);

    pub fn dot(self, other: Self) -> f32 {
        // .NET adds the fourth lane too. It is +0, which turns a -0 into +0
        (self.x * other.x + self.y * other.y) + (self.z * other.z + 0.0)
    }

    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    /// `Vector3.Transform(position, matrix)`: with translation, without a division by w.
    pub fn transform(self, m: &Matrix4x4) -> Self {
        self.transform_to_4(m).xyz()
    }

    /// `Vector4.Transform(position, matrix)` for a `Vector3`.
    pub fn transform_to_4(self, m: &Matrix4x4) -> Vector4 {
        let row = |a: f32, b: f32, c: f32, d: f32| c.mul_add(self.z, b.mul_add(self.y, a * self.x)) + d;
        Vector4 {
            x: row(m.m11, m.m21, m.m31, m.m41),
            y: row(m.m12, m.m22, m.m32, m.m42),
            z: row(m.m13, m.m23, m.m33, m.m43),
            w: row(m.m14, m.m24, m.m34, m.m44),
        }
    }

    /// `Vector3.TransformNormal(normal, matrix)`: without translation.
    pub fn transform_normal(self, m: &Matrix4x4) -> Self {
        let row = |a: f32, b: f32, c: f32| c.mul_add(self.z, b.mul_add(self.y, a * self.x));
        Self { x: row(m.m11, m.m21, m.m31), y: row(m.m12, m.m22, m.m32), z: row(m.m13, m.m23, m.m33) }
    }

    /// `Vector3.Transform(value, rotation)`
    pub fn rotate(self, rotation: Quaternion) -> Self {
        self.extend(1.0).rotate(rotation).xyz()
    }

    /// `Vector3.Reflect(vector, normal)`
    pub fn reflect(self, normal: Self) -> Self {
        let dot = self.dot(normal);
        let factor = -(dot + dot);
        Self {
            x: factor.mul_add(normal.x, self.x),
            y: factor.mul_add(normal.y, self.y),
            z: factor.mul_add(normal.z, self.z),
        }
    }

    pub const fn extend(self, w: f32) -> Vector4 {
        Vector4::new(self.x, self.y, self.z, w)
    }
}

impl Vector4 {
    pub const UNIT_X: Self = Self::new(1.0, 0.0, 0.0, 0.0);
    pub const UNIT_Y: Self = Self::new(0.0, 1.0, 0.0, 0.0);
    pub const UNIT_Z: Self = Self::new(0.0, 0.0, 1.0, 0.0);
    pub const UNIT_W: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    pub const fn xyz(self) -> Vector3 {
        Vector3::new(self.x, self.y, self.z)
    }

    pub fn dot(self, other: Self) -> f32 {
        (self.x * other.x + self.y * other.y) + (self.z * other.z + self.w * other.w)
    }

    /// `Vector4.Transform(vector, matrix)`
    pub fn transform(self, m: &Matrix4x4) -> Self {
        let row = |a: f32, b: f32, c: f32, d: f32| d.mul_add(self.w, c.mul_add(self.z, b.mul_add(self.y, a * self.x)));
        Self {
            x: row(m.m11, m.m21, m.m31, m.m41),
            y: row(m.m12, m.m22, m.m32, m.m42),
            z: row(m.m13, m.m23, m.m33, m.m43),
            w: row(m.m14, m.m24, m.m34, m.m44),
        }
    }

    /// `Vector4.Transform(value, rotation)`
    pub fn rotate(self, rotation: Quaternion) -> Self {
        let value = Quaternion::new(self.x, self.y, self.z, self.w);
        let result = rotation * (value * rotation.conjugate());
        Self::new(result.x, result.y, result.z, result.w)
    }
}

impl From<Quaternion> for Vector4 {
    fn from(q: Quaternion) -> Self {
        Self::new(q.x, q.y, q.z, q.w)
    }
}

impl From<Vector4> for Quaternion {
    fn from(v: Vector4) -> Self {
        Self::new(v.x, v.y, v.z, v.w)
    }
}

impl Quaternion {
    pub const IDENTITY: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    pub fn dot(self, other: Self) -> f32 {
        Vector4::from(self).dot(other.into())
    }

    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    pub fn normalize(self) -> Self {
        (Vector4::from(self) / self.length()).into()
    }

    pub fn conjugate(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, self.w)
    }

    /// `Quaternion.Inverse`: zero when the length is (nearly) zero.
    pub fn inverse(self) -> Self {
        let length_squared = self.length_squared();
        if length_squared <= 1.192_092_9e-7 {
            return Self::new(0.0, 0.0, 0.0, 0.0);
        }
        (Vector4::from(self.conjugate()) / length_squared).into()
    }

    /// `Quaternion.Concatenate(value1, value2)`: the rotation `self` followed by `next`.
    pub fn concatenate(self, next: Self) -> Self {
        next * self
    }

    /// `Quaternion.Lerp`: normalized, and the short way round.
    pub fn lerp(self, other: Self, amount: f32) -> Self {
        let other = if self.dot(other) >= 0.0 { other } else { -other };
        let mix = |a: f32, b: f32| a.mul_add(1.0 - amount, b * amount);
        Self::new(mix(self.x, other.x), mix(self.y, other.y), mix(self.z, other.z), mix(self.w, other.w)).normalize()
    }

    pub fn slerp(self, other: Self, amount: f32) -> Self {
        let (mut cos, mut sign) = (self.dot(other), 1.0);
        if cos < 0.0 {
            (cos, sign) = (-cos, -1.0);
        }
        let (a, b) = if cos > 0.999_999 {
            (1.0 - amount, amount * sign)
        } else {
            let angle = cos.acos();
            let inverse_sin = 1.0 / angle.sin();
            (((1.0 - amount) * angle).sin() * inverse_sin, (amount * angle).sin() * inverse_sin * sign)
        };
        self * a + other * b
    }

    /// The axis must be normalized.
    pub fn from_axis_angle(axis: Vector3, angle: f32) -> Self {
        let (sin, cos) = (angle * 0.5).sin_cos();
        Self::new(axis.x * sin, axis.y * sin, axis.z * sin, cos)
    }

    /// `Quaternion.CreateFromYawPitchRoll`: yaw around y, pitch around x, roll around z.
    pub fn from_yaw_pitch_roll(yaw: f32, pitch: f32, roll: f32) -> Self {
        let ([sr, sp, sy, _], [cr, cp, cy, _]) = sin_cos([roll * 0.5, pitch * 0.5, yaw * 0.5, 0.0]);
        Self {
            x: cy * sp * cr + sy * cp * sr,
            y: sy * cp * cr - cy * sp * sr,
            z: cy * cp * sr - sy * sp * cr,
            w: cy * cp * cr + sy * sp * sr,
        }
    }

    pub fn from_rotation_matrix(m: &Matrix4x4) -> Self {
        let trace = m.m11 + m.m22 + m.m33;
        if trace > 0.0 {
            let root = (trace + 1.0).sqrt();
            let s = 0.5 / root;
            Self::new((m.m23 - m.m32) * s, (m.m31 - m.m13) * s, (m.m12 - m.m21) * s, root * 0.5)
        } else if m.m11 >= m.m22 && m.m11 >= m.m33 {
            let root = (1.0 + m.m11 - m.m22 - m.m33).sqrt();
            let s = 0.5 / root;
            Self::new(0.5 * root, (m.m12 + m.m21) * s, (m.m13 + m.m31) * s, (m.m23 - m.m32) * s)
        } else if m.m22 > m.m33 {
            let root = (1.0 + m.m22 - m.m11 - m.m33).sqrt();
            let s = 0.5 / root;
            Self::new((m.m21 + m.m12) * s, 0.5 * root, (m.m32 + m.m23) * s, (m.m31 - m.m13) * s)
        } else {
            let root = (1.0 + m.m33 - m.m11 - m.m22).sqrt();
            let s = 0.5 / root;
            Self::new((m.m31 + m.m13) * s, (m.m32 + m.m23) * s, 0.5 * root, (m.m12 - m.m21) * s)
        }
    }
}

/// `value1 * value2`: the rotation `value2` followed by `value1`.
impl Mul for Quaternion {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        let lane = |own: f32, [bx, by, bz]: [f32; 3], [sx, sy, sz]: [f32; 3]| {
            let sum = own * self.w;
            let sum = (bx * self.x).mul_add(sx, sum);
            let sum = (by * self.y).mul_add(sy, sum);
            (bz * self.z).mul_add(sz, sum)
        };
        Self {
            x: lane(b.x, [b.w, b.z, b.y], [1.0, 1.0, -1.0]),
            y: lane(b.y, [b.z, b.w, b.x], [-1.0, 1.0, 1.0]),
            z: lane(b.z, [b.y, b.x, b.w], [1.0, -1.0, 1.0]),
            w: lane(b.w, [b.x, b.y, b.z], [-1.0, -1.0, -1.0]),
        }
    }
}

impl Mul<f32> for Quaternion {
    type Output = Self;
    fn mul(self, factor: f32) -> Self {
        (Vector4::from(self) * factor).into()
    }
}

impl Add for Quaternion {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        (Vector4::from(self) + other.into()).into()
    }
}

impl Neg for Quaternion {
    type Output = Self;
    fn neg(self) -> Self {
        (-Vector4::from(self)).into()
    }
}

/// `System.Numerics.Plane`: the points where the dot product with `normal` plus `d` is 0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Plane {
    pub normal: Vector3,
    pub d: f32,
}

impl Plane {
    pub const fn new(normal: Vector3, d: f32) -> Self {
        Self { normal, d }
    }

    /// `Plane.Normalize`: a normal of length 1. A normal too long to measure gives a plane of zeros.
    pub fn normalize(self) -> Self {
        let length_squared = self.normal.length_squared();
        if length_squared == f32::INFINITY {
            return Self::default();
        }
        let length = length_squared.sqrt();
        Self { normal: self.normal / length, d: self.d / length }
    }

    /// `Plane.DotCoordinate`: the distance of a point from a normalized plane, positive on the side of the normal.
    pub fn dot_coordinate(self, value: Vector3) -> f32 {
        self.normal.extend(self.d).dot(value.extend(1.0))
    }
}

/// `System.Numerics.Matrix4x4`: `m41`, `m42` and `m43` are the translation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct Matrix4x4 {
    pub m11: f32,
    pub m12: f32,
    pub m13: f32,
    pub m14: f32,
    pub m21: f32,
    pub m22: f32,
    pub m23: f32,
    pub m24: f32,
    pub m31: f32,
    pub m32: f32,
    pub m33: f32,
    pub m34: f32,
    pub m41: f32,
    pub m42: f32,
    pub m43: f32,
    pub m44: f32,
}

impl Default for Matrix4x4 {
    /// The identity. C#'s `default(Matrix4x4)` is all zeros instead: use [`Matrix4x4::ZERO`] for it.
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl From<[Vector4; 4]> for Matrix4x4 {
    fn from(rows: [Vector4; 4]) -> Self {
        Self::from_rows(rows)
    }
}

impl From<Matrix4x4> for [Vector4; 4] {
    fn from(m: Matrix4x4) -> Self {
        m.rows()
    }
}

impl Matrix4x4 {
    pub const ZERO: Self = Self::from_rows([Vector4::ZERO; 4]);
    pub const IDENTITY: Self = Self::from_rows([Vector4::UNIT_X, Vector4::UNIT_Y, Vector4::UNIT_Z, Vector4::UNIT_W]);

    pub const fn from_rows([a, b, c, d]: [Vector4; 4]) -> Self {
        Self {
            m11: a.x,
            m12: a.y,
            m13: a.z,
            m14: a.w,
            m21: b.x,
            m22: b.y,
            m23: b.z,
            m24: b.w,
            m31: c.x,
            m32: c.y,
            m33: c.z,
            m34: c.w,
            m41: d.x,
            m42: d.y,
            m43: d.z,
            m44: d.w,
        }
    }

    pub const fn rows(&self) -> [Vector4; 4] {
        [
            Vector4::new(self.m11, self.m12, self.m13, self.m14),
            Vector4::new(self.m21, self.m22, self.m23, self.m24),
            Vector4::new(self.m31, self.m32, self.m33, self.m34),
            Vector4::new(self.m41, self.m42, self.m43, self.m44),
        ]
    }

    pub const fn translation(&self) -> Vector3 {
        Vector3::new(self.m41, self.m42, self.m43)
    }

    pub fn set_translation(&mut self, value: Vector3) {
        (self.m41, self.m42, self.m43) = (value.x, value.y, value.z);
    }

    pub const fn from_translation(value: Vector3) -> Self {
        let mut result = Self::IDENTITY;
        result.m41 = value.x;
        result.m42 = value.y;
        result.m43 = value.z;
        result
    }

    pub const fn from_scale(scale: Vector3) -> Self {
        let mut result = Self::IDENTITY;
        result.m11 = scale.x;
        result.m22 = scale.y;
        result.m33 = scale.z;
        result
    }

    pub fn from_quaternion(q: Quaternion) -> Self {
        let (xx, yy, zz) = (q.x * q.x, q.y * q.y, q.z * q.z);
        let (xy, wz, xz) = (q.x * q.y, q.z * q.w, q.z * q.x);
        let (wy, yz, wx) = (q.y * q.w, q.y * q.z, q.x * q.w);
        Self::from_rows([
            Vector4::new(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy), 0.0),
            Vector4::new(2.0 * (xy - wz), 1.0 - 2.0 * (zz + xx), 2.0 * (yz + wx), 0.0),
            Vector4::new(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (yy + xx), 0.0),
            Vector4::UNIT_W,
        ])
    }

    /// The axis must be normalized.
    pub fn from_axis_angle(axis: Vector3, angle: f32) -> Self {
        Self::from_quaternion(Quaternion::from_axis_angle(axis, angle))
    }

    pub fn from_yaw_pitch_roll(yaw: f32, pitch: f32, roll: f32) -> Self {
        Self::from_quaternion(Quaternion::from_yaw_pitch_roll(yaw, pitch, roll))
    }

    pub fn from_rotation_x(radians: f32) -> Self {
        let (sin, cos) = radians.sin_cos();
        let mut m = Self::IDENTITY;
        (m.m22, m.m23, m.m32, m.m33) = (cos, sin, 0.0 - sin, cos);
        m
    }

    pub fn from_rotation_y(radians: f32) -> Self {
        let (sin, cos) = radians.sin_cos();
        let mut m = Self::IDENTITY;
        (m.m11, m.m13, m.m31, m.m33) = (cos, 0.0 - sin, sin, cos);
        m
    }

    pub fn from_rotation_z(radians: f32) -> Self {
        let (sin, cos) = radians.sin_cos();
        let mut m = Self::IDENTITY;
        (m.m11, m.m12, m.m21, m.m22) = (cos, sin, 0.0 - sin, cos);
        m
    }

    pub fn transpose(&self) -> Self {
        let [a, b, c, d] = self.rows();
        Self::from_rows([
            Vector4::new(a.x, b.x, c.x, d.x),
            Vector4::new(a.y, b.y, c.y, d.y),
            Vector4::new(a.z, b.z, c.z, d.z),
            Vector4::new(a.w, b.w, c.w, d.w),
        ])
    }

    pub fn determinant(&self) -> f32 {
        let m = self;
        let a = m.m33 * m.m44 - m.m34 * m.m43;
        let b = m.m32 * m.m44 - m.m34 * m.m42;
        let c = m.m32 * m.m43 - m.m33 * m.m42;
        let d = m.m31 * m.m44 - m.m34 * m.m41;
        let e = m.m31 * m.m43 - m.m33 * m.m41;
        let f = m.m31 * m.m42 - m.m32 * m.m41;
        m.m11 * (m.m22 * a - m.m23 * b + m.m24 * c) - m.m12 * (m.m21 * a - m.m23 * d + m.m24 * e)
            + m.m13 * (m.m21 * b - m.m22 * d + m.m24 * f)
            - m.m14 * (m.m21 * c - m.m22 * e + m.m23 * f)
    }

    /// `Matrix4x4.Invert`, or `None` where it returns false (its result is then all NaN).
    pub fn invert(&self) -> Option<Self> {
        // The vector code .NET runs on x64, lane by lane, from the transposed matrix
        type V = [f32; 4];
        let pick = |v: V, [a, b, c, d]: [usize; 4]| -> V { [v[a], v[b], v[c], v[d]] };
        // `Sse.Shuffle`: two lanes of the first vector, then two of the second
        let shuffle = |v: V, w: V, control: u8| -> V {
            let lane = |shift: u8| usize::from(control >> shift & 3);
            [v[lane(0)], v[lane(2)], w[lane(4)], w[lane(6)]]
        };
        let zip = |v: V, w: V, f: fn(f32, f32) -> f32| -> V { std::array::from_fn(|i| f(v[i], w[i])) };
        let mul = |v: V, w: V| zip(v, w, |a, b| a * b);
        let add = |v: V, w: V| zip(v, w, |a, b| a + b);
        let sub = |v: V, w: V| zip(v, w, |a, b| a - b);
        // -v * w + addend with one rounding
        let nmadd = |v: V, w: V, addend: V| -> V { std::array::from_fn(|i| (-v[i]).mul_add(w[i], addend[i])) };

        let columns = self.transpose().rows().map(|r| [r.x, r.y, r.z, r.w]);
        let [c0, c1, c2, c3] = columns;

        let d0 = mul(pick(c2, [0, 0, 1, 1]), pick(c3, [2, 3, 2, 3]));
        let d1 = mul(pick(c0, [0, 0, 1, 1]), pick(c1, [2, 3, 2, 3]));
        let d2 = mul(shuffle(c2, c0, 136), shuffle(c3, c1, 221));
        let d0 = nmadd(pick(c2, [2, 3, 2, 3]), pick(c3, [0, 0, 1, 1]), d0);
        let d1 = nmadd(pick(c0, [2, 3, 2, 3]), pick(c1, [0, 0, 1, 1]), d1);
        let d2 = nmadd(shuffle(c2, c0, 221), shuffle(c3, c1, 136), d2);

        let t = shuffle(d0, d2, 93);
        let u = shuffle(d1, d2, 253);
        let r0 = mul(pick(c1, [1, 2, 0, 1]), shuffle(t, d0, 50));
        let r1 = mul(pick(c0, [2, 0, 1, 0]), shuffle(t, d0, 153));
        let r2 = mul(pick(c3, [1, 2, 0, 1]), shuffle(u, d1, 50));
        let r3 = mul(pick(c2, [2, 0, 1, 0]), shuffle(u, d1, 153));

        let t = shuffle(d0, d2, 4);
        let u = shuffle(d1, d2, 164);
        let r0 = nmadd(pick(c1, [2, 3, 1, 2]), shuffle(d0, t, 147), r0);
        let r1 = nmadd(pick(c0, [3, 2, 3, 1]), shuffle(d0, t, 38), r1);
        let r2 = nmadd(pick(c3, [2, 3, 1, 2]), shuffle(d1, u, 147), r2);
        let r3 = nmadd(pick(c2, [3, 2, 3, 1]), shuffle(d1, u, 38), r3);

        let s0 = mul(pick(c1, [3, 0, 3, 0]), pick(shuffle(d0, d2, 74), [0, 3, 2, 0]));
        let s1 = mul(pick(c0, [1, 3, 0, 2]), pick(shuffle(d0, d2, 76), [3, 0, 1, 2]));
        let s2 = mul(pick(c3, [3, 0, 3, 0]), pick(shuffle(d1, d2, 234), [0, 3, 2, 0]));
        let s3 = mul(pick(c2, [1, 3, 0, 2]), pick(shuffle(d1, d2, 236), [3, 0, 1, 2]));

        // Lanes 0 and 2 of the first operand, 1 and 3 of the second
        let join = |v: V, w: V| pick(shuffle(v, w, 216), [0, 2, 1, 3]);
        let r0 = join(add(r0, s0), sub(r0, s0));
        let r1 = join(sub(r1, s1), add(r1, s1));
        let r2 = join(add(r2, s2), sub(r2, s2));
        let r3 = join(sub(r3, s3), add(r3, s3));

        let vector = |v: V| Vector4::new(v[0], v[1], v[2], v[3]);
        let determinant = vector(r0).dot(vector(c0));
        // .NET compares with `float.Epsilon`, the smallest value above zero
        if determinant.abs() < f32::from_bits(1) {
            return None;
        }
        let inverse = 1.0 / determinant;
        Some(Self::from_rows([r0, r1, r2, r3].map(|r| vector(r) * inverse)))
    }

    /// `Matrix4x4.Decompose`. The rotation is `None` where .NET returns false (and an identity rotation).
    pub fn decompose(&self) -> Decomposed {
        const EPSILON: f32 = 0.0001;
        const AXES: [Vector3; 3] = [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z];

        let rows = self.rows();
        let mut basis = [rows[0].xyz(), rows[1].xyz(), rows[2].xyz()];
        let mut scale = basis.map(Vector3::length);
        let [x, y, z] = scale;
        let (a, b, c) = if x < y {
            if y < z {
                (2, 1, 0)
            } else if x < z {
                (1, 2, 0)
            } else {
                (1, 0, 2)
            }
        } else if x < z {
            (2, 0, 1)
        } else if y < z {
            (0, 2, 1)
        } else {
            (0, 1, 2)
        };

        if scale[a] < EPSILON {
            basis[a] = AXES[a];
        }
        basis[a] = basis[a].normalize();
        if scale[b] < EPSILON {
            let Vector3 { x, y, z } = basis[a].abs();
            let axis = if x < y {
                if y < z || x < z {
                    0
                } else {
                    2
                }
            } else if x < z || y < z {
                1
            } else {
                2
            };
            basis[b] = basis[a].cross(AXES[axis]);
        }
        basis[b] = basis[b].normalize();
        if scale[c] < EPSILON {
            basis[c] = basis[a].cross(basis[b]);
        }
        basis[c] = basis[c].normalize();

        let matrix = |basis: [Vector3; 3]| {
            Self::from_rows([basis[0].extend(0.0), basis[1].extend(0.0), basis[2].extend(0.0), Vector4::UNIT_W])
        };
        let mut determinant = matrix(basis).determinant();
        if determinant < 0.0 {
            scale[a] = -scale[a];
            basis[a] = -basis[a];
            determinant = -determinant;
        }
        let error = determinant - 1.0;
        let is_rotation = error * error <= EPSILON || error.is_nan();
        Decomposed {
            scale: Vector3::new(scale[0], scale[1], scale[2]),
            rotation: is_rotation.then(|| Quaternion::from_rotation_matrix(&matrix(basis))),
            translation: self.translation(),
        }
    }
}

/// The parts of [`Matrix4x4::decompose`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decomposed {
    pub scale: Vector3,
    pub rotation: Option<Quaternion>,
    pub translation: Vector3,
}

/// `value1 * value2`: the transform `value1` followed by `value2`.
impl Mul for Matrix4x4 {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        Self::from_rows(self.rows().map(|row| row.transform(&other)))
    }
}

/// `Vector128.SinCos`. All lanes take the same path, so a large angle in one lane changes the last bit in others.
fn sin_cos(angles: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    const SMALL: u32 = 0x3F49_0FDC; // pi / 4
    const POLYNOMIAL: u32 = 0x3BFF_FFFF;
    const LARGE: u32 = 0x4A98_9680; // 5,000,000
    const TINY: u32 = 0x38FF_FFFF;

    let bits = angles.map(|x| x.abs().to_bits() as i32);
    let all_below = |limit: u32| bits.iter().all(|&b| b < limit as i32);
    let any_above = |limit: u32| bits.iter().any(|&b| b > limit as i32);

    let pairs: [(f32, f32); 4] = if all_below(SMALL) {
        if any_above(POLYNOMIAL) {
            angles.map(|x| {
                let x = f64::from(x);
                (sin_polynomial(x) as f32, cos_small(x) as f32)
            })
        } else {
            angles.map(|x| {
                let square = x * x;
                ((-1.0f32 / 6.0).mul_add(square * x, x), (-0.5f32).mul_add(square, 1.0))
            })
        }
    } else if all_below(LARGE) {
        angles.map(|x| {
            let (sin, cos) = sin_cos_reduced(f64::from(x));
            (sin as f32, cos as f32)
        })
    } else {
        angles.map(f32::sin_cos)
    };

    let is_tiny = |i: usize| bits[i] <= TINY as i32;
    (
        std::array::from_fn(|i| if is_tiny(i) { angles[i] } else { pairs[i].0 }),
        std::array::from_fn(|i| if is_tiny(i) { 1.0 } else { pairs[i].1 }),
    )
}

// The coefficients are .NET's (from AMD's libm), written with the digits its decompiled code shows
#[allow(clippy::excessive_precision)]
fn sin_polynomial(r: f64) -> f64 {
    let square = r * r;
    let high = 2.755_731_610_372_880_2e-6_f64.mul_add(square, -0.000_198_412_698_367_611_27);
    let low = 0.008_333_333_333_330_95_f64.mul_add(square, -1.0 / 6.0);
    high.mul_add(square * square, low).mul_add(square * r, r)
}

#[allow(clippy::excessive_precision)]
fn cos_polynomial(r: f64) -> f64 {
    let square = r * r;
    let high = (-2.755_731_727_234_489e-7_f64).mul_add(square, 2.480_158_729_876_704_4e-5);
    let low = (-0.001_388_888_888_888_739_8_f64).mul_add(square, 1.0 / 24.0);
    high.mul_add(square * square, low)
}

fn cos_small(x: f64) -> f64 {
    let square = x * x;
    let half = square * 0.5;
    let rest = 1.0 - half;
    cos_polynomial(x).mul_add(square * square, rest + (1.0 - rest - half))
}

#[allow(clippy::excessive_precision)]
fn sin_cos_reduced(x: f64) -> (f64, f64) {
    const ROUND: f64 = 6_755_399_441_055_744.0;
    let magnitude = x.abs();
    let shifted = std::f64::consts::FRAC_2_PI.mul_add(magnitude, ROUND);
    let region = shifted.to_bits();
    let turns = shifted - ROUND;
    let head = (-1.570_796_326_734_125_6_f64).mul_add(turns, magnitude);
    let tail = turns * 6.077_100_506_303_966e-11;
    let reduced = head - tail;
    let tail = 2.022_266_248_795_950_6e-21_f64.mul_add(turns, -(head - reduced - tail));
    let r = reduced - tail;

    let square = r * r;
    let sin = sin_polynomial(r);
    let cos = cos_polynomial(r).mul_add(square * square, (-0.5f64).mul_add(square, 1.0));
    let (sin, cos) = if region & 1 == 0 { (sin, cos) } else { (cos, sin) };
    let negate_sin = x.is_sign_negative() != (region >> 1 & 1 == 1);
    let negate_cos = region.wrapping_add(1) & 2 != 0;
    (if negate_sin { -sin } else { sin }, if negate_cos { -cos } else { cos })
}
