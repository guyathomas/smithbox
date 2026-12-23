//! Vectors and matrices as in System.Numerics: a vector is a row, so `v * M`, and a child's matrix comes before its
//! parent's.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vector2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vector4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// Four rows. The last one is the translation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix4x4(pub [[f32; 4]; 4]);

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

impl Vector2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl Vector3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    pub const ONE: Self = Self::new(1.0, 1.0, 1.0);
    pub const UNIT_X: Self = Self::new(1.0, 0.0, 0.0);
    pub const UNIT_Y: Self = Self::new(0.0, 1.0, 0.0);
    pub const UNIT_Z: Self = Self::new(0.0, 0.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    pub fn distance(self, other: Self) -> f32 {
        (self - other).length()
    }

    pub fn distance_squared(self, other: Self) -> f32 {
        (self - other).length_squared()
    }

    /// NaN for a vector without a length.
    pub fn normalize(self) -> Self {
        self / self.length()
    }

    /// The Z axis for a vector without a length.
    pub(crate) fn normalize_or_z(self) -> Self {
        if self.length_squared() > 1e-12 {
            self.normalize()
        } else {
            Self::UNIT_Z
        }
    }

    pub fn abs(self) -> Self {
        Self::new(self.x.abs(), self.y.abs(), self.z.abs())
    }

    pub(crate) fn lerp(self, other: Self, t: f32) -> Self {
        self * (1.0 - t) + other * t
    }

    /// As a point.
    pub fn transform(self, matrix: &Matrix4x4) -> Self {
        let [.., [x, y, z, _]] = matrix.0;
        self.transform_normal(matrix) + Self::new(x, y, z)
    }

    /// As a direction: without the translation.
    pub fn transform_normal(self, matrix: &Matrix4x4) -> Self {
        let [a, b, c, _] = &matrix.0;
        let column = |i: usize| self.x * a[i] + self.y * b[i] + self.z * c[i];
        Self::new(column(0), column(1), column(2))
    }

    /// Turned by an angle in radians around an axis of length 1.
    pub(crate) fn rotate(self, axis: Self, angle: f32) -> Self {
        let (sin, w) = (angle * 0.5).sin_cos();
        let q = axis * sin;
        let twice = q.cross(self) * 2.0;
        self + twice * w + q.cross(twice)
    }
}

impl Vector4 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const ONE: Self = Self::new(1.0, 1.0, 1.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// Each component between 0 and 1. NaN stays.
    pub(crate) fn clamp01(self) -> Self {
        let clamp = |v: f32| min(max(v, 0.0), 1.0);
        Self::new(clamp(self.x), clamp(self.y), clamp(self.z), clamp(self.w))
    }

    pub(crate) fn lerp(self, other: Self, t: f32) -> Self {
        self * (1.0 - t) + other * t
    }
}

impl From<[f32; 4]> for Vector4 {
    fn from([x, y, z, w]: [f32; 4]) -> Self {
        Self::new(x, y, z, w)
    }
}

impl Matrix4x4 {
    pub const IDENTITY: Self =
        Self([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    pub fn from_translation(v: Vector3) -> Self {
        let mut matrix = Self::IDENTITY;
        matrix.0[3] = [v.x, v.y, v.z, 1.0];
        matrix
    }

    pub fn from_scale(v: Vector3) -> Self {
        Self::from_axes(Vector3::new(v.x, 0.0, 0.0), Vector3::new(0.0, v.y, 0.0), Vector3::new(0.0, 0.0, v.z))
    }

    /// What the X, Y and Z axes become.
    pub fn from_axes(x: Vector3, y: Vector3, z: Vector3) -> Self {
        Self([[x.x, x.y, x.z, 0.0], [y.x, y.y, y.z, 0.0], [z.x, z.y, z.z, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    /// Radians.
    pub fn from_rotation_x(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self([[1.0, 0.0, 0.0, 0.0], [0.0, c, s, 0.0], [0.0, -s, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    pub fn from_rotation_y(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self([[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    pub fn from_rotation_z(angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    /// Radians, around Z, then X, then Y, as the games turn nodes and models.
    pub(crate) fn from_rotation_zxy(angles: Vector3) -> Self {
        Self::from_rotation_z(angles.z) * Self::from_rotation_x(angles.x) * Self::from_rotation_y(angles.y)
    }

    pub fn translation(&self) -> Vector3 {
        let [.., [x, y, z, _]] = self.0;
        Vector3::new(x, y, z)
    }

    pub fn without_translation(mut self) -> Self {
        self.0[3] = [0.0, 0.0, 0.0, self.0[3][3]];
        self
    }

    /// None if the determinant is 0. NaN gives a matrix of NaN.
    pub fn invert(&self) -> Option<Self> {
        let [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]] = self.0;
        let kp_lo = k * p - l * o;
        let jp_ln = j * p - l * n;
        let jo_kn = j * o - k * n;
        let ip_lm = i * p - l * m;
        let io_km = i * o - k * m;
        let in_jm = i * n - j * m;
        let a11 = f * kp_lo - g * jp_ln + h * jo_kn;
        let a12 = -(e * kp_lo - g * ip_lm + h * io_km);
        let a13 = e * jp_ln - f * ip_lm + h * in_jm;
        let a14 = -(e * jo_kn - f * io_km + g * in_jm);
        let determinant = a * a11 + b * a12 + c * a13 + d * a14;
        if determinant == 0.0 {
            return None;
        }

        let gp_ho = g * p - h * o;
        let fp_hn = f * p - h * n;
        let fo_gn = f * o - g * n;
        let ep_hm = e * p - h * m;
        let eo_gm = e * o - g * m;
        let en_fm = e * n - f * m;
        let gl_hk = g * l - h * k;
        let fl_hj = f * l - h * j;
        let fk_gj = f * k - g * j;
        let el_hi = e * l - h * i;
        let ek_gi = e * k - g * i;
        let ej_fi = e * j - f * i;
        let adjugate = [
            [
                a11,
                -(b * kp_lo - c * jp_ln + d * jo_kn),
                b * gp_ho - c * fp_hn + d * fo_gn,
                -(b * gl_hk - c * fl_hj + d * fk_gj),
            ],
            [
                a12,
                a * kp_lo - c * ip_lm + d * io_km,
                -(a * gp_ho - c * ep_hm + d * eo_gm),
                a * gl_hk - c * el_hi + d * ek_gi,
            ],
            [
                a13,
                -(a * jp_ln - b * ip_lm + d * in_jm),
                a * fp_hn - b * ep_hm + d * en_fm,
                -(a * fl_hj - b * el_hi + d * ej_fi),
            ],
            [
                a14,
                a * jo_kn - b * io_km + c * in_jm,
                -(a * fo_gn - b * eo_gm + c * en_fm),
                a * fk_gj - b * ek_gi + c * ej_fi,
            ],
        ];
        let factor = 1.0 / determinant;
        Some(Self(adjugate.map(|row| row.map(|v| v * factor))))
    }
}

impl Default for Matrix4x4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mul for Matrix4x4 {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let [a, b, c, d] = &other.0;
        Self(self.0.map(|[x, y, z, w]| std::array::from_fn(|i| x * a[i] + y * b[i] + z * c[i] + w * d[i])))
    }
}

impl Add for Vector2 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl AddAssign for Vector2 {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Mul<f32> for Vector2 {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }
}

impl Add for Vector3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl AddAssign for Vector3 {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Vector3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Neg for Vector3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Mul for Vector3 {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::new(self.x * other.x, self.y * other.y, self.z * other.z)
    }
}

impl Mul<f32> for Vector3 {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

impl Div<f32> for Vector3 {
    type Output = Self;

    fn div(self, divisor: f32) -> Self {
        Self::new(self.x / divisor, self.y / divisor, self.z / divisor)
    }
}

impl Add for Vector4 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z, self.w + other.w)
    }
}

impl Mul for Vector4 {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::new(self.x * other.x, self.y * other.y, self.z * other.z, self.w * other.w)
    }
}

impl Mul<f32> for Vector4 {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor, self.w * factor)
    }
}
