//! BB's GPU particles.

use super::action::Action;
use super::Builder;
use crate::fx_runtime::{FxArgument, FxGpuParticleDef, FxGpuRotation, FxGpuSize};
use crate::numerics::max;

impl Builder<'_> {
    /// A particle system from an action whose values have the names of FXR3's GPUStandardParticle, as BB's a10000 has.
    /// None if it isn't one. Without the names for a part of it, that part has the defaults.
    pub(super) fn gpu_particles(&mut self, action: &Action) -> Option<FxGpuParticleDef> {
        if !action.has("particleSpeedMinX") || !action.has("emitterSizeX") {
            return None;
        }
        let float = |name| action.float(name, 0.0);
        let mut def = FxGpuParticleDef {
            texture: action.int("texture", 1),
            shape: action.int("emitterShape", 1),
            emitter_size: action.vector3("emitterSize"),
            emitter_rotation: action.vector3("emitterRotation"),
            distribution: float("emitterDistribution"),
            offset: action.vector3("particleOffset"),
            offset_min: action.vector3("particleOffsetMin"),
            offset_max: action.vector3("particleOffsetMax"),
            speed: action.vector3("particleSpeed"),
            speed_min: action.vector3("particleSpeedMin"),
            speed_max: action.vector3("particleSpeedMax"),
            blend_mode: action.int("blendMode", 4),
            color: action.aged("color"),
            rgb_multiplier: action.float("rgbMultiplier", 1.0),
            alpha_multiplier: action.float("alphaMultiplier", 1.0),
            color_min: action.vector4("colorMin"),
            color_max: action.vector4("colorMax"),
            columns: action.int("columns", 1).max(1),
            total_frames: action.int("totalFrames", 1).max(1),
            random_frame: action.bool("randomTextureFrame"),
            max_frame_index: action.int("maxFrameIndex", 0),
            // If the times aren't named. 0 would emit in every frame.
            interval_min: 1.0,
            interval_max: 1.0,
            ..FxGpuParticleDef::default()
        };
        let has_times = action.has("particleDuration") && action.has("emissionInterval");
        if has_times {
            read_times(&mut def, action);
        }
        let has_size = action.has("particleSizeX");
        if has_size {
            def.uniform_scale = action.bool("particleUniformScale");
            def.size_x = size(action, "X", action.float("particleSizeX", 1.0));
            def.size_y = size(action, "Y", action.float("particleSizeY", def.size_x.size));
            def.size_multiplier = action.float("particleSizeMultiplier", 1.0);
        }
        let has_movement = action.has("particleRotationMinZ");
        if has_movement {
            read_movement(&mut def, action);
        }
        if !(has_times && has_size && has_movement) {
            self.note(format!(
                "appearance a{} (GPU particles, count / timing / size / rotation provisional)",
                action.type_id
            ));
        }
        Some(def)
    }
}

/// How many particles there are, how often and for how long. The times are in frames of the game, and each has a
/// smallest and a largest number that is added to it.
fn read_times(def: &mut FxGpuParticleDef, action: &Action) {
    const FRAME: f32 = FxGpuParticleDef::FRAME_INTERVAL;
    let float = |name| action.float(name, 0.0);
    def.per_emission = action.int("emissionParticleCount", 10);
    def.per_emission_min = action.int("emissionParticleCountMin", 0);
    def.per_emission_max = action.int("emissionParticleCountMax", 0);
    let interval = action.float("emissionInterval", 1.0);
    def.interval_min = max(0.0, interval + float("emissionIntervalMin")) * FRAME;
    def.interval_max = max(0.0, interval + float("emissionIntervalMax")) * FRAME;
    def.emission_limit = action.bool("limitEmissionCount").then(|| action.int("emissionCountLimit", 0));
    // The particles of a system live equally long here, so it is the middle
    let varied = (float("particleDurationMin") + float("particleDurationMax")) / 2.0;
    let life = action.float("particleDuration", 30.0) + varied;
    def.duration = max(1.0, life) * FRAME * action.float("particleDurationMultiplier", 1.0);
}

fn size(action: &Action, axis: &str, size: f32) -> FxGpuSize {
    let growth = format!("particleGrowthRate{axis}");
    let float = |name: String| action.float(&name, 0.0);
    FxGpuSize {
        size,
        min: float(format!("particleSize{axis}Min")),
        max: float(format!("particleSize{axis}Max")),
        growth: action.aged(&growth),
        growth_static: float(format!("{growth}Static")),
        growth_min: float(format!("{growth}Min")),
        growth_max: float(format!("{growth}Max")),
        ..FxGpuSize::default()
    }
}

/// (provisional) The accelerations go along the active time, as they are the same for all particles of a system.
fn read_movement(def: &mut FxGpuParticleDef, action: &Action) {
    let value = |name: &str| action.value(name, FxArgument::ActiveTime);
    let range = |name: &str| {
        (action.float(&format!("particle{name}MinZ"), 0.0), action.float(&format!("particle{name}MaxZ"), 0.0))
    };
    def.acceleration = ["X", "Y", "Z"].map(|axis| value(&format!("particleAcceleration{axis}")));
    def.acceleration_min = action.vector3("particleAccelerationMin");
    def.acceleration_max = action.vector3("particleAccelerationMax");
    def.rotation = FxGpuRotation::Range { rotation: range("Rotation"), speed: range("AngularSpeed") };
    def.angular_acceleration_z = value("particleAngularAccelerationZ");
    def.angular_acceleration_min = action.vector3("particleAngularAccelerationMin");
    def.angular_acceleration_max = action.vector3("particleAngularAccelerationMax");
}
