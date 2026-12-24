//! The keys of a camera, and the motion they make.

use std::f32::consts::PI;

use sb_anim::ClipFormat;
use sb_anim::QsTransform;
use sb_io::Vector3;

use super::rotation::{unwrap, Axes};

/// How the keys of a camera make its motion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CameraMode {
    /// The keys do nothing: it moves as in the game.
    #[default]
    Vanilla,
    /// The keys are added to how it moves in the game.
    Offset,
    /// The keys are the motion.
    Keyed,
}

/// How a key goes over into the next one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Interpolation {
    /// Along a curve through the keys around it.
    #[default]
    Smooth,
    Linear,
    /// Not at all: the next key is a hard cut.
    Hold,
}

/// Where a camera is, or how far from where it is in the game.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KeyValues {
    /// In the space of the cut.
    pub position: Vector3,
    /// In degrees: X is the pitch with up positive, Y the yaw and Z the roll. See [`Axes`].
    pub rotation: Vector3,
    /// In degrees.
    pub fov: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraKey {
    pub frame: i32,
    pub values: KeyValues,
    pub interpolation: Interpolation,
}

/// A camera at one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    /// Of its only bone.
    pub bone: QsTransform,
    /// In radians.
    pub fov: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CameraKeys {
    pub mode: CameraMode,
    /// What a save writes the clip as.
    pub format: ClipFormat,
    keys: Vec<CameraKey>,
}

impl KeyValues {
    fn lerp(self, other: Self, amount: f32) -> Self {
        Self {
            position: self.position.lerp(other.position, amount),
            rotation: self.rotation.lerp(other.rotation, amount),
            fov: self.fov + (other.fov - self.fov) * amount,
        }
    }

    /// With all numbers of four of them, one after another.
    fn zip(of: [Self; 4], curve: impl Fn([f32; 4]) -> f32) -> Self {
        let number = |get: fn(&Self) -> f32| curve(of.each_ref().map(get));
        Self {
            position: Vector3::new(number(|k| k.position.x), number(|k| k.position.y), number(|k| k.position.z)),
            rotation: Vector3::new(number(|k| k.rotation.x), number(|k| k.rotation.y), number(|k| k.rotation.z)),
            fov: number(|k| k.fov),
        }
    }
}

impl CameraKeys {
    pub fn new(mode: CameraMode, format: ClipFormat, keys: Vec<CameraKey>) -> Self {
        let mut new = Self { mode, format, keys: Vec::new() };
        new.set_keys(keys);
        new
    }

    /// In the order of their frames, one for each.
    pub fn keys(&self) -> &[CameraKey] {
        &self.keys
    }

    /// Of several keys at one frame the last one counts.
    pub fn set_keys(&mut self, mut keys: Vec<CameraKey>) {
        keys.sort_by_key(|key| key.frame);
        let mut sorted: Vec<CameraKey> = Vec::with_capacity(keys.len());
        for key in keys {
            match sorted.last_mut().filter(|last| last.frame == key.frame) {
                Some(last) => *last = key,
                None => sorted.push(key),
            }
        }
        self.keys = sorted;
    }

    /// Whether it has keys or a mode. One without either needs no entry in a file.
    pub fn is_used(&self) -> bool {
        self.applies() || !self.keys.is_empty()
    }

    /// Whether the camera moves otherwise than in the game.
    pub fn applies(&self) -> bool {
        self.mode != CameraMode::Vanilla
    }

    /// The camera at a frame. `base` is where it is in the game.
    pub fn evaluate(&self, frame: f32, base: CameraPose, axes: &Axes) -> CameraPose {
        let values = self.at(frame);
        match self.mode {
            CameraMode::Offset => {
                let turn = axes.from_local_angles(values.rotation);
                let bone = QsTransform {
                    translation: base.bone.translation + values.position,
                    rotation: (base.bone.rotation.normalize() * turn).normalize(),
                    scale: base.bone.scale,
                };
                CameraPose { bone, fov: base.fov + values.fov * PI / 180.0 }
            }
            CameraMode::Keyed if !self.keys.is_empty() => {
                let scale = if base.bone.scale == Vector3::ZERO { Vector3::ONE } else { base.bone.scale };
                let rotation = axes.from_angles(values.rotation);
                let bone = QsTransform { translation: values.position, rotation, scale };
                CameraPose { bone, fov: values.fov * PI / 180.0 }
            }
            _ => base,
        }
    }

    /// The values at a frame. They are 0 without keys.
    pub fn at(&self, frame: f32) -> KeyValues {
        let keys = &self.keys;
        let next = keys.partition_point(|key| key.frame as f32 <= frame);
        let (Some(first), Some(last)) = (keys.first(), keys.last()) else { return KeyValues::default() };
        if next == 0 {
            return first.values;
        }
        let (Some(a), Some(b)) = (keys.get(next - 1), keys.get(next)) else { return last.values };
        let span = (b.frame - a.frame) as f32;
        let amount = (frame - a.frame as f32) / span;
        match a.interpolation {
            Interpolation::Hold => a.values,
            Interpolation::Linear => a.values.lerp(b.values, amount),
            Interpolation::Smooth => {
                // Catmull-Rom, with tangents by the time between the keys
                let before = if next > 1 { &keys[next - 2] } else { a };
                let after = keys.get(next + 1).unwrap_or(b);
                let (span_a, span_b) = ((b.frame - before.frame) as f32, (after.frame - a.frame) as f32);
                KeyValues::zip([before.values, a.values, b.values, after.values], |[p0, p1, p2, p3]| {
                    hermite(p1, p2, (p2 - p0) / span_a * span, (p3 - p1) / span_b * span, amount)
                })
            }
        }
    }

    /// The key that puts the camera there, in the mode it is in. The angles are those nearest to the ones of `near`, so that
    /// the camera doesn't turn the long way.
    pub fn key_for(
        &self,
        frame: i32,
        pose: CameraPose,
        base: CameraPose,
        near: Option<&CameraKey>,
        axes: &Axes,
    ) -> CameraKey {
        let mut values = match self.mode {
            CameraMode::Offset => {
                let turn = base.bone.rotation.normalize().conjugate() * pose.bone.rotation.normalize();
                KeyValues {
                    position: pose.bone.translation - base.bone.translation,
                    rotation: axes.to_local_angles(turn.normalize()),
                    fov: (pose.fov - base.fov) * 180.0 / PI,
                }
            }
            _ => KeyValues {
                position: pose.bone.translation,
                rotation: axes.to_angles(pose.bone.rotation),
                fov: pose.fov * 180.0 / PI,
            },
        };
        if let Some(near) = near {
            values.rotation.y = unwrap(values.rotation.y, near.values.rotation.y);
            values.rotation.z = unwrap(values.rotation.z, near.values.rotation.z);
        }
        CameraKey { frame, values, interpolation: Interpolation::Smooth }
    }

    /// The key closest to a frame, for [`key_for`](Self::key_for).
    pub fn nearest(&self, frame: i32) -> Option<&CameraKey> {
        self.keys.iter().min_by_key(|key| key.frame.abs_diff(frame))
    }
}

fn hermite(p0: f32, p1: f32, m0: f32, m1: f32, u: f32) -> f32 {
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * p0 + (u3 - 2.0 * u2 + u) * m0 + (-2.0 * u3 + 3.0 * u2) * p1 + (u3 - u2) * m1
}
