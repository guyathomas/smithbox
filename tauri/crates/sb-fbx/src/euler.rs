//! FBX's rotations: Euler angles in degrees.

use crate::numerics::{distance_squared, multiply, normalize};
use sb_io::{Quaternion, Vector3};

const DEGREES: f64 = 180.0 / std::f64::consts::PI;

/// The angles of a rotation that is applied about X first, then Y, then Z. Y is from -90 to 90.
pub fn to_degrees(rotation: Quaternion) -> Vector3 {
    let q = normalize(rotation);
    let (x, y, z, w) = (f64::from(q.x), f64::from(q.y), f64::from(q.z), f64::from(q.w));

    // The rotation's matrix for column vectors
    let r01 = 2.0 * (x * y - z * w);
    let r02 = 2.0 * (x * z + y * w);
    let r11 = 1.0 - 2.0 * (x * x + z * z);
    let r12 = 2.0 * (y * z - x * w);
    let r20 = 2.0 * (x * z - y * w);
    let r21 = 2.0 * (y * z + x * w);
    let r22 = 1.0 - 2.0 * (x * x + y * y);

    // Y and Z are taken from the rotation with X undone, so that they make up for X where it comes from tiny numbers
    // (Mike Day's method)
    let angle_x = r21.atan2(r22);
    let (sin, cos) = angle_x.sin_cos();
    let angle_y = (-r20).atan2(sin * r21 + cos * r22);
    let angle_z = (sin * r02 - cos * r01).atan2(cos * r11 - sin * r12);

    let degrees = |angle: f64| (angle * DEGREES) as f32;
    Vector3::new(degrees(angle_x), degrees(angle_y), degrees(angle_z))
}

/// The angles of a rotation that are closest to those of the frame before. Curves then don't jump by whole turns,
/// which other programs would play as a spin between two frames.
pub fn to_degrees_near(rotation: Quaternion, previous: Vector3) -> Vector3 {
    let near = |v: Vector3| {
        let near = |v: f32, to: f32| v + 360.0 * ((to - v) / 360.0).round_ties_even();
        Vector3::new(near(v.x, previous.x), near(v.y, previous.y), near(v.z, previous.z))
    };
    let angles = to_degrees(rotation);
    let same_rotation = near(Vector3::new(angles.x + 180.0, 180.0 - angles.y, angles.z + 180.0));
    let angles = near(angles);
    if distance_squared(angles, previous) <= distance_squared(same_rotation, previous) {
        angles
    } else {
        same_rotation
    }
}

/// The rotation of angles in one of FBX's `RotationOrder`s: 0 is XYZ, 1 XZY, 2 YZX, 3 YXZ, 4 ZXY and 5 ZYX, where the
/// first axis is applied first. Others, such as 6 (spheric), are read as XYZ.
pub fn from_degrees(degrees: Vector3, order: i32) -> Quaternion {
    let half_angle = |degrees: f32| ((f64::from(degrees) / DEGREES) as f32 * 0.5).sin_cos();
    let ((sin_x, cos_x), (sin_y, cos_y), (sin_z, cos_z)) =
        (half_angle(degrees.x), half_angle(degrees.y), half_angle(degrees.z));
    // The products with 0 matter for NaN and the sign of 0
    let x = Quaternion::new(sin_x, 0.0 * sin_x, 0.0 * sin_x, cos_x);
    let y = Quaternion::new(0.0 * sin_y, sin_y, 0.0 * sin_y, cos_y);
    let z = Quaternion::new(0.0 * sin_z, 0.0 * sin_z, sin_z, cos_z);
    let [last, middle, first] = match order {
        1 => [y, z, x],
        2 => [x, z, y],
        3 => [z, x, y],
        4 => [y, x, z],
        5 => [x, y, z],
        _ => [z, y, x],
    };
    normalize(multiply(multiply(last, middle), first))
}
