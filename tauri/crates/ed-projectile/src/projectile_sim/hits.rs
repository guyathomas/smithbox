//! What bullets run into.

use sb_io::Vector3;
use sb_settings::settings::ImpactSurface;

use super::definition::{BulletDefinition, ChainCondition};
use super::math;
use super::result::End;
use super::simulation::{Simulation, EPSILON};

/// Something a bullet ran into while moving.
#[derive(Debug, Clone, Copy)]
pub(super) struct Impact {
    /// How far along the move it happened, from 0 to 1.
    pub progress: f32,
    pub end: End,
    /// What the thing it hit counts as.
    pub surface: ImpactSurface,
    /// The direction that the surface it hit is facing.
    pub normal: Vector3,
}

/// Whether a bullet that has just ended creates its chained bullets. `surface` is what it hit, if it did.
pub fn allows_chain(condition: ChainCondition, surface: Option<ImpactSurface>) -> bool {
    match condition {
        ChainCondition::WATER | ChainCondition::WATER_OR_SWAMP => surface == Some(ImpactSurface::Water),
        // Never held back, despite the name (eldenring.exe 14039DA50)
        ChainCondition::NOT_CHARACTER => true,
        // Any hit on the map or an object, water included, but not a character or running out
        ChainCondition::MAP_ONLY => matches!(surface, Some(ImpactSurface::Map | ImpactSurface::Water)),
        // Documented as only being for hitting a character, but Elden Ring mostly uses it for bullets with several stages of
        // flight, such as Star Shower, where the next stage takes over when one runs out
        ChainCondition::CHARACTER_ONLY => matches!(surface, None | Some(ImpactSurface::Character)),
        ChainCondition::NO_IMPACT => surface.is_none(),
        ChainCondition::IMPACT_ONLY => surface.is_some(),
        ChainCondition::ABSORBED => false,
        _ => true,
    }
}

/// How far from its center a bullet hits, which its attack can raise.
pub(super) fn reach(definition: &BulletDefinition, radius: f32) -> f32 {
    math::max(radius, definition.attack.map_or(0.0, |attack| attack.radius))
}

fn penetrates(definition: &BulletDefinition, surface: ImpactSurface) -> bool {
    match surface {
        ImpactSurface::Map => definition.penetrates_map,
        ImpactSurface::Character => definition.penetrates_character,
        _ => false,
    }
}

impl Simulation<'_> {
    /// Finds the first thing that a move runs into, ignoring anything that the bullet passes through. A stationary bullet
    /// never hits anything, so that an explosion can sit against what created it.
    pub(super) fn find_impact(
        &self,
        definition: &BulletDefinition,
        from: Vector3,
        to: Vector3,
        radius: f32,
    ) -> Option<Impact> {
        let hits = [
            self.hit_ground(from, to, radius),
            self.hit_wall(from, to, radius),
            self.hit_target(from, to, reach(definition, radius)),
        ];
        // isPenetrateMap passes through map pieces and assets, which is what the wall stands in for, but not the collision
        // under them: the ground is that collision, so every bullet lands on it
        let stops = |impact: &Impact| impact.end == End::HitGround || !penetrates(definition, impact.surface);
        hits.into_iter().flatten().filter(stops).reduce(
            |first, impact| {
                if impact.progress < first.progress {
                    impact
                } else {
                    first
                }
            },
        )
    }

    fn hit_ground(&self, from: Vector3, to: Vector3, radius: f32) -> Option<Impact> {
        if !self.settings.ground_collision || to.y >= from.y || from.y < 0.0 || to.y - radius > 0.0 {
            return None;
        }
        let progress = math::clamp((from.y - radius) / (from.y - to.y), 0.0, 1.0);
        Some(Impact { progress, end: End::HitGround, surface: self.settings.surface, normal: Vector3::UNIT_Y })
    }

    fn hit_wall(&self, from: Vector3, to: Vector3, radius: f32) -> Option<Impact> {
        let settings = self.settings;
        let wall = settings.wall_distance;
        if !settings.simulate_wall || to.z <= from.z || from.z > wall || to.z + radius < wall {
            return None;
        }
        let progress = math::clamp((wall - radius - from.z) / (to.z - from.z), 0.0, 1.0);
        let contact = from.lerp(to, progress);
        if contact.x.abs() > settings.wall_width / 2.0 || contact.y < 0.0 || contact.y > settings.wall_height {
            return None;
        }
        Some(Impact { progress, end: End::HitWall, surface: settings.surface, normal: -Vector3::UNIT_Z })
    }

    fn hit_target(&self, from: Vector3, to: Vector3, radius: f32) -> Option<Impact> {
        if !self.settings.simulate_target {
            return None;
        }
        // Where a sphere moving in a line first touches another sphere, as a quadratic in progress
        let step = to - from;
        let target = self.settings.target_position_at(self.time);
        let offset = from - target;
        let reach = radius + self.settings.target_radius;
        let a = step.length_squared();
        let b = offset.dot(step);
        let c = offset.length_squared() - reach * reach;

        // Moving away, which includes the bullets created by a bullet that has just hit the target
        if a <= 0.0 || b >= 0.0 {
            return None;
        }
        let mut progress = 0.0;
        if c > 0.0 {
            let discriminant = b * b - a * c;
            if discriminant < 0.0 {
                return None;
            }
            progress = (-b - discriminant.sqrt()) / a;
            if progress > 1.0 {
                return None;
            }
        }
        let contact = from.lerp(to, progress) - target;
        let normal = if contact.length_squared() > EPSILON { contact.normalize() } else { -Vector3::UNIT_Z };
        Some(Impact { progress, end: End::HitTarget, surface: ImpactSurface::Character, normal })
    }
}
