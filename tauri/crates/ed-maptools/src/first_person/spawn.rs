//! FirstPersonTool.Evaluate and CheckInPlace. Numeric edits never move the requested point.
//! A drop, a changed collision set and a clicked point settle the capsule against the ground.
use ed_map::scene::Overlay;
use sb_collision::world::{Capsule, CollisionSet, Hit, MoveSettings};
use sb_io::Vector3;
use sb_settings::MapEditorSettings;
use serde::Serialize;
use std::f32::consts::{PI, TAU};
use ts_rs::TS;

const UP: Vector3 = Vector3::UNIT_Y;
const SKIN: f32 = 0.01;
const ALLOWANCE: f32 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub(super) enum Validity {
    NoGround,
    NotWalkable,
    Blocked,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Player {
    pub capsule: Capsule,
    pub settings: MoveSettings,
    pub eye: f32,
}

impl Player {
    pub fn new(config: &MapEditorSettings) -> Self {
        let eye = config.MapEditor_FirstPerson_Eye_Height.max(0.01);
        let height = config.MapEditor_FirstPerson_Height.max(eye + 0.1);
        let walk_speed = config.MapEditor_FirstPerson_Walk_Speed.max(0.1);
        Self {
            capsule: Capsule::new(config.MapEditor_FirstPerson_Radius, height),
            settings: MoveSettings {
                walk_speed,
                run_speed: config.MapEditor_FirstPerson_Run_Speed.max(walk_speed),
                gravity: config.MapEditor_FirstPerson_Gravity.max(0.1),
                jump_height: config.MapEditor_FirstPerson_Jump_Height.max(0.),
                step_height: config.MapEditor_FirstPerson_Step_Height.clamp(0., height * 0.5),
                max_slope_cos: (config.MapEditor_FirstPerson_Max_Slope.clamp(0., 89.) * PI / 180.).cos(),
                slide_not_standable: config.MapEditor_FirstPerson_Slide_Not_Standable,
                ..Default::default()
            },
            eye,
        }
    }

    pub fn drop_from(self, set: &CollisionSet, at: Vector3) -> Option<Spawn> {
        let hit = set.ray_cast(at, -UP, 5000.)?;
        Some(self.settle(set, hit.point + UP * SKIN))
    }

    pub fn settle(self, set: &CollisionSet, feet: Vector3) -> Spawn {
        match set.ray_cast(feet + UP * 0.5, -UP, 1000.) {
            Some(hit) => self.evaluate(set, &hit),
            None => Spawn { feet, state: Validity::NoGround },
        }
    }

    pub fn evaluate(self, set: &CollisionSet, hit: &Hit) -> Spawn {
        let start = hit.point + UP * SKIN;
        let mut feet = start;
        let state = if !self.settings.can_stand_on(hit) {
            Validity::NotWalkable
        } else if !self.capsule.depenetrate(set, &mut feet, ALLOWANCE, 8) || feet.distance(start) > self.capsule.radius
        {
            feet = start;
            Validity::Blocked
        } else {
            Validity::Ready
        };
        Spawn { feet, state }
    }

    pub fn check(self, set: &CollisionSet, feet: Vector3) -> Spawn {
        let state = match set.ray_cast(feet + UP * 0.5, -UP, 0.5 + self.capsule.radius) {
            None => Validity::NoGround,
            Some(hit) if !self.settings.can_stand_on(&hit) => Validity::NotWalkable,
            Some(_) if self.capsule.overlaps(set, feet, ALLOWANCE) => Validity::Blocked,
            _ => Validity::Ready,
        };
        Spawn { feet, state }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spawn {
    pub feet: Vector3,
    pub state: Validity,
}

impl Spawn {
    pub fn draw(self, overlay: &mut Overlay, settings: &MapEditorSettings, capsule: Capsule) {
        let rgb = if self.state == Validity::Ready {
            settings.MapEditor_FirstPerson_Spawn_Color
        } else {
            settings.MapEditor_FirstPerson_Blocked_Color
        };
        let wire = [rgb.x as u8, rgb.y as u8, rgb.z as u8, 255];
        let bottom = capsule.bottom(self.feet);
        let top = capsule.top(self.feet);
        let eye = self.feet + UP * settings.MapEditor_FirstPerson_Eye_Height;
        for axis in [Vector3::UNIT_X, Vector3::UNIT_Z] {
            let arm = axis * (capsule.radius * 0.5);
            overlay.lines.push((eye - arm, eye + arm, wire));
        }
        let point = |angle: f32| Vector3::new(angle.cos(), 0., angle.sin()) * capsule.radius;
        let marker = |a: f32| self.feet + point(a) * 0.35;
        const SIDES: usize = 16;
        let step = TAU / SIDES as f32;
        for i in 0..SIDES {
            let t = i as f32 * step;
            let a = point(t);
            let b = point(t + step);
            overlay.lines.push((marker(t), marker(t + step), wire));
            for centre in [bottom, top] {
                overlay.lines.push((centre + a, centre + b, wire));
            }
            if i % 4 == 0 {
                overlay.lines.push((bottom + a, top + a, wire));
                for (centre, dir) in [(bottom, -UP), (top, UP)] {
                    let edge = |u: f32| centre + a * u.cos() + dir * (capsule.radius * u.sin());
                    for j in 0..SIDES / 4 {
                        let u = j as f32 * step;
                        overlay.lines.push((edge(u), edge(u + step), wire));
                    }
                }
            }
        }
    }
}
