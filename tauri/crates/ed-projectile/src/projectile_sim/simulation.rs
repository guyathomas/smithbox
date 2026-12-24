//! The flight of bullets, step by step (`ProjectileSimulation.cs`). The order of all arithmetic, and that of the random
//! numbers, is that of C#, so that both give the same flight for a seed.

use std::collections::HashMap;
use std::sync::Arc;

use sb_io::Vector3;
use sb_settings::settings::{CastOrientation, ImpactSurface};

use super::attack::AttackDamage;
use super::definition::{BulletDefinition, ChainCondition, ChildPosture, EmitPosition, Ignored};
use super::hits::{allows_chain, reach, Impact};
use super::math;
use super::queue::Queue;
use super::result::{DamageEvent, End, Origin, ProjectileTrack, Sample, SimulationResult, Warnings};
use super::settings::SimulationSettings;
use sb_io::random::Random;

/// How long a simulation can last, in seconds.
pub const DURATION_LIMIT: f32 = 60.0;
/// How many bullets it can have.
pub const PROJECTILE_LIMIT: usize = 512;
/// The time between two samples of a bullet's position.
pub const SAMPLE_TIME: f32 = STEP_TIME * STEPS_PER_SAMPLE as f32;

const STEP_TIME: f32 = 1.0 / 60.0;
const STEPS_PER_SAMPLE: u32 = 2;

pub(super) const EPSILON: f32 = 0.0001;

/// A bullet stopped by the target sits at the very edge of its reach.
const REACH_TOLERANCE: f32 = 0.01;

/// How often bullets can create others as they fly. A row that waits for a time long before its start does so once a step
/// for all of it, for which C# hangs.
const EMISSION_LIMIT: u32 = 4_000_000;

/// Flies a bullet and everything it creates, recording the lot so that it can be played back afterwards. Bullets fly along
/// the +Z axis from above the origin, with Y being up. This isn't the game's own code: the params only describe bullets, so
/// how the fields combine is worked out from how the game's data uses them.
///
/// `roots` are the IDs of the bullets that are fired together, and `lookup` finds a bullet by its ID. It is asked once for
/// each.
pub fn run(
    roots: &[i32],
    mut lookup: impl FnMut(i32) -> Option<BulletDefinition>,
    settings: &SimulationSettings,
) -> SimulationResult {
    let origin = Vector3::new(0.0, settings.launch_height, 0.0);
    let simulation = Simulation {
        lookup: &mut lookup,
        settings,
        random: Random::new(settings.seed),
        definitions: HashMap::new(),
        pending: Queue::default(),
        active: Vec::new(),
        time: 0.0,
        step: 0,
        emissions: 0,
        result: SimulationResult {
            tracks: Vec::new(),
            damage: Vec::new(),
            duration: 0.0,
            warnings: Warnings::NONE,
            ignored: Ignored::NONE,
            bounds_min: origin,
            bounds_max: origin,
        },
    };
    simulation.run(roots, origin)
}

pub(super) struct Simulation<'a> {
    lookup: &'a mut dyn FnMut(i32) -> Option<BulletDefinition>,
    pub(super) settings: &'a SimulationSettings,
    pub(super) random: Random,
    definitions: HashMap<i32, Option<Arc<BulletDefinition>>>,
    /// By the time they are due.
    pending: Queue<PendingShot>,
    active: Vec<ActiveShot>,
    pub(super) time: f32,
    step: u32,
    emissions: u32,
    result: SimulationResult,
}

struct PendingShot {
    definition: Arc<BulletDefinition>,
    position: Vector3,
    direction: Vector3,
    aim: Vector3,
    speed: Option<f32>,
    origin: Origin,
    parent: Option<usize>,
    generation: usize,
}

pub(super) struct ActiveShot {
    pub definition: Arc<BulletDefinition>,
    /// Index of its track.
    pub track: usize,
    pub position: Vector3,
    pub direction: Vector3,
    /// As fired, since `position` and `direction` move on. `aim` leaves out the row's own launch angle.
    pub fired_from: Vector3,
    pub aim: Vector3,
    /// The direction it was fired in, which `external_force` pushes along.
    pub shoot_direction: Vector3,
    /// One vector, so a turn swings the fall with it and a limit caps the whole.
    pub velocity: Vector3,
    pub age: f32,
    pub travelled: f32,
    pub life: f32,
    /// With the shooter's multipliers.
    pub range: f32,
    pub next_interval: f32,
    pub interval_count: i32,
    pub aim_offset: Vector3,
    pub homing_stopped: bool,
    pub next_damage_time: f32,
    /// How much of its damage is left.
    pub damage_rates: AttackDamage,
    /// Whether its chained bullets were already launched, by touching the map.
    pub chained: bool,
}

/// What bullets are fired from.
struct Source {
    time: f32,
    position: Vector3,
    forward: Vector3,
    /// In place of the row's.
    speed: Option<f32>,
    origin: Origin,
    parent: Option<usize>,
    generation: usize,
}

/// The value made level, or `fallback` if nothing is left of it.
pub(super) fn flatten(direction: Vector3, fallback: Vector3) -> Vector3 {
    normalize(level(direction), fallback)
}

pub(super) fn level(direction: Vector3) -> Vector3 {
    Vector3 { y: 0.0, ..direction }
}

pub(super) fn normalize(value: Vector3, fallback: Vector3) -> Vector3 {
    if value.length_squared() > EPSILON {
        value.normalize()
    } else {
        fallback
    }
}

impl Simulation<'_> {
    fn run(mut self, roots: &[i32], origin: Vector3) -> SimulationResult {
        let forward = match self.settings.orientation {
            CastOrientation::Down => -Vector3::UNIT_Y,
            CastOrientation::Up => Vector3::UNIT_Y,
            _ => Vector3::UNIT_Z,
        };
        for id in roots {
            let Some(root) = self.definition(*id) else {
                self.result.warnings.add(Warnings::MISSING_ROW);
                continue;
            };
            // The emitter fires the volley again every shootInterval for as long as it lasts
            let duration = self.settings.emitter_duration;
            let batches = if root.batch_interval > 0.0 && duration > 0.0 {
                ((duration / root.batch_interval + EPSILON).floor() as i32).saturating_add(1)
            } else {
                1
            };
            for batch in 0..batches {
                let time = batch as f32 * root.batch_interval;
                let source = Source {
                    time,
                    position: origin,
                    forward,
                    speed: None,
                    origin: Origin::Root,
                    parent: None,
                    generation: 0,
                };
                if !self.fire(&root, source) {
                    // Nor do the others fit
                    break;
                }
            }
        }

        while (!self.active.is_empty() || !self.pending.is_empty()) && self.time < DURATION_LIMIT {
            self.spawn_due_shots();
            self.time += STEP_TIME;
            self.step += 1;

            // Spawning waits for the next step, so that this can't grow while it runs
            let mut active = std::mem::take(&mut self.active);
            for index in (0..active.len()).rev() {
                if !self.advance(&mut active[index]) {
                    active.remove(index);
                }
            }
            self.active = active;
        }

        if !self.active.is_empty() || !self.pending.is_empty() {
            self.result.warnings.add(Warnings::TIME_LIMIT);
        }
        for shot in std::mem::take(&mut self.active) {
            self.end_track(&shot, End::TimeLimit);
        }

        let settings = self.settings;
        if settings.simulate_wall {
            self.include(Vector3::new(-settings.wall_width / 2.0, 0.0, settings.wall_distance));
            self.include(Vector3::new(settings.wall_width / 2.0, settings.wall_height, settings.wall_distance));
        }
        if settings.simulate_target {
            let range = if settings.is_target_moving() { settings.target_range } else { 0.0 };
            let reach = Vector3::splat(settings.target_radius + range);
            self.include(settings.target_position - reach);
            self.include(settings.target_position + reach);
        }
        self.result.duration = self.result.tracks.iter().map(|track| track.end_time).fold(0.0, f32::max);
        self.result
    }

    /// Queues the volleys of a bullet. `false` when there are too many bullets.
    fn fire(&mut self, definition: &Arc<BulletDefinition>, source: Source) -> bool {
        let Source { time, position, mut forward, speed, origin, parent, generation } = source;
        let settings = self.settings;

        // These are only out of reach for want of a target, or of something to aim at
        self.result.ignored.add(definition.ignored.without(if settings.simulate_target {
            Ignored(Ignored::HOMING.0 | Ignored::EMIT_POSITION.0 | Ignored::ARC.0)
        } else if definition.no_lock_target_distance != 0.0 {
            Ignored::HOMING
        } else {
            Ignored::NONE
        }));

        let is_root = origin == Origin::Root;
        // A bullet set to be level when created is levelled from the cast too
        if is_root && definition.posture == Some(ChildPosture::HORIZONTAL) {
            forward = flatten(forward, Vector3::UNIT_Z);
        }

        // The emitter's shot angles only apply to bullets that start at the shooter, or above it. Bullets created by other
        // bullets are left with theirs, as the rows that use them suggest
        let has_angles =
            !is_root || [EmitPosition::SOURCE, EmitPosition::ABOVE_SOURCE].contains(&definition.emit_position);

        for volley in 0..definition.volley_count {
            for shot in 0..definition.shots_per_volley {
                if self.result.tracks.len() + self.pending.len() >= PROJECTILE_LIMIT {
                    self.result.warnings.add(Warnings::PROJECTILE_LIMIT);
                    return false;
                }

                let (volley, shot) = (volley as f32, shot as f32);
                let (mut base_y, mut base_x, mut fan_y, mut fan_x) = (0.0, 0.0, 0.0, 0.0);
                if has_angles {
                    (base_y, base_x) = (definition.angle_y, definition.angle_x);
                    fan_y = volley * definition.volley_angle_y + shot * definition.shot_angle_y;
                    fan_x = volley * definition.volley_angle_x + shot * definition.shot_angle_x;
                }
                let mut angle_y = base_y + fan_y + self.spread(definition.angle_y_random);
                let mut angle_x = base_x + fan_x + self.spread(definition.angle_x_random);

                let due = time + volley * definition.volley_interval;
                let start = self.start(definition, position, forward, due);
                let mut facing = forward;
                if definition.emit_position == EmitPosition::BEHIND_TARGET && settings.simulate_target {
                    // So that its angles carry it back towards the target
                    facing = flatten(settings.target_position_at(due) - start, forward);
                }
                let mut shot_speed = speed;

                // The emitter turns towards the target first, as far as the row lets it
                if is_root && settings.simulate_target && definition.lock_angle > 0.0 {
                    let to_target = self.aim_point(definition, start, due, true) - start;
                    facing = super::aim::turn_towards(facing, to_target, math::radians(definition.lock_angle));
                }
                if definition.howitzer && settings.simulate_target {
                    if let Some(lob) = self.solve_howitzer(definition, start, due) {
                        // The solved elevation replaces the row's, and the fan and spread still apply on top
                        facing = lob.level;
                        angle_y = fan_y + self.spread(definition.angle_y_random);
                        angle_x = lob.angle + fan_x + self.spread(definition.angle_x_random);
                        shot_speed = Some(lob.speed);
                    }
                }

                let direction = super::aim::rotate_from(facing, math::radians(angle_y), math::radians(angle_x));
                let shot = PendingShot {
                    definition: definition.clone(),
                    position: start,
                    direction,
                    aim: facing,
                    speed: shot_speed,
                    origin,
                    parent,
                    generation,
                };
                self.pending.push(due, shot);
            }
        }
        true
    }

    fn spawn_due_shots(&mut self) {
        while self.pending.first().is_some_and(|due| due <= self.time + EPSILON) {
            let Some(shot) = self.pending.pop() else { break };
            let definition = shot.definition;
            self.include(shot.position);
            self.result.tracks.push(ProjectileTrack {
                row_id: definition.row_id,
                name: definition.name.clone(),
                origin: shot.origin,
                parent: shot.parent,
                generation: shot.generation,
                radius: definition.radius,
                radius_max: definition.radius_max,
                spread_time: definition.spread_time,
                attack: definition.attack,
                spawn_time: self.time,
                end_time: 0.0,
                end: End::Expired,
                chain_withheld: false,
                samples: vec![Sample { time: self.time, position: shot.position }],
            });

            // Each of these draws random numbers, in this order
            let life = self.life(&definition);
            let next_interval = definition.interval_wait + self.interval(&definition);
            let offset = definition.homing_offset;
            let spread = Vector3::new(self.spread(offset), self.spread(offset), self.spread(offset));

            self.active.push(ActiveShot {
                track: self.result.tracks.len() - 1,
                position: shot.position,
                direction: shot.direction,
                fired_from: shot.position,
                aim: shot.aim,
                shoot_direction: shot.direction,
                velocity: shot.direction * shot.speed.unwrap_or(definition.initial_speed),
                age: 0.0,
                travelled: 0.0,
                life,
                range: self.range(&definition),
                next_interval,
                interval_count: 0,
                aim_offset: Vector3::UNIT_Y * definition.homing_height_offset + spread,
                homing_stopped: false,
                next_damage_time: 0.0,
                damage_rates: AttackDamage::ONE,
                chained: false,
                definition,
            });
        }
    }

    fn life(&mut self, definition: &BulletDefinition) -> f32 {
        if definition.life < 0.0 {
            return f32::MAX;
        }
        // The random range only ever adds to the life
        definition.life + self.random.next_f32() * math::max(0.0, definition.life_random)
    }

    /// The distance past which a bullet uses its out-of-range gravity and acceleration, and loses damage: scaled by the
    /// weapon, and by `spBulletDistUpRate` while the shooter has its effect.
    fn range(&self, definition: &BulletDefinition) -> f32 {
        let up = if self.settings.distance_up_effect { definition.distance_up_rate } else { 1.0 };
        definition.range * self.settings.distance_scale * up
    }

    fn interval(&mut self, definition: &BulletDefinition) -> f32 {
        // A few rows have these the wrong way around
        let min = math::min(definition.interval_min, definition.interval_max);
        let max = math::max(definition.interval_min, definition.interval_max);
        min + (max - min) * self.random.next_f32()
    }

    /// Up to `range` to either side.
    pub(super) fn spread(&mut self, range: f32) -> f32 {
        if range > 0.0 {
            (self.random.next_f32() * 2.0 - 1.0) * range
        } else {
            0.0
        }
    }

    /// Moves a bullet by one step. `false` once it has ended.
    fn advance(&mut self, shot: &mut ActiveShot) -> bool {
        let definition = shot.definition.clone();
        shot.age += STEP_TIME;

        // For the howitzer, which moves by the average of this step's velocity and the last
        let previous_velocity = shot.velocity;

        self.home(shot, STEP_TIME);

        // Out of range once it has gone past it
        let in_range = shot.travelled <= shot.range;
        let (accel, gravity) = if in_range {
            (definition.accel_in_range, definition.gravity_in_range)
        } else {
            (definition.accel_out_range, definition.gravity_out_range)
        };

        // Once a frame rather than per second, along the way it was fired with the height taken out (not normalized), and
        // only ever forward
        if definition.external_force > 0.0 {
            shot.velocity += level(shot.shoot_direction) * definition.external_force;
        }
        if shot.age >= definition.accel_start_time && shot.age < definition.accel_end_time {
            // Along the way it is going, not the way it points: gravity pulls those apart
            shot.velocity += normalize(shot.velocity, shot.direction) * (accel * STEP_TIME);
        }
        if shot.age >= definition.gravity_start_time {
            shot.velocity -= Vector3::UNIT_Y * (gravity * STEP_TIME);
        }

        // Limits hold every step, and rows can start outside of them. The minimum is checked first, and a maximum of 0 stops
        // the bullet
        let speed = shot.velocity.length();
        let limit =
            if speed < definition.min_speed { definition.min_speed } else { math::min(speed, definition.max_speed) };
        if limit != speed {
            shot.velocity = normalize(shot.velocity, shot.direction) * limit;
        }

        // Past its range, each type of damage drops by its own percentage per second
        if !in_range && !definition.damage_falloff.is_zero() {
            let step = definition.damage_falloff.scale(AttackDamage::splat(STEP_TIME));
            shot.damage_rates = shot.damage_rates.reduce(step);
        }

        let velocity = if definition.howitzer { (previous_velocity + shot.velocity) / 2.0 } else { shot.velocity };
        let next = shot.position + velocity * STEP_TIME;
        let radius = self.result.tracks[shot.track].radius_at(self.time);

        if let Some(impact) = self.find_impact(&definition, shot.position, next, radius) {
            let contact = shot.position.lerp(next, impact.progress);
            shot.position = contact;
            self.include(contact);
            self.sample(shot);
            self.deal_damage(shot, radius);
            self.end_track(shot, impact.end);

            // The bullet stops with its edge touching, which leaves what it hit that far from its center
            let reach = if impact.end == End::HitTarget { reach(&definition, radius) } else { radius };
            self.chain(shot, Some((impact, contact - impact.normal * reach)));
            return false;
        }

        shot.travelled += shot.position.distance(next);
        shot.position = next;
        self.include(next);
        self.deal_damage(shot, radius);
        self.touch_map(shot, radius);

        if shot.age + EPSILON >= shot.life {
            self.sample(shot);
            self.end_track(shot, End::Expired);
            self.chain(shot, None);
            return false;
        }
        if self.step.is_multiple_of(STEPS_PER_SAMPLE) {
            self.sample(shot);
        }
        self.emit(shot);
        true
    }

    /// Anything in reach counts, as an explosion can hurt the target without moving towards it.
    fn deal_damage(&mut self, shot: &mut ActiveShot, radius: f32) {
        let Some(attack) = shot.definition.attack else { return };
        if !self.settings.simulate_target || self.time < shot.next_damage_time {
            return;
        }
        let reach = reach(&shot.definition, radius) + self.settings.target_radius + REACH_TOLERANCE;
        if shot.position.distance(self.settings.target_position_at(self.time)) > reach {
            return;
        }
        let event = DamageEvent { time: self.time, track: shot.track, attack, rates: shot.damage_rates };
        self.result.damage.push(event);
        let interval = shot.definition.damage_interval;
        shot.next_damage_time = if interval > 0.0 { self.time + interval } else { f32::MAX };
    }

    /// Fires the bullets that a bullet creates as it flies.
    fn emit(&mut self, shot: &mut ActiveShot) {
        let definition = shot.definition.clone();
        // A maximum of 0 is what turns this off
        if definition.interval_children.is_empty() || definition.interval_max <= 0.0 {
            return;
        }
        while shot.age >= shot.next_interval {
            if definition.interval_limit > 0 && shot.interval_count >= definition.interval_limit {
                return;
            }
            if self.emissions >= EMISSION_LIMIT {
                shot.next_interval = f32::MAX;
                return;
            }
            self.emissions += 1;
            shot.interval_count = shot.interval_count.saturating_add(1);
            shot.next_interval += math::max(self.interval(&definition), STEP_TIME);
            self.fire_children(shot, &definition.interval_children, self.time, Origin::Interval, None);
        }
    }

    /// A bullet resting on the ground doesn't move into it, so it never lands, but it does touch the collision floor. For a
    /// chain that only launches on a hit (such as `launchConditionType` 5, a map hit), that touch launches it, once, and the
    /// bullet carries on. Without this, a stationary bullet created where its parent landed could never launch such a
    /// chain.
    fn touch_map(&mut self, shot: &mut ActiveShot, radius: f32) {
        let definition = shot.definition.clone();
        let condition = definition.chain_condition;
        if shot.chained
            || definition.chain_children.is_empty()
            || !self.settings.ground_collision
            || shot.position.y - radius > 0.0
            || allows_chain(condition, None)
            || !allows_chain(condition, Some(self.settings.surface))
        {
            return;
        }
        shot.chained = true;
        let hit = Some((Vector3::UNIT_Y, level(shot.position)));
        let time = self.time + definition.chain_delay;
        self.fire_children(shot, &definition.chain_children, time, Origin::Chain, hit);
    }

    /// Fires the chained bullets of a bullet that has ended: at an impact, with the place that was hit, or without one.
    fn chain(&mut self, shot: &ActiveShot, impact: Option<(Impact, Vector3)>) {
        let definition = shot.definition.clone();
        // Nothing to do, or already launched when it touched the map
        if definition.chain_children.is_empty() || shot.chained {
            return;
        }
        if definition.chain_condition == ChainCondition::ABSORBED {
            self.result.warnings.add(Warnings::ABSORBED_CONDITION);
        }
        let surface: Option<ImpactSurface> = impact.map(|(impact, _)| impact.surface);
        if !allows_chain(definition.chain_condition, surface) {
            self.result.tracks[shot.track].chain_withheld = true;
            return;
        }
        let time = self.time + if impact.is_some() { definition.chain_delay } else { 0.0 };
        let hit = impact.map(|(impact, place)| (impact.normal, place));
        self.fire_children(shot, &definition.chain_children, time, Origin::Chain, hit);
    }

    /// `hit` is the way that the surface is facing, and the place.
    fn fire_children(
        &mut self,
        shot: &ActiveShot,
        children: &[i32],
        time: f32,
        origin: Origin,
        hit: Option<(Vector3, Vector3)>,
    ) {
        for id in children {
            // A lot of rows name themselves here, so it can't be something that the game acts on
            if *id == shot.definition.row_id {
                self.result.warnings.add(Warnings::SELF_REFERENCE);
                continue;
            }
            let Some(child) = self.definition(*id) else {
                self.result.warnings.add(Warnings::MISSING_ROW);
                continue;
            };
            let position = match hit {
                Some((_, place)) if child.emit_position != EmitPosition::PARENT => place,
                _ => shot.position,
            };
            let source = Source {
                time,
                position,
                forward: child_forward(shot, &child, hit.map(|(normal, _)| normal)),
                speed: shot.definition.child_inherits_speed.then(|| shot.velocity.length()),
                origin,
                parent: Some(shot.track),
                generation: self.result.tracks[shot.track].generation + 1,
            };
            self.fire(&child, source);
        }
    }

    fn definition(&mut self, id: i32) -> Option<Arc<BulletDefinition>> {
        let lookup = &mut self.lookup;
        self.definitions.entry(id).or_insert_with(|| lookup(id).map(Arc::new)).clone()
    }

    fn sample(&mut self, shot: &ActiveShot) {
        self.result.tracks[shot.track].samples.push(Sample { time: self.time, position: shot.position });
    }

    fn end_track(&mut self, shot: &ActiveShot, end: End) {
        let track = &mut self.result.tracks[shot.track];
        track.end_time = self.time;
        track.end = end;
        if track.samples.last().is_some_and(|sample| sample.time < self.time) {
            self.sample(shot);
        }
    }

    fn include(&mut self, position: Vector3) {
        self.result.bounds_min = self.result.bounds_min.min(position);
        self.result.bounds_max = self.result.bounds_max.max(position);
    }
}

/// The way that a bullet created by another one points before its angles.
fn child_forward(shot: &ActiveShot, child: &BulletDefinition, normal: Option<Vector3>) -> Vector3 {
    if child.child_aimed_from_owner {
        return Vector3::UNIT_Z;
    }
    // A new bullet is turned by its own posture
    match (child.posture.unwrap_or(ChildPosture::HORIZONTAL), normal) {
        (ChildPosture::HORIZONTAL, _) => flatten(shot.velocity, Vector3::UNIT_Z),
        (ChildPosture::IMPACT, Some(normal)) => normal,
        _ => normalize(shot.velocity, shot.direction),
    }
}
