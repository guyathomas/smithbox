//! Wire layers in ProjectileViewportWindow. Distances and hit radii come
//! from the simulation, never from the visibility switches.
use sb_io::Vector3 as V;
use sb_render::debug_primitives::Lines;
use sb_settings::ProjectileEditorSettings;

use crate::projectile_sim::{format, End, SimulationResult, SimulationSettings};

const GRID: i32 = 50;
const WALL_CELLS: i32 = 12;
const PATH: usize = 48;
const TRAILS: usize = 20_000;
const DETAILED: usize = 64;
const RADIUS: f32 = 0.05;
const IMPACT: f32 = 0.3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Scenery {
    grid: bool,
    wall: bool,
    path: bool,
}

impl From<&ProjectileEditorSettings> for Scenery {
    fn from(s: &ProjectileEditorSettings) -> Self {
        Self {
            grid: s.ProjectileEditor_Display_Ground_Grid,
            wall: s.ProjectileEditor_Display_Wall,
            path: s.ProjectileEditor_Display_Target_Path,
        }
    }
}

impl Scenery {
    pub fn lines(&self, s: &SimulationSettings) -> Lines {
        let mut lines = Lines::default();
        if self.grid {
            let r = GRID as f32;
            for i in -GRID..=GRID {
                let color = if i == 0 {
                    [160, 160, 200, 255]
                } else if i % 5 == 0 {
                    [120, 120, 120, 255]
                } else {
                    [70, 70, 70, 255]
                };
                let n = i as f32;
                lines
                    .batch(color)
                    .extend([[V::new(n, 0., -r), V::new(n, 0., r)], [V::new(-r, 0., n), V::new(r, 0., n)]]);
            }
        }
        if self.wall && s.simulate_wall {
            wall(lines.batch(Lines::color(format::WALL_COLOR, 1.)), s);
        }
        if self.path && s.simulate_target && s.is_target_moving() {
            let batch = lines.batch(Lines::color(format::TARGET_COLOR, 0.5));
            let mut before = s.target_position_at(0.);
            for i in 1..=PATH {
                let after = s.target_position_at(s.target_period() * i as f32 / PATH as f32);
                batch.push([before, after]);
                before = after;
            }
        }
        lines
    }
}

pub fn wall(lines: &mut Vec<[V; 2]>, s: &SimulationSettings) {
    let count = |extent: f32| (extent.ceil() as i32).clamp(1, WALL_CELLS);
    let (cols, rows) = (count(s.wall_width), count(s.wall_height));
    let left = -s.wall_width / 2.;
    let z = s.wall_distance;
    for i in 0..=cols {
        let x = left + s.wall_width * i as f32 / cols as f32;
        lines.push([V::new(x, 0., z), V::new(x, s.wall_height, z)]);
    }
    for i in 0..=rows {
        let y = s.wall_height * i as f32 / rows as f32;
        lines.push([V::new(left, y, z), V::new(-left, y, z)]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Bullets {
    trails: bool,
    reach: bool,
    spheres: bool,
    impacts: bool,
    target: bool,
}

impl From<&ProjectileEditorSettings> for Bullets {
    fn from(s: &ProjectileEditorSettings) -> Self {
        Self {
            trails: s.ProjectileEditor_Display_Trails,
            reach: s.ProjectileEditor_Display_Reach,
            spheres: s.ProjectileEditor_Display_Bullets,
            impacts: s.ProjectileEditor_Display_Impacts,
            target: s.ProjectileEditor_Display_Target,
        }
    }
}

impl Bullets {
    pub fn lines(&self, s: &SimulationSettings, result: Option<&SimulationResult>, time: f32) -> Lines {
        let mut lines = Lines::default();
        if s.simulate_target && self.target {
            let target = lines.batch(Lines::color(format::TARGET_COLOR, 1.));
            let p = s.target_position_at(time);
            target.push([p, V::new(p.x, 0., p.z)]);
            Lines::sphere(target, p, s.target_radius, 24);
        }
        if let Some(result) = result {
            if self.trails {
                trails(&mut lines, result, time);
            }
            if self.spheres || self.reach {
                projectiles(&mut lines, result, time, self.spheres, self.reach);
            }
            if self.impacts {
                impacts(&mut lines, result, time);
            }
        }
        lines
    }
}

pub fn trails(lines: &mut Lines, result: &SimulationResult, time: f32) {
    let total: usize = result.tracks.iter().map(|track| track.samples.len()).sum();
    let stride = total / TRAILS + 1;
    for track in &result.tracks {
        if time < track.spawn_time || track.samples.is_empty() {
            continue;
        }
        let intensity = if track.is_active(time) { 1. } else { 0.5 };
        let batch = lines.batch(Lines::color(format::color(track.generation), intensity));
        let mut previous = track.samples[0].position;
        for sample in track.samples.iter().step_by(stride).skip(1).take_while(|s| s.time <= time) {
            batch.push([previous, sample.position]);
            previous = sample.position;
        }
        batch.push([previous, track.position_at(time.min(track.end_time))]);
    }
}

pub fn projectiles(lines: &mut Lines, result: &SimulationResult, time: f32, spheres: bool, rings: bool) {
    let flying = || result.tracks.iter().filter(|t| t.is_active(time));
    let segments = if flying().count() <= DETAILED { 16 } else { 6 };
    for track in flying() {
        let point = track.position_at(time);
        let radius = track.radius_at(time).max(RADIUS);
        if spheres {
            let color = Lines::color(format::color(track.generation), 1.);
            Lines::sphere(lines.batch(color), point, radius, segments);
        }
        let reach = track.attack.map_or(0., |a| a.radius);
        if rings && reach > radius {
            let batch = lines.batch(Lines::color(format::REACH_COLOR, 0.8));
            Lines::circle(batch, point, V::UNIT_X, V::UNIT_Z, reach, segments * 2);
        }
    }
}

pub fn impacts(lines: &mut Lines, result: &SimulationResult, time: f32) {
    let batch = lines.batch(Lines::color(format::REACH_COLOR, 1.));
    for track in &result.tracks {
        if matches!(track.end, End::Expired | End::TimeLimit)
            || time <= track.end_time
            || time > track.end_time + IMPACT
        {
            continue;
        }
        if let Some(last) = track.samples.last() {
            let reach = track.attack.map_or(0., |a| a.radius);
            let radius = track.radius_at(track.end_time).max(reach).max(RADIUS);
            Lines::sphere(batch, last.position, radius, 16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_wall_is_capped_and_ground_grid_has_two_axes() {
        let settings = ProjectileEditorSettings::default();
        let mut s = SimulationSettings::of(&settings);
        s.simulate_wall = true;
        s.wall_width = 200.;
        s.wall_height = 7.2;
        let mut lines = Scenery { grid: true, wall: true, path: false }.lines(&s);
        let wall = lines.batch(Lines::color(format::WALL_COLOR, 1.));
        assert_eq!(wall.len(), 13 + 9);
        assert_eq!(wall[0][0], V::new(-100., 0., s.wall_distance));
        assert_eq!(wall[12][0], V::new(100., 0., s.wall_distance));
        assert_eq!(lines.batch([160, 160, 200, 255]).len(), 2);
        assert_eq!(lines.batch([70, 70, 70, 255]).len(), 160);
        assert_eq!(lines.batch([120, 120, 120, 255]).len(), 40);
    }
}
