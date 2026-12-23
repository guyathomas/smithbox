use std::sync::Arc;

use sb_io::Vector3;

use super::attack::{AttackDamage, AttackDefinition};
use super::definition::{flags, Ignored};
use super::math;
use super::simulation::SAMPLE_TIME;

flags! {
    /// Reasons that a simulation doesn't match the row exactly.
    Warnings {
        PROJECTILE_LIMIT = 1,
        TIME_LIMIT = 2,
        MISSING_ROW = 4,
        SELF_REFERENCE = 8,
        ABSORBED_CONDITION = 32,
    }
}

/// What fired a bullet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Root,
    /// Another one, as it ended.
    Chain,
    /// Another one, as it flew.
    Interval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Expired,
    HitWall,
    HitGround,
    HitTarget,
    TimeLimit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub time: f32,
    pub position: Vector3,
}

/// A bullet landing a hit on the target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageEvent {
    pub time: f32,
    /// Index in [`SimulationResult::tracks`].
    pub track: usize,
    pub attack: AttackDefinition,
    /// How much of each type of damage is left, from 1 down to 0, for bullets that lose damage past their range.
    pub rates: AttackDamage,
}

impl DamageEvent {
    pub fn flat(&self) -> AttackDamage {
        self.attack.flat.scale(self.rates)
    }

    pub fn correction(&self) -> AttackDamage {
        self.attack.correction.scale(self.rates)
    }
}

/// The recorded flight of a single bullet.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectileTrack {
    pub row_id: i32,
    pub name: Option<Arc<str>>,
    pub origin: Origin,
    /// The bullet that fired it, as an index in [`SimulationResult::tracks`].
    pub parent: Option<usize>,
    /// How many bullets down the chain from the one fired it is.
    pub generation: usize,
    pub radius: f32,
    pub radius_max: f32,
    pub spread_time: f32,
    pub attack: Option<AttackDefinition>,
    pub spawn_time: f32,
    pub end_time: f32,
    pub end: End,
    /// Whether the bullet ended without creating the bullets chained to it.
    pub chain_withheld: bool,
    /// Never empty. [`SAMPLE_TIME`] apart, but for the first and the last ones.
    pub samples: Vec<Sample>,
}

impl ProjectileTrack {
    pub fn is_active(&self, time: f32) -> bool {
        time >= self.spawn_time && time <= self.end_time
    }

    pub fn radius_at(&self, time: f32) -> f32 {
        if self.spread_time <= 0.0 {
            return self.radius_max;
        }
        let amount = math::clamp((time - self.spawn_time) / self.spread_time, 0.0, 1.0);
        math::lerp(self.radius, self.radius_max, amount)
    }

    pub fn position_at(&self, time: f32) -> Vector3 {
        let samples = &self.samples;
        if samples.len() < 2 {
            return samples[0].position;
        }
        let last = samples.len() - 1;
        // Samples are evenly spaced except for the last, so this lands on the right one or just before it
        let mut after = (((time - self.spawn_time) / SAMPLE_TIME) as usize).clamp(1, last);
        while after < last && samples[after].time < time {
            after += 1;
        }
        let (from, to) = (samples[after - 1], samples[after]);
        let span = to.time - from.time;
        if span > 0.0 {
            from.position.lerp(to.position, math::clamp((time - from.time) / span, 0.0, 1.0))
        } else {
            to.position
        }
    }
}

/// Everything that a simulation recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct SimulationResult {
    /// In the order that the bullets were fired.
    pub tracks: Vec<ProjectileTrack>,
    /// In the order of time.
    pub damage: Vec<DamageEvent>,
    /// When the last bullet ends, in seconds.
    pub duration: f32,
    pub warnings: Warnings,
    pub ignored: Ignored,
    /// The corners of the box around everything, with the wall and the target.
    pub bounds_min: Vector3,
    pub bounds_max: Vector3,
}
