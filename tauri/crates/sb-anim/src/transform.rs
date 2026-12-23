//! The local transform of a bone.

use sb_havok::Record;
use sb_io::{Error, Matrix4x4, Quaternion, Vector3};

/// A bone's transform relative to its parent: hkQsTransform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QsTransform {
    pub translation: Vector3,
    pub rotation: Quaternion,
    pub scale: Vector3,
}

impl QsTransform {
    /// At the origin, without rotation, at a scale of 1.
    pub const IDENTITY: Self = Self { translation: Vector3::ZERO, rotation: Quaternion::IDENTITY, scale: Vector3::ONE };

    /// Blends every component on its own, from `a` at 0 to `b` at 1. The rotation isn't normalized.
    pub fn lerp(weight: f32, a: &Self, b: &Self) -> Self {
        let rest = 1.0 - weight;
        Self {
            translation: a.translation * rest + b.translation * weight,
            rotation: a.rotation * rest + b.rotation * weight,
            scale: a.scale * rest + b.scale * weight,
        }
    }

    /// The rotation, normalized, then the translation, without the scale.
    pub fn matrix(&self) -> Matrix4x4 {
        Matrix4x4::from_quaternion(self.rotation.normalize()) * Matrix4x4::from_translation(self.translation)
    }

    /// The scale alone.
    pub fn scale_matrix(&self) -> Matrix4x4 {
        Matrix4x4::from_scale(self.scale)
    }

    /// The values of an hkQsTransform. The fourth components of its vectors mean nothing.
    pub(crate) fn from_record(record: &Record) -> Self {
        let translation = record.vector4("translation").unwrap_or_default();
        let scale = record.vector4("scale").unwrap_or_default();
        Self {
            translation: translation.xyz(),
            rotation: record.quaternion("rotation").unwrap_or_default(),
            scale: scale.xyz(),
        }
    }

    /// Sets the values of an hkQsTransform, with the fourth components the game's own clips have.
    pub(crate) fn to_record(self, record: &mut Record) -> Result<(), Error> {
        record.set("translation", self.translation.extend(1.0))?;
        record.set("rotation", self.rotation)?;
        record.set("scale", self.scale.extend(0.0))
    }
}

/// Keeps a track's rotations in one hemisphere, so that neighbouring keys blend the short way.
pub(crate) fn same_hemisphere(q: Quaternion, previous: &mut Option<Quaternion>) -> Quaternion {
    let turn = previous.is_some_and(|previous| q.dot(previous) < 0.0);
    *previous.insert(if turn { -q } else { q })
}

/// A quaternion from three components and the one that was left out.
pub(crate) fn insert([a, b, c]: [f32; 3], at: usize, value: f32) -> Quaternion {
    match at {
        0 => Quaternion::new(value, a, b, c),
        1 => Quaternion::new(a, value, b, c),
        2 => Quaternion::new(a, b, value, c),
        _ => Quaternion::new(a, b, c, value),
    }
}
