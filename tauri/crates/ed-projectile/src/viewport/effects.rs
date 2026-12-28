//! Flight and impact cues follow the recorded track, so rewinding and replay
//! use the same local orientation and particle positions.
use sb_contract::{Project, Result};
use sb_io::{Matrix4x4, Vector3 as V};
use sb_render::fx::effects::{Cue, Player, Stats};
use sb_viewport::CameraView;

use crate::projectile_sim::{
    flight_effect, hit_effect, is_spell_param, End, ParamRow, Playback, ProjectileParams, ProjectileTrack,
    SimulationResult,
};

const SPAN: f32 = 1. / 30.;
const HIT: f32 = 5.;

/// Orient +Z towards travel. At a stationary sample a local +Z fallback keeps
/// the transform finite, also when the shot expires in the frame it spawns.
pub fn flight_world(track: &ProjectileTrack, time: f32) -> Matrix4x4 {
    let time = time.clamp(track.spawn_time, track.end_time);
    let position = track.position_at(time);
    let a = track.position_at((time - SPAN).max(track.spawn_time));
    let b = track.position_at((time + SPAN).min(track.end_time));
    let difference = b - a;
    let forward = if difference.length_squared() < 1e-8 { V::UNIT_Z } else { difference.normalize() };
    let up = if forward.dot(V::UNIT_Y).abs() > 0.99 { V::UNIT_X } else { V::UNIT_Y };
    let right = up.cross(forward).normalize();
    let up = forward.cross(right);
    Matrix4x4::from_rows([right.extend(0.), up.extend(0.), forward.extend(0.), position.extend(1.)])
}

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub id: i32,
    pub track: usize,
    pub start: f32,
    pub end: f32,
    pub seed: u32,
    landed: Option<Matrix4x4>,
}

impl Shot {
    /// An impact stays where the projectile landed. Its effect ID can
    /// also be used for flight, so the ID alone cannot tell them apart.
    pub fn is_hit(&self) -> bool {
        self.landed.is_some()
    }

    pub fn world_at(&self, result: &SimulationResult, time: f32) -> Matrix4x4 {
        self.landed.unwrap_or_else(|| flight_world(&result.tracks[self.track], time))
    }
}

pub fn shots(
    result: &SimulationResult,
    flights: bool,
    hits: bool,
    mut lookup: impl FnMut(i32) -> Option<(i32, i32)>,
) -> Vec<Shot> {
    let mut out = Vec::new();
    for (index, track) in result.tracks.iter().enumerate() {
        let Some((flight, hit)) = lookup(track.row_id) else { continue };
        // A stable, distinct, nonzero seed for each simultaneous shot and for
        // its landing. HashCode.Combine in C# uses process-local randomness.
        let seed = |id: i32, kind: u32| {
            (id as u32).wrapping_mul(0x9e3779b1).rotate_left(13) ^ (index as u32).wrapping_mul(4) ^ kind
        };
        if flights && flight > 0 {
            out.push(Shot {
                id: flight,
                track: index,
                start: track.spawn_time,
                end: track.end_time.max(track.spawn_time + SPAN),
                seed: seed(flight, 0) | 1,
                landed: None,
            });
        }
        if hits && hit > 0 && matches!(track.end, End::HitWall | End::HitGround | End::HitTarget) {
            out.push(Shot {
                id: hit,
                track: index,
                start: track.end_time,
                end: track.end_time + HIT,
                seed: seed(hit, 2) | 1,
                landed: Some(flight_world(track, track.end_time)),
            });
        }
    }
    out
}

pub(super) fn prepare(project: &Project, playback: &Playback, flights: bool, hits: bool) -> Result<Vec<Shot>> {
    let (Some(result), Some(selected)) = (&playback.result, &playback.selected) else { return Ok(Vec::new()) };
    let params = ProjectileParams::of(project)?;
    let Some(doc) = params.get(&selected.param) else { return Ok(Vec::new()) };
    let doc = if is_spell_param(doc) { params.bullets_of_spells() } else { Some(doc) };
    Ok(shots(result, flights, hits, |id| {
        let fields = ParamRow::with_id(doc?, id)?;
        Some((flight_effect(fields), hit_effect(fields)))
    }))
}

pub(super) fn draw(
    player: &mut dyn Player,
    result: &SimulationResult,
    shots: &[Shot],
    time: f32,
    view: &CameraView,
) -> Result<Stats> {
    let paths = shots.iter().map(|shot| move |t| shot.world_at(result, t)).collect::<Vec<_>>();
    let cues = shots
        .iter()
        .zip(&paths)
        .map(|(shot, world_at)| Cue { id: shot.id, start: shot.start, end: Some(shot.end), seed: shot.seed, world_at })
        .collect::<Vec<_>>();
    player.frame(&cues, time, view.position, view.forward)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projectile_sim::{Origin, Sample};

    fn track(to: V) -> ProjectileTrack {
        ProjectileTrack {
            row_id: 5,
            name: None,
            origin: Origin::Root,
            parent: None,
            generation: 0,
            radius: 0.1,
            radius_max: 0.1,
            spread_time: 0.,
            attack: None,
            spawn_time: 0.,
            end_time: 1.,
            end: End::HitWall,
            chain_withheld: false,
            samples: vec![Sample { time: 0., position: V::ZERO }, Sample { time: 1., position: to }],
        }
    }

    #[test]
    fn flight_and_impact_can_share_an_effect() {
        let result = SimulationResult {
            tracks: vec![track(V::UNIT_X)],
            damage: vec![],
            duration: 1.,
            warnings: Default::default(),
            ignored: Default::default(),
            bounds_min: V::ZERO,
            bounds_max: V::UNIT_X,
        };
        let cues = shots(&result, true, true, |_| Some((42, 42)));
        assert_eq!(cues.len(), 2);
        assert!(!cues[0].is_hit());
        assert!(cues[1].is_hit());
    }

    #[test]
    fn orientation_matches_vertical_stationary_and_lateral_flight() {
        let up = flight_world(&track(V::UNIT_Y), 0.5);
        assert_eq!(up.m32, 1.);
        assert_eq!(up.m42, 0.5);
        assert_eq!(up.m13, 1.);
        let stationary = flight_world(&track(V::ZERO), 17.);
        assert_eq!(stationary, Matrix4x4::IDENTITY);
        let lateral = flight_world(&track(V::UNIT_X), 0.25);
        assert_eq!(lateral.m31, 1.);
        assert_eq!(lateral.m22, 1.);
        assert_eq!(lateral.m41, 0.25);
    }
}
