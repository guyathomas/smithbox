use super::read::Values;
use super::{FxRandom, FxValue, FxViewDistances};
use crate::numerics::max;
use sb_io::{Vector3, Vector4};
use std::f32::consts::TAU;

/// A particle system with an emitter of its own. The games run it on the GPU.
///
/// Numbers called min and max are added to the value of the same name: a random one between them for each particle.
#[derive(Debug, Clone, PartialEq)]
pub struct FxGpuParticleDef {
    /// Whether its particles are strips along their movement, without a texture.
    pub is_spark: bool,

    /// 0 and 3 are a line, 1 a box, 2 one with more particles in the middle, 4 a cylinder.
    pub shape: i32,
    pub emitter_size: Vector3,
    /// Degrees.
    pub emitter_rotation: Vector3,
    pub distribution: f32,
    pub per_emission: i32,
    pub per_emission_min: i32,
    pub per_emission_max: i32,
    /// Seconds. 0 emits in every frame of the game.
    pub interval_min: f32,
    pub interval_max: f32,
    pub emission_limit: Option<i32>,
    pub duration: f32,

    pub offset: Vector3,
    pub offset_min: Vector3,
    pub offset_max: Vector3,
    pub speed: Vector3,
    pub speed_min: Vector3,
    pub speed_max: Vector3,
    pub acceleration_min: Vector3,
    pub acceleration_max: Vector3,
    pub acceleration: [Option<FxValue>; 3],
    pub gravity: Option<FxValue>,
    pub follow_factor: Option<FxValue>,
    pub rotation: FxGpuRotation,
    pub angular_acceleration_min: Vector3,
    pub angular_acceleration_max: Vector3,
    pub angular_acceleration_z: Option<FxValue>,
    pub uniform_scale: bool,
    pub size_x: FxGpuSize,
    pub size_y: FxGpuSize,
    pub size_multiplier: f32,
    pub color: Option<FxValue>,
    pub color_min: Vector4,
    pub color_max: Vector4,
    pub rgb_multiplier: f32,
    pub alpha_multiplier: f32,
    pub desaturate: f32,
    pub random_turns: bool,
    pub random_turn_angle: Option<FxValue>,
    pub turn_interval_max: f32,

    pub texture: i32,
    pub blend_mode: i32,
    pub columns: i32,
    pub total_frames: i32,
    pub max_frame_index: i32,
    pub random_frame: bool,
    /// Whether its particles are stretched along their movement.
    pub trace: bool,
    pub trace_length: f32,
    pub spark_length: Option<FxValue>,
    pub spark_length_min: f32,
    pub spark_length_max: f32,
    pub spark_width: Option<FxValue>,
    pub spark_width_min: f32,
    pub spark_width_max: f32,
    pub distances: FxViewDistances,
}

/// How far around Z a particle is turned and how fast it turns, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FxGpuRotation {
    /// Up to this in either direction.
    Variance { rotation: f32, speed: f32 },
    /// Between two numbers: BB.
    Range { rotation: (f32, f32), speed: (f32, f32) },
}

/// How wide or high a particle is and how that changes.
#[derive(Debug, Clone, PartialEq)]
pub struct FxGpuSize {
    pub size: f32,
    pub min: f32,
    pub max: f32,
    pub growth: Option<FxValue>,
    pub growth_static: f32,
    pub growth_min: f32,
    pub growth_max: f32,
    pub growth_acceleration_min: f32,
    pub growth_acceleration_max: f32,
}

impl Default for FxGpuSize {
    fn default() -> Self {
        Self {
            size: 1.0,
            min: 0.0,
            max: 0.0,
            growth: None,
            growth_static: 0.0,
            growth_min: 0.0,
            growth_max: 0.0,
            growth_acceleration_min: 0.0,
            growth_acceleration_max: 0.0,
        }
    }
}

impl Default for FxGpuParticleDef {
    fn default() -> Self {
        Self {
            is_spark: false,
            shape: 1,
            emitter_size: Vector3::ZERO,
            emitter_rotation: Vector3::ZERO,
            distribution: 0.0,
            per_emission: 10,
            per_emission_min: 0,
            per_emission_max: 0,
            interval_min: 0.0,
            interval_max: 0.0,
            emission_limit: None,
            duration: 1.0,
            offset: Vector3::ZERO,
            offset_min: Vector3::ZERO,
            offset_max: Vector3::ZERO,
            speed: Vector3::ZERO,
            speed_min: Vector3::ZERO,
            speed_max: Vector3::ZERO,
            acceleration_min: Vector3::ZERO,
            acceleration_max: Vector3::ZERO,
            acceleration: [const { None }; 3],
            gravity: None,
            follow_factor: None,
            rotation: FxGpuRotation::Variance { rotation: 0.0, speed: 0.0 },
            angular_acceleration_min: Vector3::ZERO,
            angular_acceleration_max: Vector3::ZERO,
            angular_acceleration_z: None,
            uniform_scale: false,
            size_x: FxGpuSize::default(),
            size_y: FxGpuSize::default(),
            size_multiplier: 1.0,
            color: None,
            color_min: Vector4::ZERO,
            color_max: Vector4::ZERO,
            rgb_multiplier: 1.0,
            alpha_multiplier: 1.0,
            desaturate: 0.0,
            random_turns: false,
            random_turn_angle: None,
            turn_interval_max: 1.0,
            texture: 1,
            blend_mode: 2,
            columns: 1,
            total_frames: 1,
            max_frame_index: 0,
            random_frame: false,
            trace: false,
            trace_length: 1.0,
            spark_length: None,
            spark_length_min: 0.0,
            spark_length_max: 0.0,
            spark_width: None,
            spark_width_min: 0.0,
            spark_width_max: 0.0,
            distances: FxViewDistances::default(),
        }
    }
}

impl FxGpuParticleDef {
    /// The most particles of a system. The games can have more.
    pub const MAX_PARTICLES: usize = 4000;

    /// The games' time from frame to frame.
    pub const FRAME_INTERVAL: f32 = 1.0 / 30.0;

    pub(super) fn read(values: &Values) -> Self {
        let is_spark = matches!(values.view.action.r#type, 10008 | 10009);
        let def = Self { is_spark, distances: FxViewDistances::read(values), ..Self::default() };
        def.read_emitter(values).read_movement(values).read_look(values)
    }

    fn read_emitter(self, values: &Values) -> Self {
        let interval = values.float("emissionInterval", -1.0);
        let (interval_min, interval_max) = if interval >= 0.0 {
            (interval, interval)
        } else {
            (values.float("emissionIntervalMin", 1.0), values.float("emissionIntervalMax", 1.0))
        };
        let (limits, limit) = if self.is_spark {
            ("limitConcurrentEmissions", "concurrentEmissionsLimit")
        } else {
            ("limitEmissionCount", "emissionCountLimit")
        };
        Self {
            shape: values.int("emitterShape", 1),
            emitter_size: values.vector3("emitterSize"),
            emitter_rotation: values.vector3("emitterRotation"),
            distribution: values.float("emitterDistribution", 0.0),
            per_emission: values.int("emissionParticleCount", 10),
            per_emission_min: values.int("emissionParticleCountMin", 0),
            per_emission_max: values.int("emissionParticleCountMax", 0),
            interval_min,
            interval_max,
            emission_limit: values.bool(limits, false).then(|| values.int(limit, 0)),
            duration: values.float("particleDuration", 1.0) * values.float("particleDurationMultiplier", 1.0),
            ..self
        }
    }

    fn read_movement(self, values: &Values) -> Self {
        Self {
            offset: values.vector3("particleOffset"),
            offset_min: values.vector3("particleOffsetMin"),
            offset_max: values.vector3("particleOffsetMax"),
            speed: values.vector3("particleSpeed"),
            speed_min: values.vector3("particleSpeedMin"),
            speed_max: values.vector3("particleSpeedMax"),
            acceleration_min: values.vector3("particleAccelerationMin"),
            acceleration_max: values.vector3("particleAccelerationMax"),
            acceleration: ["particleAccelerationX", "particleAccelerationY", "particleAccelerationZ"]
                .map(|name| values.property(name)),
            gravity: values.property("particleGravity"),
            follow_factor: values.property("particleFollowFactor"),
            rotation: FxGpuRotation::Variance {
                rotation: values.vector3("particleRotationVariance").z,
                speed: values.vector3("particleAngularSpeedVariance").z,
            },
            angular_acceleration_min: values.vector3("particleAngularAccelerationMin"),
            angular_acceleration_max: values.vector3("particleAngularAccelerationMax"),
            angular_acceleration_z: values.property("particleAngularAccelerationZ"),
            random_turns: values.bool("particleRandomTurns", false),
            random_turn_angle: values.property("particleRandomTurnAngle"),
            turn_interval_max: values.float("particleRandomTurnIntervalMax", 1.0),
            ..self
        }
    }

    fn read_look(self, values: &Values) -> Self {
        Self {
            uniform_scale: values.bool("particleUniformScale", false),
            size_x: FxGpuSize::read(values, "X"),
            size_y: FxGpuSize::read(values, "Y"),
            size_multiplier: values.float("particleSizeMultiplier", 1.0),
            color: values.property("color"),
            color_min: values.vector4("colorMin", Vector4::ZERO),
            color_max: values.vector4("colorMax", Vector4::ZERO),
            rgb_multiplier: values.float("rgbMultiplier", 1.0),
            alpha_multiplier: values.float("alphaMultiplier", 1.0),
            desaturate: values.float("desaturate", 0.0),
            texture: values.int("texture", 1),
            blend_mode: values.int("blendMode", 2),
            columns: values.int("columns", 1).max(1),
            total_frames: values.int("totalFrames", 1).max(1),
            max_frame_index: values.int("maxFrameIndex", 0),
            random_frame: values.bool("randomTextureFrame", false),
            trace: values.bool("traceParticles", false),
            trace_length: values.float("particleTraceLength", 1.0),
            spark_length: values.property("particleLength"),
            spark_length_min: values.float("particleLengthMin", 0.0),
            spark_length_max: values.float("particleLengthMax", 0.0),
            spark_width: values.property("particleWidth"),
            spark_width_min: values.float("particleWidthMin", 0.0),
            spark_width_max: values.float("particleWidthMax", 0.0),
            ..self
        }
    }

    /// A random point of the emitter, in its own space.
    pub(super) fn emission_point(&self, random: &mut FxRandom) -> Vector3 {
        let size = self.emitter_size;
        let distribution = self.distribution.clamp(0.0, 1.0);
        match self.shape {
            0 | 3 => size * (distribution + (1.0 - distribution) * random.unit()),
            2 => {
                let point = random_vector(random);
                (point * point.abs()).lerp(point, distribution) * size * 0.5
            }
            4 => {
                let (sin, cos) = (random.unit() * TAU).sin_cos();
                let inner = distribution * distribution;
                let radius = size.x * (inner + (1.0 - inner) * random.unit()).sqrt();
                Vector3::new(cos * radius, random.signed() * size.y * 0.5, sin * radius)
            }
            _ => {
                let mut point = Vector3::ZERO;
                // The distribution is the size of a box inside that stays empty
                for _ in 0..8 {
                    point = random_vector(random);
                    let p = point.abs();
                    if max(p.x, max(p.y, p.z)) >= distribution {
                        break;
                    }
                }
                point * size * 0.5
            }
        }
    }
}

/// Three numbers from -1 to 1.
pub(super) fn random_vector(random: &mut FxRandom) -> Vector3 {
    let (x, y, z) = (random.signed(), random.signed(), random.signed());
    Vector3::new(x, y, z)
}

impl FxGpuSize {
    fn read(values: &Values, axis: &str) -> Self {
        let float = |name: &str, default| values.float(&format!("{name}{axis}"), default);
        let range = |name: &str, end: &str| values.float(&format!("{name}{axis}{end}"), 0.0);
        Self {
            size: float("particleSize", 1.0),
            min: range("particleSize", "Min"),
            max: range("particleSize", "Max"),
            growth: values.property(&format!("particleGrowthRate{axis}")),
            growth_static: range("particleGrowthRate", "Static"),
            growth_min: range("particleGrowthRate", "Min"),
            growth_max: range("particleGrowthRate", "Max"),
            growth_acceleration_min: range("particleGrowthAcceleration", "Min"),
            growth_acceleration_max: range("particleGrowthAcceleration", "Max"),
        }
    }
}
