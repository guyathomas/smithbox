//! The local transform of a bone.

use crate::math;
use sb_havok::Record;
use sb_io::{Error, Quaternion, Vector3, Vector4};

/// A bone's transform relative to its parent: hkQsTransform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QsTransform {
    pub translation: Vector3,
    pub rotation: Quaternion,
    pub scale: Vector3,
}

impl QsTransform {
    pub const IDENTITY: Self = Self {
        translation: Vector3::new(0.0, 0.0, 0.0),
        rotation: Quaternion { x: 0.0, y: 0.0, z: 0.0, w: 1.0 },
        scale: Vector3::new(1.0, 1.0, 1.0),
    };

    /// Blends every component on its own, from `a` at 0 to `b` at 1. The rotation isn't normalized.
    pub fn lerp(weight: f32, a: &Self, b: &Self) -> Self {
        let blend = |a: f32, b: f32| a * (1.0 - weight) + b * weight;
        let vector = |a: Vector3, b: Vector3| Vector3::new(blend(a.x, b.x), blend(a.y, b.y), blend(a.z, b.z));
        let (q, r) = (a.rotation, b.rotation);
        Self {
            translation: vector(a.translation, b.translation),
            rotation: Quaternion { x: blend(q.x, r.x), y: blend(q.y, r.y), z: blend(q.z, r.z), w: blend(q.w, r.w) },
            scale: vector(a.scale, b.scale),
        }
    }

    /// The rotation, normalized, then the translation, without the scale: rows of a matrix for row vectors, as
    /// System.Numerics.Matrix4x4 has them, so that the translation is in the last row.
    pub fn matrix(&self) -> [[f32; 4]; 4] {
        let Quaternion { x, y, z, w } = math::normalize(self.rotation);
        let rotation = [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (z * x - y * w), 0.0],
            [2.0 * (x * y - z * w), 1.0 - 2.0 * (z * z + x * x), 2.0 * (y * z + x * w), 0.0],
            [2.0 * (z * x + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (y * y + x * x), 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let Vector3 { x: tx, y: ty, z: tz } = self.translation;
        let translation = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [tx, ty, tz, 1.0]];
        // Multiplied out, zeroes included, because that decides the sign of a zero
        rotation.map(|row| {
            std::array::from_fn(|i| {
                row[0] * translation[0][i]
                    + row[1] * translation[1][i]
                    + row[2] * translation[2][i]
                    + row[3] * translation[3][i]
            })
        })
    }

    /// The scale alone, as a matrix.
    pub fn scale_matrix(&self) -> [[f32; 4]; 4] {
        let Vector3 { x, y, z } = self.scale;
        [[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, z, 0.0], [0.0, 0.0, 0.0, 1.0]]
    }

    /// The values of an hkQsTransform. The fourth components of its vectors mean nothing.
    pub(crate) fn from_record(record: &Record) -> Self {
        let translation = record.vector4("translation").unwrap_or_default();
        let scale = record.vector4("scale").unwrap_or_default();
        Self {
            translation: Vector3::new(translation.x, translation.y, translation.z),
            rotation: record.quaternion("rotation").unwrap_or_default(),
            scale: Vector3::new(scale.x, scale.y, scale.z),
        }
    }

    /// Sets the values of an hkQsTransform, with the fourth components the game's own clips have.
    pub(crate) fn to_record(self, record: &mut Record) -> Result<(), Error> {
        let (translation, scale) = (self.translation, self.scale);
        record.set("translation", Vector4::new(translation.x, translation.y, translation.z, 1.0))?;
        record.set("rotation", self.rotation)?;
        record.set("scale", Vector4::new(scale.x, scale.y, scale.z, 0.0))
    }
}
