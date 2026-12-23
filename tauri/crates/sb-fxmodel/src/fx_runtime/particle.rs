use super::node::{Node, Step};
use super::value::scalar;
use super::{FxConfigDef, FxForceField, FxHost, FxMoveKind, FxTracerDef};
use crate::numerics::{multiply, normalize_or_z, transform, transform_normal};
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;

#[derive(Debug, Clone, PartialEq)]
pub struct FxParticle {
    /// In the node's space if it is attached, otherwise in the world.
    pub position: Vector3,
    pub direction: Vector3,
    pub velocity: Vector3,
    pub gravity_velocity: Vector3,
    /// What forces that accelerate it have added up to.
    pub force_velocity: Vector3,
    /// Whether it moves with its node.
    pub is_attached: bool,
    pub age: f32,
    /// Negative if it lasts as long as its node.
    pub duration: f32,
    /// The node's active time when it was emitted.
    pub emission_time: f32,
    pub seed: u32,
    pub(super) trail: Option<Box<Trail>>,
}

/// What a tracer's particle leaves behind.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Trail {
    points: Vec<FxTrailPoint>,
    /// The seconds since the last point.
    clock: f32,
    /// How many points were made.
    count: u32,
    last: Option<Vector3>,
}

/// A point of a trail, in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxTrailPoint {
    pub position: Vector3,
    /// The node's Z axis when it was made.
    pub axis: Vector3,
    /// The direction in which the particle got there.
    pub travel: Vector3,
    /// The effect's time when it was made.
    pub time: f32,
    /// How many were made before it.
    pub index: u32,
}

impl FxParticle {
    /// The points it left behind, the oldest first. Only particles with a tracer have them.
    pub fn trail(&self) -> &[FxTrailPoint] {
        self.trail.as_ref().map_or(&[], |trail| &trail.points)
    }
}

/// What the particles of a node have in common in an update.
struct Surroundings<'a> {
    config: &'a FxConfigDef,
    tracer: Option<&'a FxTracerDef>,
    host: &'a dyn FxHost,
    forces: &'a FxForceField,
    dt: f32,
    time: f32,
    down: Vector3,
    // For the particles that are attached
    down_in_node: Vector3,
    to_node: Matrix4x4,
}

impl Node {
    pub(super) fn update_particles(&mut self, config: Option<&FxConfigDef>, step: &mut Step) {
        if self.particles.is_empty() {
            return;
        }
        let down = -Vector3::UNIT_Y;
        let has_attached = self.particles.iter().any(|p| p.is_attached);
        let to_node = if has_attached { self.inverse() } else { Matrix4x4::IDENTITY };
        let surroundings = config.map(|config| Surroundings {
            config,
            tracer: config.tracer(),
            host: &*step.host,
            forces: &step.context.forces,
            dt: step.dt,
            time: step.time,
            down,
            down_in_node: normalize_or_z(transform_normal(down, &to_node)),
            to_node,
        });

        let mut particles = std::mem::take(&mut self.particles);
        let count = particles.len();
        particles.retain_mut(|p| {
            p.age += step.dt;
            let has_ended = p.duration >= 0.0 && p.age >= p.duration;
            let ends_with_node = p.duration < 0.0 && (step.is_terminated() || self.is_expired);
            if has_ended || ends_with_node {
                return false;
            }
            if let Some(surroundings) = &surroundings {
                self.move_particle(p, surroundings);
            }
            true
        });
        let ended = count - particles.len();
        self.particles = particles;
        step.context.counts.particles = step.context.counts.particles.saturating_sub(ended);
    }

    fn move_particle(&self, p: &mut FxParticle, around: &Surroundings) {
        let Surroundings { config, dt, .. } = *around;
        let context = &self.particle_context(p, around.host);
        let down = if p.is_attached { around.down_in_node } else { around.down };
        let gravity = down * scalar(&config.particle_gravity, context, 0.0);
        match config.particle_move {
            FxMoveKind::None => {}
            FxMoveKind::Speed => {
                p.gravity_velocity += gravity * dt;
                let speed = scalar(&config.particle_move_speed, context, 0.0)
                    * scalar(&config.particle_move_speed_multiplier, context, 1.0);
                p.position += (p.direction * speed + p.gravity_velocity) * dt;
            }
            FxMoveKind::Acceleration => {
                let is_moving = p.velocity.length_squared() > 1e-10;
                let direction = if is_moving { p.velocity.normalize() } else { p.direction };
                let acceleration = scalar(&config.particle_acceleration, context, 0.0)
                    * scalar(&config.particle_acceleration_multiplier, context, 1.0);
                p.velocity += (direction * acceleration + gravity) * dt;
                p.position += p.velocity * dt;
            }
        }

        if config.particle_force_move != FxMoveKind::None && !around.forces.is_empty() {
            let mut force = around.forces.at(self.world_position(p));
            if p.is_attached {
                force = transform_normal(force, &around.to_node);
            }
            let factor = scalar(&config.particle_force_value, context, 0.0)
                * scalar(&config.particle_force_multiplier, context, 1.0);
            if config.particle_force_move == FxMoveKind::Speed {
                p.position += force * factor * dt;
            } else {
                p.force_velocity += force * factor * dt;
                p.position += p.force_velocity * dt;
            }
        }

        if !p.position.x.is_finite() {
            p.position = Vector3::ZERO;
        }
        if let Some(tracer) = around.tracer {
            let position = self.world_position(p);
            p.trail.get_or_insert_default().record(position, &self.world, around, tracer);
        }
    }

    /// How far the node's movement since the last update carries the particles that aren't attached to it.
    pub(super) fn carry_particles(&mut self, config: &FxConfigDef, previous: &Matrix4x4, host: &dyn FxHost) {
        let Some(factor) = config.particle_follow_factor.as_ref().filter(|_| !self.particles.is_empty()) else {
            return;
        };
        let Some(inverse) = previous.invert() else { return };
        let change = multiply(&inverse, &self.world);
        let shift = self.world.translation() - previous.translation();

        let mut particles = std::mem::take(&mut self.particles);
        for p in particles.iter_mut().filter(|p| !p.is_attached) {
            let factor = factor.scalar(&self.particle_context(p, host));
            if factor != 0.0 {
                let follows_rotation = config.particle_follow_rotation;
                let carried = if follows_rotation { transform(p.position, &change) } else { p.position + shift };
                p.position += (carried - p.position) * factor;
            }
        }
        self.particles = particles;
    }

    pub(super) fn world_position(&self, p: &FxParticle) -> Vector3 {
        if p.is_attached {
            transform(p.position, &self.world)
        } else {
            p.position
        }
    }
}

impl Trail {
    fn record(&mut self, position: Vector3, node: &Matrix4x4, around: &Surroundings, tracer: &FxTracerDef) {
        self.clock += around.dt;
        let interval = tracer.segment_interval;
        if interval <= 0.0 || self.clock >= interval || self.points.is_empty() {
            self.clock = 0.0;
            let axis = transform_normal(Vector3::UNIT_Z, node).normalize();
            let travel = match self.last {
                Some(last) if last.distance_squared(position) > 1e-12 => (position - last).normalize(),
                _ => axis,
            };
            self.points.push(FxTrailPoint { position, axis, travel, time: around.time, index: self.count });
            self.count = self.count.wrapping_add(1);
            self.last = Some(position);
        }

        let is_old = |point: &FxTrailPoint| around.time - point.time > tracer.segment_duration;
        let old = self.points.iter().take_while(|point| is_old(point)).count();
        let most = usize::try_from(tracer.concurrent_segments).unwrap_or(0);
        self.points.drain(..old.max(self.points.len().saturating_sub(most)));
    }
}
