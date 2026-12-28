//! Play a plan one step at a time. Starting an attack or a walk tells
//! the simulation to set its cooldown. Missing clips are skipped once,
//! including in a plan where *all* steps are missing.
use super::geometry::{angle, flat, Pose};
use super::locomotion::Locomotion;
use crate::sim::{LuaActStep, LuaSimulation, LuaStepKind};
use sb_io::Vector3;
use std::collections::VecDeque;

pub(super) trait Motion {
    fn pose(&self) -> Pose;
    fn locomotion(&self) -> Locomotion;
    fn carry(&mut self);
    fn face(&mut self, point: Vector3);
    fn turn(&mut self, radians: f32);
    fn play(&mut self, clip: i64, looping: bool) -> bool;
    fn ended(&self) -> bool;
}

#[derive(Clone, Copy, Default)]
pub(super) enum ClipTurn {
    /// No Time Act play corresponds to the displayed clip yet.
    #[default]
    Pending,
    /// No turn events at all. Face the target once, as the attack starts.
    Face,
    /// There are events. Outside their spans the clip owns the turning.
    Events(Option<f32>),
}

#[derive(Default)]
pub(super) struct Player {
    steps: VecDeque<LuaActStep>,
    elapsed: f32,
    faced: bool,
    in_place: bool,
    pub hold: bool,
    pub skipped: Vec<(String, i64)>,
    pub turning: Option<(f32, &'static str)>,
}

/// The state needed to choose or finish a step. The point is fixed for a
/// frame, the character's position changes as its clips start and stop.
pub(super) struct Frame<'a> {
    pub actor: &'a mut dyn Motion,
    pub simulation: &'a mut LuaSimulation,
    pub point: Vector3,
    pub velocity: Option<f32>,
}

impl Frame<'_> {
    fn distance(&self) -> f32 {
        flat(self.point - self.actor.pose().feet).length()
    }

    fn angle(&self) -> f32 {
        let pose = self.actor.pose();
        angle(pose.feet, pose.front, self.point, 1e-6)
    }
}

const NPC: &str = "LUA_Turn_Source_Npc";
const TAE: &str = "LUA_Turn_Source_Tae";

impl Player {
    pub fn current(&self) -> Option<&LuaActStep> {
        self.steps.front()
    }

    pub fn stop(&mut self) {
        self.steps.clear();
        self.turning = None;
    }

    pub fn idle(&mut self, actor: &mut dyn Motion) {
        self.stop();
        actor.carry();
        if !actor.play(actor.locomotion().idle, true) {
            actor.carry();
        }
    }

    pub fn play(&mut self, frame: &mut Frame, steps: Vec<LuaActStep>) {
        self.stop();
        self.steps.extend(steps.into_iter().filter(|step| step.kind != LuaStepKind::Other));
        self.skipped.clear();
        self.start(frame);
    }

    fn start(&mut self, frame: &mut Frame) {
        self.turning = None;
        while self.current().is_some() {
            self.elapsed = 0.0;
            self.faced = false;
            self.in_place = false;
            if self.begin(frame, true) {
                return;
            }
            self.steps.pop_front();
        }
        if !self.hold {
            self.idle(frame.actor);
        }
        frame.simulation.finished();
    }

    fn begin(&mut self, frame: &mut Frame, first: bool) -> bool {
        use LuaStepKind::*;
        let Some(step) = self.steps.front() else { return false };
        let clips = frame.actor.locomotion();
        let clip = match step.kind {
            Clip => {
                frame.actor.carry();
                step.animation
            }
            Approach | Leave | Sideway => {
                let distance = frame.distance() as f64;
                if step.kind == Approach && distance <= step.distance || step.kind == Leave && distance >= step.distance
                {
                    return false;
                }
                if frame.velocity.is_some() {
                    frame.actor.carry();
                } else {
                    frame.actor.face(frame.point);
                }
                match step.kind {
                    Approach if step.walk => clips.forward,
                    Approach => clips.run,
                    Leave => clips.back,
                    _ if step.right => clips.right,
                    _ => clips.left,
                }
            }
            Turn => {
                let angle = frame.angle();
                if angle.abs() as f64 <= step.angle {
                    return false;
                }
                let index = 2 * usize::from(angle.abs() > 135.0) + usize::from(angle <= 0.0);
                if frame.actor.play(clips.turn[index], false) {
                    return true;
                }
                if first && frame.velocity.is_some() {
                    frame.actor.carry();
                    frame.actor.play(clips.idle, true);
                    self.in_place = true;
                    return true;
                }
                frame.actor.face(frame.point);
                return false;
            }
            Wait => {
                frame.actor.carry();
                frame.actor.play(clips.idle, true);
                return true;
            }
            Other => return false,
        };
        if frame.actor.play(clip, false) {
            frame.simulation.clip_started(clip);
            true
        } else {
            self.skipped.push((step.goal.clone(), clip));
            false
        }
    }

    fn turn(&mut self, frame: &mut Frame, speed: Option<f32>, dt: f32, source: &'static str) {
        let most = speed.map_or(f32::MAX, |s| (s * dt).max(0.0));
        let step = frame.angle().clamp(-most, most);
        if step.abs() > 1e-3 {
            frame.actor.turn(step * std::f32::consts::PI / 180.0);
        }
        self.turning = speed.map(|s| (s, source));
    }

    fn attack_turn(&mut self, frame: &mut Frame, turn: ClipTurn, dt: f32) {
        self.turning = None;
        match turn {
            ClipTurn::Pending => return,
            ClipTurn::Face if !self.faced => self.turn(frame, None, dt, ""),
            ClipTurn::Events(Some(v)) if v > 0.0 => self.turn(frame, Some(v), dt, TAE),
            ClipTurn::Events(Some(v)) if v < 0.0 && frame.velocity.is_some() => {
                self.turn(frame, frame.velocity, dt, NPC)
            }
            _ => {}
        }
        self.faced = true;
    }

    pub fn update(&mut self, frame: &mut Frame, turn: ClipTurn, dt: f32) {
        use LuaStepKind::*;
        let Some(step) = self.current() else { return };
        let (kind, life, distance, angle) = (step.kind, step.life, step.distance, step.angle);
        self.elapsed += dt;
        let time = self.elapsed as f64;
        let done = match kind {
            Clip => {
                self.attack_turn(frame, turn, dt);
                frame.actor.ended()
            }
            Turn if self.in_place => {
                self.turn(frame, frame.velocity, dt, NPC);
                frame.angle().abs() as f64 <= angle.max(1.0) || time > life.clamp(1.0, 6.0)
            }
            Turn => {
                if !frame.actor.ended() {
                    return;
                }
                frame.actor.face(frame.point);
                true
            }
            Approach | Leave | Sideway => {
                if frame.velocity.is_some() {
                    self.turn(frame, frame.velocity, dt, NPC);
                }
                let actual = frame.distance() as f64;
                let reached = match kind {
                    Approach => actual <= distance || time > life.clamp(1.0, 15.0),
                    Leave => actual >= distance || time > life.clamp(1.0, 10.0),
                    _ => time > life.clamp(1.0, 4.0),
                };
                reached || frame.actor.ended() && !self.begin(frame, false)
            }
            Wait => time > life.clamp(0.5, 3.0),
            Other => true,
        };
        if done {
            self.steps.pop_front();
            self.start(frame);
        }
    }
}
