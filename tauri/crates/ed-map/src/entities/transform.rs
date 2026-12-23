use sb_io::{Matrix4x4, Quaternion, Vector3};

const PI: f32 = std::f32::consts::PI;
/// As the C# has them: `180f / Pi` is one bit off `f32::to_degrees`.
pub(super) const DEGREES: f32 = 180.0 / PI;
pub(super) const RADIANS: f32 = PI / 180.0;

/// Where an object is, turned and scaled (`Transform`), relative to its parents unless something else is said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub position: Vector3,
    pub rotation: Quaternion,
    pub scale: Vector3,
}

impl Default for Transform {
    fn default() -> Self {
        Self { position: Vector3::ZERO, rotation: Quaternion::IDENTITY, scale: Vector3::ONE }
    }
}

impl Transform {
    /// Angles in radians, as [`euler`](Self::euler) gives them. The scale is 1.
    pub fn new(position: Vector3, euler: Vector3) -> Self {
        Self { position, rotation: from_euler(euler), scale: Vector3::ONE }
    }

    /// The angles that turn around X first, then Z, then Y, in radians. All rotations in maps are written so.
    pub fn euler(&self) -> Vector3 {
        to_euler(self.rotation)
    }

    /// The same angles, worked out as the C# does for fields with `[RotationXZY]`, such as the bones of models. The
    /// last digits can differ, and everything where Z is 90 degrees.
    pub fn euler_xzy(&self) -> Vector3 {
        to_euler_xzy(&Matrix4x4::from_quaternion(self.rotation))
    }

    pub fn matrix(&self) -> Matrix4x4 {
        Matrix4x4::from_scale(self.scale)
            * Matrix4x4::from_quaternion(self.rotation)
            * Matrix4x4::from_translation(self.position)
    }

    /// Adds positions and angles, which is not the same as one transform inside of another. The scale is 1 after it.
    pub(super) fn plus(&self, other: &Self) -> Self {
        Self::new(self.position + other.position, self.euler() + other.euler())
    }
}

pub(super) fn to_radians(degrees: f32) -> f32 {
    degrees * PI / 180.0
}

/// The rotation of [`Transform::euler`] angles.
pub fn from_euler(euler: Vector3) -> Quaternion {
    let y = Quaternion::from_axis_angle(Vector3::UNIT_Y, euler.y);
    let z = Quaternion::from_axis_angle(Vector3::UNIT_Z, euler.z);
    let x = Quaternion::from_axis_angle(Vector3::UNIT_X, euler.x);
    y * z * x
}

/// The rotation of [`Transform::euler_xzy`] angles.
pub fn from_euler_xzy(euler: Vector3) -> Quaternion {
    let (cx, cy, cz) = (euler.x.cos(), euler.y.cos(), euler.z.cos());
    let (sx, sy, sz) = (euler.x.sin(), euler.y.sin(), euler.z.sin());
    let matrix = Matrix4x4 {
        m11: cz * cy,
        m12: sz,
        m13: -cz * sy,
        m21: (sx * sy) - (sz * cx * cy),
        m22: cx * cz,
        m23: (cx * sz * sy) + (cy * sx),
        m31: (cy * sx * sz) + (cx * sy),
        m32: -cz * sx,
        m33: (cx * cy) - (sx * sz * sy),
        ..Matrix4x4::IDENTITY
    };
    Quaternion::from_rotation_matrix(&matrix)
}

/// `EulerUtils.quaternion2Euler` in its order `yzx`.
fn to_euler(q: Quaternion) -> Vector3 {
    let atan2 = |y: f32, x: f32| f64::from(y).atan2(f64::from(x)) as f32;
    let test = q.w * q.z + q.x * q.y;
    let unit = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
    let angles = if test > 0.4995 * unit {
        Vector3::new(0.0, 2.0 * atan2(q.y, q.z), 90.0 * RADIANS)
    } else if test < -0.4995 * unit {
        Vector3::new(0.0, -2.0 * atan2(q.y, q.z), -90.0 * RADIANS)
    } else {
        Vector3::new(
            atan2(-2.0 * (q.y * q.z - q.w * q.x), q.w * q.w - q.x * q.x + q.y * q.y - q.z * q.z),
            atan2(-2.0 * (q.x * q.z - q.w * q.y), q.w * q.w + q.x * q.x - q.y * q.y - q.z * q.z),
            f64::from(2.0 * (q.x * q.y + q.w * q.z)).asin() as f32,
        )
    };
    wrapped(angles)
}

/// `EulerUtils.MatrixToEulerXZY`
fn to_euler_xzy(m: &Matrix4x4) -> Vector3 {
    let z = (-(-m.m12).clamp(-1.0, 1.0)).asin();
    wrapped(if f64::from(m.m12.abs()) < 0.999_999_9 {
        Vector3::new((-m.m32).atan2(m.m22), (-m.m13).atan2(m.m11), z)
    } else {
        Vector3::new(m.m23.atan2(m.m33), 0.0, z)
    })
}

/// -180 degrees is given as 180.
fn wrapped(angles: Vector3) -> Vector3 {
    let wrap = |angle: f32| if angle <= -180.0 * RADIANS { angle + 360.0 * RADIANS } else { angle };
    Vector3::new(wrap(angles.x), wrap(angles.y), wrap(angles.z))
}
