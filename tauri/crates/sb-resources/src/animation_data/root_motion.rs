//! How far a clip moves the whole character.

use sb_io::numerics::Matrix4x4;
use sb_io::{Vector3, Vector4};

/// The root motion of a clip (hkaDefaultAnimatedReferenceFrame): how far the game moves the whole character over the
/// clip, apart from what its bones do. It is in the model space of the skeleton.
#[derive(Debug, Clone, PartialEq)]
pub struct RootMotion {
    samples: Vec<Vector4>,
    duration: f32,
    up: Vector3,
}

impl RootMotion {
    /// The samples are spread evenly over the duration, the first at its start and the last at its end. X, Y and Z say
    /// where the root is, and W how far it has turned about `up` in radians, adding up rather than wrapping.
    pub fn new(samples: Vec<Vector4>, duration: f32, up: Vector3) -> Self {
        let up = if up.length_squared() > 1e-8 { up.normalize() } else { Vector3::UNIT_Y };
        Self { samples, duration, up }
    }

    /// The axis the root turns about.
    pub fn up(&self) -> Vector3 {
        self.up
    }

    /// The samples as they are stored.
    pub fn samples(&self) -> &[Vector4] {
        &self.samples
    }

    /// The sample at a time in seconds within the clip.
    pub fn sample_raw(&self, time: f32) -> Vector4 {
        let Some(last) = self.samples.len().checked_sub(1) else { return Vector4::ZERO };
        let position =
            if last > 0 && self.duration > 0.0 { (time / self.duration).clamp(0.0, 1.0) * last as f32 } else { 0.0 };
        let first = (position as usize).min(last);
        let second = (first + 1).min(last);
        self.samples[first].lerp(self.samples[second], position - first as f32)
    }

    /// Where the root is at each sample, for drawing the path it takes.
    pub fn path(&self, scale: RootMotionScale) -> impl ExactSizeIterator<Item = Vector3> + '_ {
        self.samples.iter().map(move |sample| scale.translation(sample.xyz(), self.up))
    }

    /// How far the root has moved and turned since the start of the clip, at a time in seconds within it.
    pub fn sample(&self, time: f32, scale: RootMotionScale) -> Matrix4x4 {
        if self.samples.is_empty() {
            return Matrix4x4::IDENTITY;
        }
        let sample = self.sample_raw(time);
        Matrix4x4::from_axis_angle(self.up, sample.w * scale.turn)
            * Matrix4x4::from_translation(scale.translation(sample.xyz(), self.up))
    }
}

/// How much of a clip's root motion is applied, to preview how a change of speed would look. 1 is as the clip has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RootMotionScale {
    pub ground: f32,
    pub up: f32,
    pub turn: f32,
}

impl RootMotionScale {
    pub const ONE: Self = Self { ground: 1.0, up: 1.0, turn: 1.0 };

    pub fn is_one(&self) -> bool {
        *self == Self::ONE
    }

    /// `up` has to be normalized.
    pub fn translation(&self, translation: Vector3, up: Vector3) -> Vector3 {
        if self.ground == 1.0 && self.up == 1.0 {
            return translation;
        }
        let vertical = up * translation.dot(up);
        (translation - vertical) * self.ground + vertical * self.up
    }
}

impl Default for RootMotionScale {
    fn default() -> Self {
        Self::ONE
    }
}
