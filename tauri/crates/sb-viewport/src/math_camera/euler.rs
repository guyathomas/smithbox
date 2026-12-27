//! Euler angles, in radians: turned about X, then Z, then Y. C#: `Transform`, `EulerUtils` and
//! `MathUtils.LookRotation`.
//!
//! C# calculates this in two ways. The camera and the grids use the first two functions, map objects the ones with
//! `xzy`. They mean the same rotation, but round differently, and choose other angles where X and Y turn about the same
//! axis.

use std::f32::consts::PI;

use sb_io::{Matrix4x4, Quaternion, Vector3, Vector4};

/// `Utils.Deg2Rad`
const DEG_TO_RAD: f32 = PI / 180.0;

/// `Transform.EulerToQuaternion`
pub fn euler_to_quaternion(euler: Vector3) -> Quaternion {
    Quaternion::from_axis_angle(Vector3::UNIT_Y, euler.y)
        * Quaternion::from_axis_angle(Vector3::UNIT_Z, euler.z)
        * Quaternion::from_axis_angle(Vector3::UNIT_X, euler.x)
}

/// The other way around: `EulerUtils.quaternion2Euler` with the order `yzx`.
pub fn quaternion_to_euler(q: Quaternion) -> Vector3 {
    let test = q.w * q.z + q.x * q.y;
    let unit = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
    let atan2 = |y: f32, x: f32| f64::from(y).atan2(f64::from(x)) as f32;

    // Z is 90 or -90 degrees, where X and Y turn about the same axis
    let euler = if test > 0.4995 * unit {
        Vector3::new(0.0, 2.0 * atan2(q.y, q.z), 90.0 * DEG_TO_RAD)
    } else if test < -0.4995 * unit {
        Vector3::new(0.0, -2.0 * atan2(q.y, q.z), -90.0 * DEG_TO_RAD)
    } else {
        let (xx, yy, zz, ww) = (q.x * q.x, q.y * q.y, q.z * q.z, q.w * q.w);
        Vector3::new(
            atan2(-2.0 * (q.y * q.z - q.w * q.x), ww - xx + yy - zz),
            atan2(-2.0 * (q.x * q.z - q.w * q.y), ww + xx - yy - zz),
            f64::from(2.0 * (q.x * q.y + q.w * q.z)).asin() as f32,
        )
    };
    wrap(euler)
}

/// `Transform.EulerToQuaternionXZY`
pub fn euler_xzy_to_quaternion(euler: Vector3) -> Quaternion {
    let (sx, cx) = (euler.x.sin(), euler.x.cos());
    let (sy, cy) = (euler.y.sin(), euler.y.cos());
    let (sz, cz) = (euler.z.sin(), euler.z.cos());
    Quaternion::from_rotation_matrix(&axes(
        Vector3::new(cz * cy, sz, -cz * sy),
        Vector3::new((sx * sy) - (sz * cx * cy), cx * cz, (cx * sz * sy) + (cy * sx)),
        Vector3::new((cy * sx * sz) + (cx * sy), -cz * sx, (cx * cy) - (sx * sz * sy)),
    ))
}

/// The other way around: `EulerUtils.MatrixToEulerXZY`. The matrix may only turn.
pub fn matrix_to_euler_xzy(m: &Matrix4x4) -> Vector3 {
    let z = (-(-m.m12).clamp(-1.0, 1.0)).asin();
    let (x, y) = if f64::from(m.m12.abs()) < 0.9999999 {
        ((-m.m32).atan2(m.m22), (-m.m13).atan2(m.m11))
    } else {
        (m.m23.atan2(m.m33), 0.0)
    };
    wrap(Vector3::new(x, y, z))
}

/// `MathUtils.LookRotation`: Z looks along `forward`, and Y is as close to `up` as it can be.
pub fn look_rotation(forward: Vector3, up: Vector3) -> Quaternion {
    let forward = forward.normalize();
    let right = up.normalize().cross(forward).normalize();
    Quaternion::from_rotation_matrix(&axes(right, forward.cross(right), forward))
}

/// The rotation that moves X, Y and Z onto these.
pub(super) fn axes(x: Vector3, y: Vector3, z: Vector3) -> Matrix4x4 {
    Matrix4x4::from_rows([x.extend(0.0), y.extend(0.0), z.extend(0.0), Vector4::UNIT_W])
}

/// Angles over -180 degrees. The `atan2` of macOS gives half a turn a last bit short of it.
fn wrap(euler: Vector3) -> Vector3 {
    let wrap = |angle: f32| if angle.next_down() <= -180.0 * DEG_TO_RAD { angle + 360.0 * DEG_TO_RAD } else { angle };
    Vector3::new(wrap(euler.x), wrap(euler.y), wrap(euler.z))
}
