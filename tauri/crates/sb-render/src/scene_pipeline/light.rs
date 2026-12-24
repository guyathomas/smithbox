use sb_io::{Vector3, Vector4};

use super::LightRecord;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LightKind {
    /// Parallel, from nowhere, as the sun
    Directional = 0,
    /// In every direction
    #[default]
    Point = 1,
    /// In a cone
    Spot = 2,
}

/// A light of a view, in the world, besides the sun
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneLight {
    pub kind: LightKind,
    pub is_enabled: bool,
    pub position: Vector3,
    /// The direction it travels in. Not for a point.
    pub direction: Vector3,
    pub color: Vector3,
    /// The sun has 1
    pub intensity: f32,
    /// How far away it has faded to nothing. At 0 it never does.
    pub range: f32,
    /// It fades from the light to its range, as lights in the games do, not with the square of the distance
    pub fade_across_range: bool,
    /// With `fade_across_range`: how far away it still has its full strength
    pub full_strength_range: f32,
    /// With `fade_across_range`: it fades in a straight line
    pub linear_fade: bool,
    /// In degrees from the middle of the cone: up to where it has its full strength, and from where on there is nothing
    pub inner_cone_angle: f32,
    pub outer_cone_angle: f32,
}

impl Default for SceneLight {
    fn default() -> Self {
        Self {
            kind: LightKind::Point,
            is_enabled: true,
            position: Vector3::ZERO,
            direction: -Vector3::UNIT_Y,
            color: Vector3::ONE,
            intensity: 1.0,
            range: 20.0,
            fade_across_range: false,
            full_strength_range: 0.0,
            linear_fade: false,
            inner_cone_angle: 20.0,
            outer_cone_angle: 35.0,
        }
    }
}

impl SceneLight {
    /// The least there is between the two angles of a cone, in degrees
    pub(crate) const MIN_CONE_SEPARATION: f32 = 0.5;

    pub fn record(&self) -> LightRecord {
        let direction =
            if self.direction.length_squared() > 1e-10 { self.direction.normalize() } else { -Vector3::UNIT_Y };
        let inner = self.inner_cone_angle.clamp(0.0, 89.0);
        let outer = self.outer_cone_angle.clamp(inner + Self::MIN_CONE_SEPARATION, 90.0);
        let cosine = |degrees: f32| (degrees * (std::f32::consts::PI / 180.0)).cos();
        let range = self.range.max(0.0);
        let fade = match (self.fade_across_range, self.linear_fade) {
            (false, _) => 0.0,
            (true, false) => 1.0,
            (true, true) => 2.0,
        };
        LightRecord {
            position_range: self.position.extend(range),
            direction_type: direction.extend(self.kind as u32 as f32),
            color_intensity: self.color.extend(self.intensity.max(0.0)),
            spot: Vector4::new(cosine(inner), cosine(outer), fade, self.full_strength_range.clamp(0.0, range)),
        }
    }
}
