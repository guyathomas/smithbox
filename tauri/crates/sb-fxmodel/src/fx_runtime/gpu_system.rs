use super::gpu_def::random_vector;
use super::value::{scalar, vector4};
use super::{FxEvalContext, FxGpuParticleDef, FxGpuRotation, FxGpuSize, FxHost, FxNodeRef, FxRandom};
use crate::numerics::{from_rotation_zxy, max, transform, transform_normal, without_translation, RADIANS};
use sb_io::numerics::Matrix4x4;
use sb_io::{Vector2, Vector3, Vector4};
use std::sync::Arc;

/// A particle of a [`FxGpuSystem`], in the world.
#[derive(Debug, Clone, PartialEq)]
pub struct FxGpuParticle {
    pub position: Vector3,
    pub velocity: Vector3,
    pub acceleration: Vector3,
    pub age: f32,
    pub duration: f32,
    pub size: Vector2,
    pub growth: Vector2,
    pub growth_acceleration: Vector2,
    /// Degrees.
    pub rotation: f32,
    pub angular_speed: f32,
    pub angular_acceleration: f32,
    /// Added to the colour, less and less over its life.
    pub color_offset: Vector4,
    pub frame: f32,
    /// The age at which it turns next.
    pub next_turn: f32,
    pub seed: u32,
    pub spark_length: f32,
    pub spark_width: f32,
}

/// The particles that a node has through a [`FxGpuParticleDef`].
#[derive(Debug, Clone)]
pub struct FxGpuSystem {
    def: Arc<FxGpuParticleDef>,
    particles: Vec<FxGpuParticle>,
    random: FxRandom,
    next_emission: f32,
    emissions: i32,
    dropped: u64,
}

/// The matrices that emitted particles go through.
struct Frames {
    world: Matrix4x4,
    /// The rotation of the world matrix.
    rotation: Matrix4x4,
    emitter: Matrix4x4,
}

/// What a system's particles have in common in an update.
struct Motion {
    acceleration: Vector3,
    angular_acceleration: f32,
    /// The most they turn at once, in radians.
    turn: f32,
}

impl FxGpuSystem {
    pub(super) fn new(def: Arc<FxGpuParticleDef>, seed: u32) -> Self {
        let random = FxRandom::new(if seed == 0 { 1 } else { seed });
        Self { def, particles: Vec::new(), random, next_emission: 0.0, emissions: 0, dropped: 0 }
    }

    pub fn def(&self) -> &FxGpuParticleDef {
        &self.def
    }

    pub fn particles(&self) -> &[FxGpuParticle] {
        &self.particles
    }

    /// How many particles weren't made because there were too many.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub(super) fn update(&mut self, dt: f32, world: &Matrix4x4, emits: bool, context: &FxEvalContext) {
        let def = Arc::clone(&self.def);
        let rotation = without_translation(world);
        if emits && !self.is_at_limit() {
            let emitter = from_rotation_zxy(def.emitter_rotation * RADIANS);
            self.emit_due(dt, &Frames { world: *world, rotation, emitter }, context);
        }

        let [x, y, z] = [0, 1, 2].map(|i| scalar(&def.acceleration[i], context, 0.0));
        let gravity = Vector3::new(0.0, -scalar(&def.gravity, context, 0.0), 0.0);
        self.move_particles(
            dt,
            &Motion {
                acceleration: transform_normal(Vector3::new(x, y, z), &rotation) + gravity,
                angular_acceleration: scalar(&def.angular_acceleration_z, context, 0.0),
                turn: if def.random_turns { scalar(&def.random_turn_angle, context, 0.0) * RADIANS } else { 0.0 },
            },
        );
    }

    fn is_at_limit(&self) -> bool {
        self.def.emission_limit.is_some_and(|limit| self.emissions >= limit)
    }

    fn emit_due(&mut self, dt: f32, frames: &Frames, context: &FxEvalContext) {
        self.next_emission -= dt;
        for _ in 0..8 {
            // Not for NaN either
            let is_due = self.next_emission <= 0.0;
            if !is_due {
                break;
            }
            self.emit(frames, context);
            self.emissions += 1;
            let interval = self.between(self.def.interval_min, self.def.interval_max);
            self.next_emission += if interval > 0.0 { interval } else { FxGpuParticleDef::FRAME_INTERVAL };
            if self.is_at_limit() {
                break;
            }
        }
    }

    fn between(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.random.unit()
    }

    fn vector_between(&mut self, min: Vector3, max: Vector3) -> Vector3 {
        let (x, y, z) = (self.between(min.x, max.x), self.between(min.y, max.y), self.between(min.z, max.z));
        Vector3::new(x, y, z)
    }

    fn emit(&mut self, frames: &Frames, context: &FxEvalContext) {
        let (min, max) = (self.def.per_emission_min as f32, self.def.per_emission_max as f32);
        let variance = self.between(min, max).round_ties_even() as i32;
        let count = usize::try_from(self.def.per_emission.wrapping_add(variance)).unwrap_or(0);
        let room = FxGpuParticleDef::MAX_PARTICLES.saturating_sub(self.particles.len());
        for _ in 0..count.min(room) {
            let particle = self.new_particle(frames, context);
            self.particles.push(particle);
        }
        self.dropped += count.saturating_sub(room) as u64;
    }

    /// The order in which the random numbers are drawn matters.
    fn new_particle(&mut self, frames: &Frames, context: &FxEvalContext) -> FxGpuParticle {
        let def = Arc::clone(&self.def);
        let point = transform(def.emission_point(&mut self.random), &frames.emitter);
        let position = point + def.offset + self.vector_between(def.offset_min, def.offset_max);
        let speed = def.speed + self.vector_between(def.speed_min, def.speed_max);

        let width = self.size(&def.size_x, def.size_multiplier);
        let height = if def.uniform_scale { width } else { self.size(&def.size_y, def.size_multiplier) };
        let growth_x = self.growth(&def.size_x, context);
        let growth_y = if def.uniform_scale { growth_x } else { self.growth(&def.size_y, context) };

        let acceleration = self.vector_between(def.acceleration_min, def.acceleration_max);
        let growth_acceleration_x =
            self.between(def.size_x.growth_acceleration_min, def.size_x.growth_acceleration_max);
        let growth_acceleration_y = if def.uniform_scale {
            0.0
        } else {
            self.between(def.size_y.growth_acceleration_min, def.size_y.growth_acceleration_max)
        };
        let (rotation, angular_speed) = match def.rotation {
            FxGpuRotation::Variance { rotation, speed } => {
                (self.random.signed() * rotation, self.random.signed() * speed)
            }
            FxGpuRotation::Range { rotation, speed } => {
                (self.between(rotation.0, rotation.1), self.between(speed.0, speed.1))
            }
        };
        let angular_acceleration = self.between(def.angular_acceleration_min.z, def.angular_acceleration_max.z);
        let (min, max_color) = (def.color_min, def.color_max);
        let [r, g, b, a] = [(min.x, max_color.x), (min.y, max_color.y), (min.z, max_color.z), (min.w, max_color.w)]
            .map(|(min, max)| self.between(min, max));
        FxGpuParticle {
            position: transform(position, &frames.world),
            velocity: transform_normal(transform_normal(speed, &frames.emitter), &frames.rotation),
            acceleration: transform_normal(acceleration, &frames.rotation),
            age: 0.0,
            duration: max(def.duration, FxGpuParticleDef::FRAME_INTERVAL),
            size: Vector2::new(width, height),
            growth: Vector2::new(growth_x, growth_y),
            growth_acceleration: Vector2::new(growth_acceleration_x, growth_acceleration_y),
            rotation,
            angular_speed,
            angular_acceleration,
            color_offset: Vector4::new(r, g, b, a),
            frame: self.first_frame(),
            next_turn: self.between(0.0, def.turn_interval_max),
            seed: self.random.next_u32(),
            spark_length: scalar(&def.spark_length, context, 1.0)
                + self.between(def.spark_length_min, def.spark_length_max),
            spark_width: scalar(&def.spark_width, context, 0.1)
                + self.between(def.spark_width_min, def.spark_width_max),
        }
    }

    fn size(&mut self, def: &FxGpuSize, multiplier: f32) -> f32 {
        (def.size + self.between(def.min, def.max)) * multiplier
    }

    fn growth(&mut self, def: &FxGpuSize, context: &FxEvalContext) -> f32 {
        scalar(&def.growth, context, 0.0) + def.growth_static + self.between(def.growth_min, def.growth_max)
    }

    fn first_frame(&mut self) -> f32 {
        if !self.def.random_frame {
            return 0.0;
        }
        let (last, total) = (self.def.max_frame_index, self.def.total_frames.max(1));
        let frames = if last > 0 { last.wrapping_add(1) } else { total }.clamp(1, total);
        (self.random.unit() * frames as f32).floor()
    }

    /// From the last particle to the first, as those that turn draw random numbers.
    fn move_particles(&mut self, dt: f32, motion: &Motion) {
        // The ones that stay are moved to the end of the list, in their order
        let mut first = self.particles.len();
        for i in (0..self.particles.len()).rev() {
            if self.move_particle(i, dt, motion) {
                first -= 1;
                self.particles.swap(first, i);
            }
        }
        self.particles.drain(..first);
    }

    /// Whether the particle is still there.
    fn move_particle(&mut self, index: usize, dt: f32, motion: &Motion) -> bool {
        let p = &mut self.particles[index];
        p.age += dt;
        if p.age >= p.duration {
            return false;
        }
        if motion.turn > 0.0 && p.age >= p.next_turn {
            let axis = random_unit(&mut self.random);
            let turn = Matrix4x4::from_axis_angle(axis, self.random.signed() * motion.turn);
            p.velocity = transform_normal(p.velocity, &turn);
            p.acceleration = transform_normal(p.acceleration, &turn);
            let wait = self.def.turn_interval_max * self.random.unit();
            p.next_turn = p.age + max(wait, FxGpuParticleDef::FRAME_INTERVAL);
        }
        p.velocity += (p.acceleration + motion.acceleration) * dt;
        p.position += p.velocity * dt;
        p.size += (p.growth + p.growth_acceleration * p.age) * dt;
        p.angular_speed += (p.angular_acceleration + motion.angular_acceleration) * dt;
        p.rotation += p.angular_speed * dt;
        p.position.x.is_finite() && p.position.y.is_finite() && p.position.z.is_finite()
    }

    /// A particle's colour, for a particle of this system and the node that has it.
    pub fn color_of(&self, particle: &FxGpuParticle, node: &FxNodeRef, host: &dyn FxHost) -> Vector4 {
        let def = &self.def;
        let context = FxEvalContext {
            active_time: max(node.active_time(), 0.0),
            particle_age: particle.age,
            emission_time: 0.0,
            seed: particle.seed,
            host: Some(host),
        };
        let life = if particle.duration > 0.0 { (particle.age / particle.duration).clamp(0.0, 1.0) } else { 0.0 };
        let color = vector4(&def.color, &context) + particle.color_offset * (1.0 - life);
        let mut rgb = Vector3::new(color.x, color.y, color.z) * def.rgb_multiplier;
        if def.desaturate > 0.0 {
            let grey = rgb.dot(Vector3::new(0.299, 0.587, 0.114));
            rgb = rgb.lerp(Vector3::splat(grey), def.desaturate.clamp(0.0, 1.0));
        }
        Vector4::new(rgb.x, rgb.y, rgb.z, color.w * def.alpha_multiplier * node.fade_alpha())
    }

    /// The frame of the texture that a particle shows.
    pub fn frame_of(&self, particle: &FxGpuParticle) -> f32 {
        if self.def.random_frame || self.def.total_frames <= 1 {
            return particle.frame;
        }
        let life = if particle.duration > 0.0 { (particle.age / particle.duration).clamp(0.0, 0.9999) } else { 0.0 };
        (life * self.def.total_frames as f32).floor()
    }
}

/// A random direction.
fn random_unit(random: &mut FxRandom) -> Vector3 {
    for _ in 0..8 {
        let v = random_vector(random);
        let length = v.length_squared();
        if length > 1e-4 && length <= 1.0 {
            return v / length.sqrt();
        }
    }
    Vector3::UNIT_Y
}
