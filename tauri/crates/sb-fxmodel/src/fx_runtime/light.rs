use super::read::Values;
use super::value::{scalar, vector4};
use super::{FxHost, FxParticleOutput, FxValue};
use crate::numerics::{max, transform_normal};
use sb_io::Vector3;

/// A light at each particle. Its colour's alpha is a part of its intensity.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FxLightDef {
    /// Whether it shines along the node's Z axis, rather than in all directions.
    pub is_spot: bool,
    pub diffuse: Option<FxValue>,
    pub diffuse_multiplier: Option<FxValue>,
    /// Of a point light.
    pub radius: Option<FxValue>,
    /// How far a spot light reaches, and its radii there.
    pub far: Option<FxValue>,
    pub radius_x: Option<FxValue>,
    pub radius_y: Option<FxValue>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxLightInstance {
    pub position: Vector3,
    pub color: Vector3,
    pub intensity: f32,
    pub range: f32,
    /// None for a point light.
    pub spot: Option<FxSpotCone>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxSpotCone {
    pub direction: Vector3,
    /// Between the middle and the edge.
    pub degrees: f32,
}

impl FxLightDef {
    pub(super) fn read(values: &Values) -> Self {
        Self {
            is_spot: values.view.action.r#type == 11000,
            diffuse: values.property("diffuseColor"),
            diffuse_multiplier: values.property("diffuseMultiplier"),
            radius: values.property("radius"),
            far: values.property("far"),
            radius_x: values.property("radiusX"),
            radius_y: values.property("radiusY"),
        }
    }

    /// None if it gives no light.
    pub fn evaluate(&self, at: &FxParticleOutput, host: &dyn FxHost) -> Option<FxLightInstance> {
        let context = &at.context(host);
        let diffuse = vector4(&self.diffuse, context);
        let intensity = scalar(&self.diffuse_multiplier, context, 1.0) * diffuse.w * at.node.fade_alpha();
        let color = Vector3::new(max(diffuse.x, 0.0), max(diffuse.y, 0.0), max(diffuse.z, 0.0));
        let gives_light = intensity > 0.0 && color != Vector3::ZERO;
        if !gives_light {
            return None;
        }

        let mut light = FxLightInstance { position: at.position, color, intensity, range: 0.0, spot: None };
        if self.is_spot {
            light.range = max(scalar(&self.far, context, 50.0), 0.01);
            let radius = max(scalar(&self.radius_x, context, 50.0), scalar(&self.radius_y, context, 50.0));
            let angle = radius.atan2(light.range) * 180.0 / std::f32::consts::PI;
            light.spot = Some(FxSpotCone {
                direction: transform_normal(Vector3::UNIT_Z, at.node.world()).normalize(),
                degrees: angle.clamp(1.0, 89.0),
            });
        } else {
            light.range = max(scalar(&self.radius, context, 10.0), 0.01);
        }
        Some(light)
    }
}
