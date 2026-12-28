//! Lua battle goal viewer. Animation, AI and Time Act players share a scene clock.
//! The isolated interpreter never loads or executes native game code.
mod actions;
mod actors;
mod catalog;
mod character;
mod geometry;
mod locomotion;
mod player;
mod report;
mod script;
mod time;
pub mod viewport;
mod walking;
mod world;
use crate::sim::{
    LuaFiredBy, LuaInterrupts, LuaScene, LuaSimAction, LuaSimMessage, LuaSimulation, LuaSituation, LuaSituationResult,
};
use actors::Actors;
use ed_tae::playback::{behavior, effects, floor};
use sb_contract::Project;
use sb_settings::{LuaEditorSettings, Settings};
use script::Book;
use world::Answers;

#[derive(Default)]
struct Battle {
    actors: Actors,
    book: Book,
    stamp: u32,
    simulation: LuaSimulation,
    interrupts: LuaInterrupts,
    situation: Option<LuaSituation>,
    result: Option<LuaSituationResult>,
    dirty: bool,
    status: Option<LuaSimMessage>,
    empty_act: Option<i32>,
    selected: Option<i32>,
    plans: report::Plans,
    capture: Option<u32>,
    stage: Option<u32>,
    random: u64,
}

impl Battle {
    fn random(seed: &mut u64) -> f64 {
        if *seed == 0 {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            *seed = (now.as_nanos() as u64) | 1;
        }
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn apply(&mut self, actions: Vec<LuaSimAction>) {
        self.dirty |= !actions.is_empty();
        for action in actions {
            match action {
                LuaSimAction::Idle => self.actors.idle(),
                LuaSimAction::Stop => self.actors.player.stop(),
                LuaSimAction::HoldWhenDone(value) => self.actors.player.hold = value,
                LuaSimAction::Status(message) => {
                    self.status = message;
                    self.empty_act = None;
                }
                LuaSimAction::Play(steps) => {
                    if let Some((player, mut frame)) = self.actors.frame(&mut self.simulation) {
                        player.play(&mut frame, steps);
                    } else {
                        self.simulation.finished();
                    }
                }
            }
        }
    }

    fn stop(&mut self) {
        if let Some(situation) = &mut self.situation {
            let actions = self.simulation.stop(situation);
            self.apply(actions);
        }
    }

    fn fire(&mut self, p: &Project, cfg: &LuaEditorSettings, kind: &str, id: Option<i32>, by: LuaFiredBy) {
        let Some(situation) = &mut self.situation else { return };
        let answers = Answers::from_project(p, cfg, &self.actors);
        let actions = self.interrupts.fire(
            (kind, id),
            by,
            situation,
            &answers.world(false),
            &mut self.simulation,
            self.actors.time.now,
            answers.scene.distance(),
        );
        self.apply(actions);
        self.dirty = true;
    }

    fn advance(&mut self, p: &Project, dt: f32, settings: &Settings) {
        let cfg = &settings.lua_editor;
        if self.capture.is_none() {
            self.actors.animate(dt);
            if let Some(situation) = &mut self.situation {
                let answers = Answers::from_project(p, cfg, &self.actors);
                let actions =
                    self.simulation.update(dt, situation, &answers.world(false), self.actors.fresh, &mut || {
                        Self::random(&mut self.random)
                    });
                self.apply(actions);
            }
            let before = self.actors.time.special_count();
            self.actors.play(p, dt, settings, &mut self.simulation);
            self.dirty |= before != self.actors.time.special_count() || !self.actors.time.activated.is_empty();
            for id in self.actors.time.activated.drain(..) {
                self.interrupts.sp_effect_activated(id);
            }
            if let Some(situation) = &mut self.situation {
                let answers = Answers::from_project(p, cfg, &self.actors);
                let actions = self.interrupts.update(
                    situation,
                    &answers.world(false),
                    &mut self.simulation,
                    self.actors.time.now,
                    answers.scene.distance(),
                );
                self.apply(actions);
            } else {
                self.interrupts.forget_activated();
            }
        }
        self.actors.publish(if self.capture.is_some() { 0. } else { dt }, cfg);
    }
}
pub fn register(r: &mut sb_contract::Registry) {
    viewport::register(r);
    r.query("lua/battle/state", report::state);
    r.query("lua/battle/log", report::log);
    r.query("lua/battle/choices", catalog::choices);
    r.edit("lua/battle/do", actions::perform);
}

#[cfg(test)]
mod tests;
