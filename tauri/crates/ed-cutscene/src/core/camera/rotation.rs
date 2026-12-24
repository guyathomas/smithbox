//! The rotation of a camera's bone as pitch, yaw and roll.

use std::f32::consts::PI;

use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_settings::Settings;

/// An axis of a bone. The numbers are those of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    PositiveX,
    NegativeX,
    PositiveY,
    NegativeY,
    PositiveZ,
    NegativeZ,
}

impl Axis {
    pub fn from_number(number: i32) -> Self {
        match number {
            0 => Self::PositiveX,
            1 => Self::NegativeX,
            2 => Self::PositiveY,
            3 => Self::NegativeY,
            4 => Self::PositiveZ,
            _ => Self::NegativeZ,
        }
    }

    fn vector(self) -> Vector3 {
        match self {
            Self::PositiveX => Vector3::UNIT_X,
            Self::NegativeX => -Vector3::UNIT_X,
            Self::PositiveY => Vector3::UNIT_Y,
            Self::NegativeY => -Vector3::UNIT_Y,
            Self::PositiveZ => Vector3::UNIT_Z,
            Self::NegativeZ => -Vector3::UNIT_Z,
        }
    }
}

/// Which axes of its bone a camera looks along and has above it. The files don't tell, so it is a setting. In the games it is
/// -Y and +Z.
///
/// Angles are in degrees. The yaw turns about the cut's up (+Y) from +Z towards +X, the pitch is the angle above the horizon,
/// and the roll turns the camera about its view. Local angles are the same, against the camera's own axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    pub forward: Vector3,
    pub up: Vector3,
}

impl Default for Axes {
    fn default() -> Self {
        Self::new(Axis::NegativeY, Axis::PositiveZ)
    }
}

/// Three directions at right angles to each other.
#[derive(Clone, Copy)]
struct Frame {
    right: Vector3,
    up: Vector3,
    forward: Vector3,
}

const WORLD: Frame = Frame { right: Vector3::UNIT_X, up: Vector3::UNIT_Y, forward: Vector3::UNIT_Z };

impl Axes {
    pub fn new(forward: Axis, up: Axis) -> Self {
        Self { forward: forward.vector(), up: up.vector() }
    }

    pub fn from_settings(settings: &Settings) -> Self {
        let settings = &settings.cutscene_editor;
        Self::new(
            Axis::from_number(settings.CutsceneEditor_Camera_Forward_Axis),
            Axis::from_number(settings.CutsceneEditor_Camera_Up_Axis),
        )
    }

    pub fn from_angles(&self, degrees: Vector3) -> Quaternion {
        self.rotation_in(degrees, &WORLD)
    }

    pub fn to_angles(&self, rotation: Quaternion) -> Vector3 {
        self.angles_in(rotation, &WORLD)
    }

    pub fn from_local_angles(&self, degrees: Vector3) -> Quaternion {
        self.rotation_in(degrees, &Frame::new(self.forward, self.up))
    }

    pub fn to_local_angles(&self, turn: Quaternion) -> Vector3 {
        self.angles_in(turn, &Frame::new(self.forward, self.up))
    }

    /// The rotation with which the camera looks along `forward` with `up` above it.
    pub fn from_view(&self, forward: Vector3, up: Vector3) -> Quaternion {
        let (from, to) = (Frame::new(self.forward, self.up), Frame::new(forward, up));
        let axis = |get: fn(&Vector3) -> f32| {
            let row = to.forward * get(&from.forward) + to.up * get(&from.up) + to.right * get(&from.right);
            row.extend(0.0)
        };
        let rows = [axis(|v| v.x), axis(|v| v.y), axis(|v| v.z), sb_io::Vector4::UNIT_W];
        Quaternion::from_rotation_matrix(&Matrix4x4::from_rows(rows)).normalize()
    }

    fn rotation_in(&self, degrees: Vector3, frame: &Frame) -> Quaternion {
        let Vector3 { x: pitch, y: yaw, z: roll } = degrees * (PI / 180.0);
        let forward = frame.right * (yaw.sin() * pitch.cos())
            + frame.up * pitch.sin()
            + frame.forward * (yaw.cos() * pitch.cos());
        let forward = forward.normalize();
        let level = frame.level_up(forward, yaw);
        self.from_view(forward, level * roll.cos() + forward.cross(level) * roll.sin())
    }

    fn angles_in(&self, rotation: Quaternion, frame: &Frame) -> Vector3 {
        let rotation = rotation.normalize();
        let forward = self.forward.rotate(rotation).normalize();
        let up = self.up.rotate(rotation).normalize();
        let pitch = forward.dot(frame.up).clamp(-1.0, 1.0).asin();
        let yaw = forward.dot(frame.right).atan2(forward.dot(frame.forward));
        let level = frame.level_up(forward, yaw);
        let roll = forward.cross(level).dot(up).atan2(level.dot(up));
        Vector3::new(pitch, yaw, roll) * (180.0 / PI)
    }
}

impl Frame {
    /// `up` needn't be at a right angle to `forward`.
    fn new(forward: Vector3, up: Vector3) -> Self {
        let forward = forward.normalize();
        let mut up = (up - forward * up.dot(forward)).normalize();
        if !(up.x + up.y + up.z).is_finite() {
            up = if forward.y.abs() < 0.9 { Vector3::UNIT_Y } else { Vector3::UNIT_Z };
        }
        Self { right: up.cross(forward), up, forward }
    }

    /// What is above a view without roll. When it goes straight up or down that is what the yaw says.
    fn level_up(&self, view: Vector3, yaw: f32) -> Vector3 {
        let slope = view.dot(self.up);
        let up = self.up - view * slope;
        if up.length_squared() < 1e-8 {
            let side = if slope > 0.0 {
                1.0
            } else if slope < 0.0 {
                -1.0
            } else {
                0.0
            };
            return (-self.forward * yaw.cos() * side).normalize();
        }
        up.normalize()
    }
}

/// The same angle in degrees, by whole turns as near as it gets to another.
pub fn unwrap(angle: f32, near: f32) -> f32 {
    let distance = angle - near;
    if distance.abs() <= 180.0 || !distance.is_finite() {
        return angle;
    }
    let turns = ((distance.abs() - 180.0) / 360.0).ceil();
    angle - turns.copysign(distance) * 360.0
}
