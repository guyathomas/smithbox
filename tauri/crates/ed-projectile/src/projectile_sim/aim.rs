//! Where bullets start and what they turn towards.

use sb_io::{Quaternion, Vector3};

use super::definition::{BulletDefinition, EmitPosition};
use super::math;
use super::simulation::{flatten, level, normalize, ActiveShot, Simulation, EPSILON};

/// A direction with more of Y than this counts as straight up or down.
const VERTICAL_LIMIT: f32 = 0.999;

/// How a howitzer reaches the target.
pub(super) struct Lob {
    /// The level direction towards the target.
    pub level: Vector3,
    /// The elevation in degrees.
    pub angle: f32,
    /// The speed to fire at.
    pub speed: f32,
}

/// Turns a direction towards another one, by at most an angle in radians.
pub(super) fn turn_towards(from: Vector3, to: Vector3, max_angle: f32) -> Vector3 {
    if to.length_squared() < EPSILON {
        return from;
    }
    let from = from.normalize();
    let to = to.normalize();
    if math::clamp(from.dot(to), -1.0, 1.0).acos() <= max_angle {
        return to;
    }
    let mut axis = from.cross(to);
    // Straight away from it there is no one way to turn, so it turns over the top
    if axis.length_squared() < EPSILON {
        axis = from.cross(if from.y.abs() < VERTICAL_LIMIT { Vector3::UNIT_Y } else { Vector3::UNIT_Z });
    }
    from.rotate(Quaternion::from_axis_angle(axis.normalize(), max_angle)).normalize()
}

/// Turns away from a direction, with left and right and up and down being relative to that direction. Adding to its yaw and
/// pitch instead would do nothing for a bullet pointing straight down, as yaw only spins it on the spot, and a whole fan
/// would end up in a line.
pub(super) fn rotate_from(forward: Vector3, yaw: f32, pitch: f32) -> Vector3 {
    // Pointing straight up or down leaves the top of the bullet towards the shooter's back or front
    let reference = if forward.y.abs() < VERTICAL_LIMIT {
        Vector3::UNIT_Y
    } else if forward.y > 0.0 {
        -Vector3::UNIT_Z
    } else {
        Vector3::UNIT_Z
    };
    let right = reference.cross(forward).normalize();
    let up = forward.cross(right);
    let local = Vector3::new(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos());
    right * local.x + up * local.y + forward * local.z
}

impl Simulation<'_> {
    /// Works out where a bullet begins. Anything that goes by the target falls back on the source when there isn't one, which
    /// is also what the game does.
    pub(super) fn start(
        &mut self,
        definition: &BulletDefinition,
        source: Vector3,
        forward: Vector3,
        time: f32,
    ) -> Vector3 {
        let settings = self.settings;
        let target = if settings.simulate_target { settings.target_position_at(time) } else { source };
        match definition.emit_position {
            EmitPosition::AROUND_SOURCE => level(self.point_around(source, definition)),
            EmitPosition::ABOVE_SOURCE => source + Vector3::UNIT_Y * settings.emit_height,
            EmitPosition::TARGET => target,
            EmitPosition::AROUND_TARGET => self.point_around(target, definition),
            EmitPosition::BEHIND_TARGET => {
                let away = if settings.simulate_target {
                    flatten(target - source, forward)
                } else {
                    -flatten(forward, Vector3::UNIT_Z)
                };
                target + Vector3::UNIT_Y * settings.behind_target_height + away * settings.behind_target_distance
            }
            _ => source,
        }
    }

    /// Picks a point around a position, spread evenly over the whole circle.
    fn point_around(&mut self, position: Vector3, definition: &BulletDefinition) -> Vector3 {
        let radius = definition.emit_radius.unwrap_or(self.settings.fixed_emit_radius);
        let distance = radius * self.random.next_f32().sqrt();
        let angle = self.random.next_f32() * std::f32::consts::TAU;
        position + Vector3::new(angle.sin(), 0.0, angle.cos()) * distance
    }

    /// Where a bullet aims when it's fired: the target, and ahead of where the target is going when the row predicts it.
    /// `raise` adds `targetYOffsetRange`.
    pub(super) fn aim_point(&self, definition: &BulletDefinition, start: Vector3, time: f32, raise: bool) -> Vector3 {
        let settings = self.settings;
        let mut target = settings.target_position_at(time);
        if definition.leads_target && settings.is_target_moving() {
            let speed = math::max(definition.initial_speed, 1.0);
            // Twice is enough for the time of flight to settle
            for _ in 0..2 {
                target = settings.target_position_at(time + start.distance(target) / speed);
            }
        }
        if raise {
            target + Vector3::UNIT_Y * definition.homing_height_offset
        } else {
            target
        }
    }

    /// The howitzer, as eldenring.exe 1403ACC20 solves it. At its own speed, a bullet takes whichever of the two elevations
    /// that reach the target is nearest its row's angle, inside the row's limits. If neither fits, it takes the angle with
    /// the longest reach (halfway between the target and straight up, inside the limits) and the speed that angle needs,
    /// inside the row's speed limits.
    pub(super) fn solve_howitzer(&self, definition: &BulletDefinition, start: Vector3, time: f32) -> Option<Lob> {
        let offset = self.aim_point(definition, start, time, false) - start;
        let dx = level(offset).length();
        let dy = offset.y;
        if dx < EPSILON {
            return None;
        }
        let level = level(offset) / dx;

        let limits = (definition.howitzer_angle_min, definition.howitzer_angle_max);
        let min = math::clamp(math::min(limits.0, limits.1), -90.0, 90.0);
        let max = math::clamp(math::max(limits.0, limits.1), -90.0, 90.0);
        let preferred = definition.angle_x;
        let g = definition.gravity_in_range;
        let v0 = definition.initial_speed;
        if g.abs() < EPSILON {
            return Some(Lob { level, angle: math::clamp(preferred, min, max), speed: v0 });
        }

        // The two elevations that reach the target at the bullet's own speed
        let v2 = v0 * v0;
        let discriminant = v2 * v2 - g * (g * dx * dx + 2.0 * dy * v2);
        if discriminant >= 0.0 {
            let root = discriminant.sqrt();
            let mut closest = f32::MAX;
            let mut found = None;
            for tangent in [(v2 + root) / (g * dx), (v2 - root) / (g * dx)] {
                let angle = math::degrees(tangent.atan());
                if angle >= min && angle <= max && (angle - preferred).abs() < closest {
                    closest = (angle - preferred).abs();
                    found = Some(angle);
                }
            }
            if let Some(angle) = found {
                return Some(Lob { level, angle, speed: v0 });
            }
        }

        // Out of reach at that speed: the angle with the longest reach, and the speed it needs
        let elevation = math::degrees(dy.atan2(dx));
        let angle = math::clamp(elevation / 2.0 + 45.0, min, max);
        let tan = math::radians(angle).tan();
        let climb = dx * tan - dy;
        let needed = if climb > 0.0 { g * dx * dx * (1.0 + tan * tan) / (2.0 * climb) } else { -1.0 };
        let max_speed = Some(definition.howitzer_speed_max).filter(|speed| *speed > 0.0 && *speed != f32::MAX);
        let speed = if needed > 0.0 {
            math::min(needed.sqrt(), max_speed.unwrap_or(f32::MAX))
        } else {
            max_speed.unwrap_or(v0)
        };
        Some(Lob { level, angle, speed: math::max(speed, definition.howitzer_speed_min) })
    }

    /// Turns the bullet towards the target, within a cone of its homing rate. Nothing is aimed high to make up for gravity,
    /// so a heavy bullet can still drop short of the point it turns towards.
    pub(super) fn home(&self, shot: &mut ActiveShot, step_time: f32) {
        let definition = &shot.definition;
        if shot.homing_stopped
            || shot.age < definition.homing_begin_time
            || shot.travelled < definition.homing_begin_distance
            || definition.homing_rate <= 0.0
        {
            return;
        }
        let ahead = definition.no_lock_target_distance;
        let ahead = if ahead < 0.0 { definition.range } else { ahead };
        if !self.settings.simulate_target && ahead <= 0.0 {
            return;
        }

        // With nothing locked on, a homing bullet also locks on to a virtual point
        let aim = if self.settings.simulate_target {
            self.settings.target_position_at(self.time)
        } else {
            shot.fired_from + shot.aim * ahead
        };
        let to_target = aim + shot.aim_offset - shot.position;
        let distance = to_target.length();
        // A bullet can start on top of the target, which leaves nothing to aim at for now
        if distance < EPSILON {
            return;
        }
        let end = definition.homing_end_distance;
        if distance <= definition.homing_stop_range || end > 0.0 && shot.travelled >= end {
            shot.homing_stopped = true;
            return;
        }

        let wanted = to_target / distance;
        // A turn starts from where the bullet is going, fall included
        let heading = normalize(shot.velocity, shot.direction);
        let stop_angle = definition.homing_stop_angle;
        if stop_angle > 0.0 && math::degrees(math::clamp(heading.dot(wanted), -1.0, 1.0).acos()) > stop_angle {
            shot.homing_stopped = true;
            return;
        }

        // Straight towards the target, by at most the rate in any direction (eldenring.exe 140398280). Turning only costs the
        // bullet its heading, not the speed it has
        shot.direction = turn_towards(heading, wanted, math::radians(definition.homing_rate) * step_time);
        shot.velocity = shot.direction * shot.velocity.length();
    }
}
