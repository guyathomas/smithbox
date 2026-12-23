use super::billboard::vary;
use super::read::Values;
use super::value::{scalar, vector4};
use super::{FxAxisSpeed, FxEvalContext, FxHost, FxParticle, FxParticleOutput, FxValue};
use crate::numerics::{
    from_axes, from_rotation_zxy, max, min, multiply, normalize_or_z, transform_normal, translate, RADIANS,
};
use sb_io::numerics::Matrix4x4;
use sb_io::{Vector2, Vector3, Vector4};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxModelKind {
    /// An FXR's Model: drawn with the effect's colours and blend mode instead of its materials.
    #[default]
    Model,
    /// An FXR's RichModel: drawn with its materials.
    RichModel,
    /// Of an older format: also drawn with the effect's colours.
    Older,
}

/// A particle that is a model.
#[derive(Debug, Clone, PartialEq)]
pub struct FxModelDef {
    pub kind: FxModelKind,
    /// The ID of the model, 0 for none.
    pub model: i32,
    /// What the model's Z axis points along: 1 the camera's view, 2 the particle's movement, 4 to the camera around Y,
    /// 5, or 3 of a [`FxModelKind::Model`], to the camera around X. Others are north.
    pub orientation: i32,
    pub uniform_scale: bool,
    /// Each particle's size is multiplied by a number between this and 1.
    pub scale_variation: [f32; 3],
    pub size: [Option<FxValue>; 3],
    /// Degrees.
    pub rotation: [Option<FxValue>; 3],
    pub angular_speed: [FxAxisSpeed; 3],
    pub color1: Option<FxValue>,
    pub color2: Option<FxValue>,
    pub color3: Option<FxValue>,
    pub rgb_multiplier: Option<FxValue>,
    pub alpha_multiplier: Option<FxValue>,
    /// In the games where it is a property. Otherwise it is `blend_mode_value`.
    pub blend_mode: Option<FxValue>,
    pub blend_mode_value: i32,
    pub offset_u: Option<FxValue>,
    pub offset_v: Option<FxValue>,
    pub speed_u: Option<FxValue>,
    pub speed_v: Option<FxValue>,
    pub speed_multiplier_u: Option<FxValue>,
    pub speed_multiplier_v: Option<FxValue>,
    pub frame_index: Option<FxValue>,
    pub frame_index_offset: Option<FxValue>,
    pub columns: i32,
    pub total_frames: i32,
    /// The ID of the anibnd with the model's animation, 0 for none.
    pub anibnd: i32,
    pub animation: i32,
    pub loop_animation: bool,
    pub animation_speed: f32,
}

/// A model as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxModelInstance {
    pub world: Matrix4x4,
    pub color: Vector4,
    pub uv_offset: Vector2,
    pub frame: f32,
}

impl Default for FxModelDef {
    fn default() -> Self {
        Self {
            kind: FxModelKind::default(),
            model: 0,
            orientation: 2,
            uniform_scale: false,
            scale_variation: [1.0; 3],
            size: [const { None }; 3],
            rotation: [const { None }; 3],
            angular_speed: Default::default(),
            color1: None,
            color2: None,
            color3: None,
            rgb_multiplier: None,
            alpha_multiplier: None,
            blend_mode: None,
            blend_mode_value: 2,
            offset_u: None,
            offset_v: None,
            speed_u: None,
            speed_v: None,
            speed_multiplier_u: None,
            speed_multiplier_v: None,
            frame_index: None,
            frame_index_offset: None,
            columns: 1,
            total_frames: 1,
            anibnd: 0,
            animation: 0,
            loop_animation: false,
            animation_speed: 1.0,
        }
    }
}

impl FxModelDef {
    pub(super) fn read(values: &Values) -> Self {
        let scale_variation = ["scaleVariationX", "scaleVariationY", "scaleVariationZ"];
        Self {
            kind: if values.view.action.r#type == 605 { FxModelKind::Model } else { FxModelKind::RichModel },
            model: values.int("model", 0),
            orientation: values.int("orientation", 2),
            uniform_scale: values.bool("uniformScale", false),
            scale_variation: scale_variation.map(|name| values.float(name, 1.0)),
            size: ["sizeX", "sizeY", "sizeZ"].map(|name| values.property(name)),
            rotation: ["rotationX", "rotationY", "rotationZ"].map(|name| values.property(name)),
            angular_speed: values.angular_speed(),
            color1: values.property("color1"),
            color2: values.property("color2"),
            color3: values.property("color3"),
            rgb_multiplier: values.property("rgbMultiplier"),
            alpha_multiplier: values.property("alphaMultiplier"),
            blend_mode: values.property("blendMode"),
            blend_mode_value: values.int("blendMode", 2),
            offset_u: values.property("offsetU"),
            offset_v: values.property("offsetV"),
            speed_u: values.property("speedU"),
            speed_v: values.property("speedV"),
            speed_multiplier_u: values.property("speedMultiplierU"),
            speed_multiplier_v: values.property("speedMultiplierV"),
            frame_index: values.property("frameIndex"),
            frame_index_offset: values.property("frameIndexOffset"),
            columns: values.int("columns", 1).max(1),
            total_frames: values.int("totalFrames", 1).max(1),
            anibnd: values.int("anibnd", 0),
            animation: values.int("animation", 0),
            loop_animation: values.bool("loopAnimation", false),
            animation_speed: values.float("animationSpeed", 1.0),
        }
    }

    /// Whether it is drawn with the effect's colours and blend mode instead of its materials.
    pub fn is_effect_colored(&self) -> bool {
        self.kind != FxModelKind::RichModel
    }

    /// Where a particle's animation is, in seconds.
    pub fn animation_time(&self, particle: &FxParticle, duration: f32) -> f32 {
        let time = max(particle.age, 0.0) * self.animation_speed;
        if duration <= 0.0 {
            0.0
        } else if self.loop_animation {
            time % duration
        } else {
            min(time, duration)
        }
    }

    pub fn blend_mode_at(&self, at: &FxParticleOutput, host: &dyn FxHost) -> i32 {
        match &self.blend_mode {
            Some(mode) => mode.scalar(&at.context(host)).round_ties_even() as i32,
            None => self.blend_mode_value,
        }
    }

    /// None if there is nothing to draw. `forward` is where the camera looks.
    pub fn evaluate(
        &self,
        at: &FxParticleOutput,
        eye: Vector3,
        forward: Vector3,
        host: &dyn FxHost,
    ) -> Option<FxModelInstance> {
        let context = &at.context(host);
        let scale = self.scale(at, context);
        let multipliers = (&self.rgb_multiplier, &self.alpha_multiplier);
        let color = at.color(context, [&self.color1, &self.color2], vector4(&self.color3, context), multipliers);
        if scale == Vector3::ZERO || color.w <= 0.0 {
            return None;
        }

        let [x, y, z] = [0, 1, 2].map(|i| self.angular_speed[i].angle(&self.rotation[i], context) * RADIANS);
        let rotation = from_rotation_zxy(Vector3::new(x, y, z));
        // Along its movement, it keeps its node's roll
        let up =
            if self.orientation == 2 { transform_normal(Vector3::UNIT_Y, at.node.world()) } else { Vector3::UNIT_Y };
        let mut world = Matrix4x4::from_scale(scale);
        if self.orientation == 2 && self.kind == FxModelKind::Model {
            // Such models are made along their Y axis
            world = multiply(&world, &Matrix4x4::from_rotation_x(std::f32::consts::FRAC_PI_2));
        }
        world = multiply(&multiply(&world, &rotation), &look(self.forward(at, eye, forward), up));
        let moved = |offset, speed, multiplier| {
            scalar(offset, context, 0.0)
                + scalar(speed, context, 0.0) * scalar(multiplier, context, 1.0) * context.particle_age
        };
        Some(FxModelInstance {
            world: translate(&world, at.position),
            color,
            uv_offset: Vector2::new(
                moved(&self.offset_u, &self.speed_u, &self.speed_multiplier_u),
                moved(&self.offset_v, &self.speed_v, &self.speed_multiplier_v),
            ),
            frame: scalar(&self.frame_index, context, 0.0) + scalar(&self.frame_index_offset, context, 0.0),
        })
    }

    fn scale(&self, at: &FxParticleOutput, context: &FxEvalContext) -> Vector3 {
        let size = |i: usize| scalar(&self.size[i], context, 1.0);
        let x = size(0);
        let (y, z) = if self.uniform_scale { (x, x) } else { (size(1), size(2)) };
        let [mut scale_x, mut scale_y, mut scale_z] = [1.0; 3];
        if let Some(config) = at.node.config() {
            scale_x = scalar(&config.particle_scale_x, context, 1.0);
            (scale_y, scale_z) = (scale_x, scale_x);
            if !config.uniform_scale {
                scale_y = scalar(&config.particle_scale_y, context, 1.0);
                scale_z = scalar(&config.particle_scale_z, context, 1.0);
            }
        }
        let vary = |i: usize| vary(self.scale_variation[i], context.seed, 0xA511_E9B3_u32.wrapping_mul(i as u32 + 1));
        Vector3::new(x * (scale_x * vary(0)), y * (scale_y * vary(1)), z * (scale_z * vary(2)))
    }

    fn forward(&self, at: &FxParticleOutput, eye: Vector3, forward: Vector3) -> Vector3 {
        let to_eye = eye - at.position;
        match self.orientation {
            2 => at.travel(),
            1 => forward,
            4 => without(to_eye, Vector3::UNIT_Y),
            5 => without(to_eye, Vector3::UNIT_X),
            3 if self.kind == FxModelKind::Model => without(to_eye, Vector3::UNIT_X),
            _ => Vector3::UNIT_Z,
        }
    }
}

/// The direction of a vector without its part along an axis.
fn without(v: Vector3, axis: Vector3) -> Vector3 {
    let flat = v - axis * v.dot(axis);
    if flat.length_squared() > 1e-10 {
        flat.normalize()
    } else {
        Vector3::UNIT_Z
    }
}

/// A rotation that takes Z to a direction, with Y near another.
fn look(forward: Vector3, up: Vector3) -> Matrix4x4 {
    let forward = normalize_or_z(forward);
    let mut up = if up.length_squared() > 1e-12 { up.normalize() } else { Vector3::UNIT_Y };
    if up.dot(forward).abs() > 0.99 {
        up = if forward.y.abs() < 0.99 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
    }
    let right = up.cross(forward).normalize();
    from_axes(right, forward.cross(right), forward)
}
