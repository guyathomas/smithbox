//! What emitters do: when they emit, and where from.

use super::gpu_def::random_vector;
use super::node::{Node, Step};
use super::value::scalar;
use super::{FxConfigDef, FxEmitterKind, FxEvalContext, FxMoveKind, FxNodeKind, FxParticle, FxShapeKind, FxSpreadKind};
use crate::numerics::{from_axes, max, min, normalize_or_z, transform, transform_normal, translate, RADIANS};
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use std::f32::consts::TAU;

/// How many an emitter can have at once, and how often it can emit.
struct Limits {
    concurrent: Option<usize>,
    total: Option<i32>,
}

/// A point of an emitter, in the node's space, and where what is emitted there goes.
struct Origin {
    position: Vector3,
    direction: Vector3,
    /// Whether the direction is in the world's space.
    is_global: bool,
}

impl Node {
    pub(super) fn emit(&mut self, config: &FxConfigDef, step: &mut Step, new_children: &mut Vec<Node>) {
        let context = self.context(&*step.host);
        // Negative is no limit
        let limit = |value: &Option<_>| Some(round(scalar(value, &context, -1.0))).filter(|&limit| limit >= 0);
        let limits = Limits {
            concurrent: limit(&config.max_concurrent).map(|limit| limit as usize),
            total: limit(&config.total_emissions),
        };
        match config.emitter {
            FxEmitterKind::None => {}
            FxEmitterKind::OneTime => {
                self.emit_batch(1, config, &limits, step, new_children);
                self.is_emitter_done = true;
            }
            FxEmitterKind::Periodic => self.emit_periodically(config, &limits, step, new_children),
            FxEmitterKind::EqualDistance => {
                let threshold = scalar(&config.threshold, &context, 0.1);
                let position = self.world.translation();
                let last = *self.last_emit_position.get_or_insert(position);
                if threshold > 0.0 && position.distance(last) >= threshold {
                    self.last_emit_position = Some(position);
                    self.emit_batch(1, config, &limits, step, new_children);
                }
            }
        }
    }

    fn emit_periodically(
        &mut self,
        config: &FxConfigDef,
        limits: &Limits,
        step: &mut Step,
        new_children: &mut Vec<Node>,
    ) {
        let context = self.context(&*step.host);
        let end = scalar(&config.emission_time, &context, -1.0);
        let count = round(scalar(&config.per_emission, &context, 1.0));
        let interval = scalar(&config.interval, &context, 1.0);
        let now = self.active_time();
        for _ in 0..step.context.max_emissions_per_update {
            let next = self.next_emission;
            let is_due = now >= next && (self.duration < 0.0 || next <= self.duration) && (end < 0.0 || next <= end);
            if self.is_emitter_done || !is_due {
                break;
            }
            self.emit_batch(count, config, limits, step, new_children);
            if interval < 0.0 || interval.is_nan() {
                // Once and never again. DS3 has -1 frame for this.
                self.next_emission = f32::INFINITY;
                break;
            }
            if interval == 0.0 {
                // Once in each update
                self.next_emission = now + step.dt * 0.5;
                break;
            }
            self.next_emission += interval;
        }
    }

    fn emit_batch(
        &mut self,
        count: i32,
        config: &FxConfigDef,
        limits: &Limits,
        step: &mut Step,
        new_children: &mut Vec<Node>,
    ) {
        let emits_nodes = self.def.kind == FxNodeKind::NodeEmitter;
        let count = if emits_nodes && self.def.children.is_empty() { 0 } else { count };
        for i in 0..count {
            let existing = if emits_nodes { self.children.len() + new_children.len() } else { self.particles.len() };
            if limits.concurrent.is_some_and(|limit| existing >= limit) {
                break;
            }
            let has_room =
                if emits_nodes { self.emit_node(config, step, new_children) } else { self.emit_particle(config, step) };
            if !has_room {
                // The others wouldn't have room either
                let hits: u64 = (count - i).unsigned_abs().into();
                let counts = &mut step.context.counts;
                *(if emits_nodes { &mut counts.node_cap_hits } else { &mut counts.particle_cap_hits }) += hits;
                break;
            }
        }
        self.emissions = self.emissions.saturating_add(1);
        self.is_emitter_done |= limits.total.is_some_and(|total| self.emissions >= total);
    }

    /// A seed for what is emitted, and what its values depend on.
    fn emitted_context<'h>(&mut self, step: &'h Step) -> FxEvalContext<'h> {
        let seed = self.random.next_u32() | 1;
        let context = self.context(&*step.host);
        FxEvalContext { seed, emission_time: context.active_time, ..context }
    }

    /// False if there are too many.
    fn emit_particle(&mut self, config: &FxConfigDef, step: &mut Step) -> bool {
        if step.context.counts.particles >= step.context.max_particles {
            return false;
        }
        let context = &self.emitted_context(step);
        let origin = self.origin(config, context);
        let direction = self.spread(config, context, origin.direction);
        let is_attached = config.particle_attachment != 0;
        let (position, direction) = match (is_attached, origin.is_global) {
            (true, true) => (origin.position, self.direction_to_local(direction)),
            (true, false) => (origin.position, direction),
            (false, true) => (transform(origin.position, &self.world), direction),
            (false, false) => {
                (transform(origin.position, &self.world), normalize_or_z(transform_normal(direction, &self.world)))
            }
        };
        let velocity = if config.particle_move == FxMoveKind::Acceleration {
            direction * scalar(&config.particle_speed, context, 0.0)
        } else {
            Vector3::ZERO
        };
        self.particles.push(FxParticle {
            position,
            direction,
            velocity,
            gravity_velocity: Vector3::ZERO,
            force_velocity: Vector3::ZERO,
            is_attached,
            age: 0.0,
            duration: scalar(&config.particle_duration, context, -1.0),
            emission_time: context.emission_time,
            seed: context.seed,
            trail: None,
        });
        step.context.counts.particles += 1;
        true
    }

    /// Emits all children, or one that is picked by the weights. False if there are far too many nodes.
    fn emit_node(&mut self, config: &FxConfigDef, step: &mut Step, new_children: &mut Vec<Node>) -> bool {
        let def = std::sync::Arc::clone(&self.def);
        let is_full = |step: &Step| step.context.counts.nodes >= step.context.max_nodes;
        if is_full(step) {
            // The random numbers below are drawn all the same
            if step.context.node_tries == 0 {
                return false;
            }
            step.context.node_tries -= 1;
        }

        let context = &self.emitted_context(step);
        let origin = self.origin(config, context);
        let local = if origin.is_global { self.direction_to_local(origin.direction) } else { origin.direction };
        let direction = self.spread(config, context, local);
        // Its Z axis is the direction it is emitted in
        let spawn_frame = translate(&look_along(direction), origin.position);

        let picked = match config.select_weights.as_deref() {
            None | Some([]) => &def.children[..],
            Some(weights) => {
                let index = self.pick(&weights[..weights.len().min(def.children.len())]);
                def.children.get(index..=index).unwrap_or_default()
            }
        };
        for child in picked {
            if is_full(step) {
                step.context.counts.node_cap_hits += 1;
                break;
            }
            let mut node = Self::new(child, self.random.next_u32(), step.context);
            node.spawn_frame = spawn_frame;
            new_children.push(node);
        }
        true
    }

    /// The index of a random weight, where a larger one is more likely.
    fn pick(&mut self, weights: &[i32]) -> usize {
        // C#'s sum wraps, too
        let sum = weights.iter().fold(0i32, |sum, &weight| sum.wrapping_add(weight.max(0)));
        if sum <= 0 {
            return 0;
        }
        let mut left = (self.random.unit() * sum as f32) as i32;
        let index = weights.iter().position(|&weight| {
            left = left.wrapping_sub(weight.max(0));
            left < 0
        });
        index.unwrap_or(0)
    }

    /// A random point of the emitter. The order in which the random numbers are drawn matters.
    fn origin(&mut self, config: &FxConfigDef, context: &FxEvalContext) -> Origin {
        let distribution = scalar(&config.shape_distribution, context, 0.0);
        let radius = || scalar(&config.shape_radius, context, 0.0);
        let size_x = || scalar(&config.shape_size_x, context, 0.0);
        let size_y = || scalar(&config.shape_size_y, context, 0.0);
        let (position, own_direction) = match config.shape {
            FxShapeKind::Point => (Vector3::ZERO, Vector3::UNIT_Z),
            FxShapeKind::Disk => {
                let radius = radius() * distribute(self.random.unit().sqrt(), distribution);
                let (sin, cos) = (self.random.unit() * TAU).sin_cos();
                (Vector3::new(cos * radius, sin * radius, 0.0), Vector3::UNIT_Z)
            }
            FxShapeKind::Rectangle => {
                let (x, y) = (self.random.signed(), self.random.signed());
                let x = size_x() / 2.0 * sign(x) * distribute(x.abs(), distribution);
                let y = size_y() / 2.0 * sign(y) * distribute(y.abs(), distribution);
                (Vector3::new(x, y, 0.0), Vector3::UNIT_Z)
            }
            FxShapeKind::Sphere => {
                let direction = self.random_direction();
                let inside = if config.emit_inside { self.random.unit().cbrt() } else { 1.0 };
                // Its direction can't be changed
                return Origin { position: direction * (radius() * inside), direction, is_global: false };
            }
            FxShapeKind::Box => {
                let size = Vector3::new(size_x(), size_y(), scalar(&config.shape_size_z, context, 0.0));
                self.box_point(size / 2.0, config.emit_inside)
            }
            FxShapeKind::Cylinder => {
                let inside = if config.emit_inside { self.random.unit().sqrt() } else { 1.0 };
                let radius = radius() * inside;
                let (sin, cos) = (self.random.unit() * TAU).sin_cos();
                let along = self.random.signed() * (scalar(&config.shape_height, context, 0.0) / 2.0);
                let (outwards, axis) = if config.cylinder_y_axis {
                    (Vector3::new(cos, 0.0, sin), Vector3::UNIT_Y)
                } else {
                    (Vector3::new(cos, sin, 0.0), Vector3::UNIT_Z)
                };
                (outwards * radius + axis * along, outwards)
            }
        };
        let (direction, is_global) = match config.direction {
            1 => (Vector3::UNIT_Y, true),
            2 => (-Vector3::UNIT_Y, true),
            3 => (Vector3::UNIT_Z, true),
            4 => (Vector3::UNIT_Y, false),
            5 => (-Vector3::UNIT_Y, false),
            6 => (Vector3::UNIT_Z, false),
            _ => (own_direction, false),
        };
        Origin { position, direction, is_global }
    }

    /// Inside, with a direction along any axis, or on a side, with the direction out of it.
    fn box_point(&mut self, half: Vector3, is_inside: bool) -> (Vector3, Vector3) {
        if is_inside {
            let position = half * random_vector(&mut self.random);
            let axis = match (self.random.unit() * 3.0) as i32 {
                0 => Vector3::UNIT_X,
                1 => Vector3::UNIT_Y,
                _ => Vector3::UNIT_Z,
            };
            return (position, axis * self.random_sign());
        }

        // Larger sides are more likely
        let (x, y, z) = (half.y * half.z, half.x * half.z, half.x * half.y);
        let sum = x + y + z;
        let is_empty = sum <= 0.0;
        let pick = self.random.unit() * if sum > 0.0 { sum } else { 3.0 };
        let sign = self.random_sign();
        let point = random_vector(&mut self.random) * half;
        if pick < if is_empty { 1.0 } else { x } {
            (Vector3 { x: sign * half.x, ..point }, Vector3::UNIT_X * sign)
        } else if pick < if is_empty { 2.0 } else { x + y } {
            (Vector3 { y: sign * half.y, ..point }, Vector3::UNIT_Y * sign)
        } else {
            (Vector3 { z: sign * half.z, ..point }, Vector3::UNIT_Z * sign)
        }
    }

    fn random_sign(&mut self) -> f32 {
        if self.random.unit() < 0.5 {
            -1.0
        } else {
            1.0
        }
    }

    fn random_direction(&mut self) -> Vector3 {
        let z = self.random.signed();
        let (sin, cos) = (self.random.unit() * TAU).sin_cos();
        let radius = max(1.0 - z * z, 0.0).sqrt();
        Vector3::new(radius * cos, radius * sin, z)
    }

    /// A random direction in a cone or pyramid around another.
    fn spread(&mut self, config: &FxConfigDef, context: &FxEvalContext, direction: Vector3) -> Vector3 {
        let distribution = scalar(&config.spread_distribution, context, 0.0);
        let angle = |value| scalar(value, context, 30.0);
        match config.spread {
            FxSpreadKind::None => direction,
            FxSpreadKind::Circular | FxSpreadKind::Elliptical => {
                let around = self.random.unit() * TAU;
                let most = if config.spread == FxSpreadKind::Circular {
                    angle(&config.spread_angle)
                } else {
                    ellipse(angle(&config.spread_angle_x), angle(&config.spread_angle_y), around)
                };
                let tilt = most * RADIANS * distribute(self.random.unit().sqrt(), distribution);
                let (u, v) = perpendicular(direction);
                let side = u * around.cos() + v * around.sin();
                normalize_or_z(direction * tilt.cos() + side * tilt.sin())
            }
            FxSpreadKind::Rectangular => {
                let (x, y) = (self.random.signed(), self.random.signed());
                let tilt = |most: f32, random: f32| {
                    let angle = most * sign(random) * distribute(random.abs(), distribution);
                    (angle.clamp(-89.0, 89.0) * RADIANS).tan()
                };
                let (u, v) = perpendicular(direction);
                let (tilt_x, tilt_y) = (tilt(angle(&config.spread_angle_x), x), tilt(angle(&config.spread_angle_y), y));
                normalize_or_z(direction + u * tilt_x + v * tilt_y)
            }
        }
    }
}

/// `(int)MathF.Round` of C#.
fn round(value: f32) -> i32 {
    value.round_ties_even() as i32
}

/// `MathF.Sign` of C#: 0 for 0.
fn sign(value: f32) -> f32 {
    if value == 0.0 {
        0.0
    } else {
        value.signum()
    }
}

/// Moves an even random number to 0 for a distribution of 1, and to 1 for one of -1.
fn distribute(value: f32, distribution: f32) -> f32 {
    if distribution > 0.0 {
        value * max(1.0 - distribution, 0.0)
    } else if distribution < 0.0 {
        value + (1.0 - value) * min(-distribution, 1.0)
    } else {
        value
    }
}

/// The radius of an ellipse at an angle.
fn ellipse(a: f32, b: f32, angle: f32) -> f32 {
    let (x, y) = (angle.cos() / max(a, 1e-4), angle.sin() / max(b, 1e-4));
    1.0 / (x * x + y * y).sqrt()
}

/// Two directions that are at right angles to another and to each other.
fn perpendicular(direction: Vector3) -> (Vector3, Vector3) {
    let up = if direction.y.abs() < 0.99 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
    let u = up.cross(direction).normalize();
    (u, direction.cross(u))
}

/// A rotation that takes Z to a direction.
fn look_along(direction: Vector3) -> Matrix4x4 {
    let direction = normalize_or_z(direction);
    let (u, v) = perpendicular(direction);
    from_axes(u, v, direction)
}
