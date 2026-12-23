use super::{FxAxisSpeed, FxEvalContext, FxValue};
use crate::numerics::{Vector3, Vector4};
use sb_fx::fxr3::{FxrAction, FxrActionView, FxrValueKind};

/// The values of an FXR action that has a layout, by name. One that is missing or has another type is the default.
pub(super) struct Values<'a> {
    pub view: FxrActionView<'a, &'a FxrAction>,
}

impl Values<'_> {
    /// None if the action doesn't have such a property.
    pub fn property(&self, name: &str) -> Option<FxValue> {
        FxValue::read(&self.view, name)
    }

    /// Of a property, the value at time 0.
    pub fn int(&self, name: &str, default: i32) -> i32 {
        match self.view.kind_of(name) {
            FxrValueKind::Property => match self.property(name) {
                Some(value) => value.scalar(&FxEvalContext::default()).round_ties_even() as i32,
                None => default,
            },
            _ => self.field(name).first().map_or(default, |&value| value as i32),
        }
    }

    pub fn bool(&self, name: &str, default: bool) -> bool {
        self.int(name, default.into()) != 0
    }

    /// Only of a field.
    pub fn float(&self, name: &str, default: f32) -> f32 {
        self.field(name).first().map_or(default, |&value| value as f32)
    }

    pub fn vector3(&self, name: &str) -> Vector3 {
        match self.field(name)[..] {
            [x, y, z, ..] => Vector3::new(x as f32, y as f32, z as f32),
            _ => Vector3::ZERO,
        }
    }

    pub fn vector4(&self, name: &str, default: Vector4) -> Vector4 {
        match self.field(name)[..] {
            [x, y, z, w, ..] => Vector4::new(x as f32, y as f32, z as f32, w as f32),
            _ => default,
        }
    }

    /// The angular speeds around the three axes.
    pub fn angular_speed(&self) -> [FxAxisSpeed; 3] {
        ["X", "Y", "Z"].map(|axis| FxAxisSpeed {
            speed: self.property(&format!("angularSpeed{axis}")),
            multiplier: self.property(&format!("angularSpeedMultiplier{axis}")),
        })
    }

    fn field(&self, name: &str) -> Vec<f64> {
        self.view.get_value(name).unwrap_or_default()
    }
}
