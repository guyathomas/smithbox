use std::collections::HashMap;

use super::message::LuaSimMessage;
use super::plan::{LuaActStep, LuaStepKind};
use super::situation::LuaSituation;
use super::world::{LuaAnswer, LuaWorld};

/// The acts and interrupts kept to be shown
const HISTORY_LIMIT: usize = 50;

/// Where the simulation's random numbers come from
pub trait LuaRandom {
    /// The next one, from 0 to just under 1
    fn next(&mut self) -> f64;
}

impl<F: FnMut() -> f64> LuaRandom for F {
    fn next(&mut self) -> f64 {
        self()
    }
}

/// An act the simulation picked, and the chance it was picked with, in percent
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LuaPick {
    pub act: i32,
    pub percent: f64,
}

/// What the simulation wants of the viewer
#[derive(Debug, Clone, PartialEq)]
pub enum LuaSimAction {
    /// Whether the player holds the last pose when it is done, for the next act to blend from, instead of standing
    HoldWhenDone(bool),
    /// The character stands
    Idle,
    /// The act stops, and its pose stays
    Stop,
    /// These steps play, in place of what plays now. The player says when they are done: `LuaSimulation::finished`.
    Play(Vec<LuaActStep>),
    /// What the viewer shows as its status, or nothing
    Status(Option<LuaSimMessage>),
}

/// Runs a battle goal as the game does, until stopped: Goal.Activate is evaluated, Common_Battle_Activate picks an
/// act at random by weight, the act plays (its function's sub-goals, then the after function's), and when it has
/// finished the goal starts over from Activate with the situation as it now is. Each cycle the inputs that come from
/// the scene are set from it: ai:GetDist(TARGET_ENE_0) from where the characters stand (the target can be moved with
/// the gizmo while it runs), and a SetCoolTime input from whether its animation played within its seconds. The other
/// inputs keep the values the user set.
///
/// The player that plays the acts says what it did (`clip_started`, `finished`), and `update` says what it should do.
#[derive(Debug, Clone, Default)]
pub struct LuaSimulation {
    running: bool,
    current: Option<LuaPick>,
    history: Vec<LuaPick>,

    /// The simulation's clock, and when each animation last started (for cooldowns)
    clock: f32,
    last_played: HashMap<i64, f32>,
    /// When each act was last picked (AC6's EZOP_SetCoolTime is by act, not by animation)
    last_picked: HashMap<i64, f32>,

    /// Start the next cycle on the next frame (never from inside the player's callback)
    next_pending: bool,
    wait_until: f32,
}

impl LuaSimulation {
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// The act playing
    pub fn current(&self) -> Option<LuaPick> {
        self.current
    }

    /// The acts picked so far, most recent last (kept to the last 50)
    pub fn history(&self) -> &[LuaPick] {
        &self.history
    }

    pub fn start(&mut self, situation: &mut LuaSituation) -> Vec<LuaSimAction> {
        situation.live = true;
        // (one that runs already shows its act until the next is picked)
        *self = Self { running: true, next_pending: true, current: self.current, ..Self::default() };
        vec![LuaSimAction::HoldWhenDone(true)]
    }

    pub fn stop(&mut self, situation: &mut LuaSituation) -> Vec<LuaSimAction> {
        if !self.running {
            return Vec::new();
        }
        self.running = false;
        situation.live = false;
        self.current = None;
        self.next_pending = false;
        vec![LuaSimAction::HoldWhenDone(false), LuaSimAction::Idle]
    }

    /// The player started an animation
    pub fn clip_started(&mut self, animation: i64) {
        self.last_played.insert(animation, self.clock);
    }

    /// The player is done with the steps it was given
    pub fn finished(&mut self) {
        self.next_pending |= self.running;
    }

    /// Sets the inputs that come from the scene (distance, cooldowns)
    pub fn apply_live(&self, situation: &mut LuaSituation, world: &LuaWorld) {
        let is_cooling = |last: Option<&f32>, seconds: Option<f64>| {
            last.is_some_and(|&at| f64::from(self.clock - at) < seconds.unwrap_or(0.0))
        };
        let mut work = 0;
        for index in 0..situation.inputs().len() {
            let query = situation.inputs()[index].scene_query;
            let answer = query.and_then(|query| situation.scene_value_within(world, query, &mut work));
            let input = &mut situation.inputs_mut()[index];
            match answer {
                Some(LuaAnswer::Bool(value)) => input.boolean = value,
                Some(LuaAnswer::Number(value)) => input.number = value,
                None => {}
            }
            if let Some(animation) = input.cooldown_animation {
                input.boolean = is_cooling(self.last_played.get(&animation), input.cooldown_seconds);
            }
            if let Some(act) = input.cooldown_act {
                input.boolean = is_cooling(self.last_picked.get(&act), input.cooldown_seconds);
            }
        }
    }

    /// Lets `seconds` pass. An act starts only once every effect the character can trigger is ready (`are_effects_ready`),
    /// so none stalls mid-act. Without a scene there is no character that could fight, and the simulation stops.
    pub fn update(
        &mut self,
        seconds: f32,
        situation: &mut LuaSituation,
        world: &LuaWorld,
        are_effects_ready: bool,
        random: &mut dyn LuaRandom,
    ) -> Vec<LuaSimAction> {
        if !self.running {
            return Vec::new();
        }
        self.clock += seconds;
        if !self.next_pending || self.clock < self.wait_until || !are_effects_ready {
            return Vec::new();
        }
        self.next_pending = false;
        self.cycle(situation, world, random)
    }

    fn cycle(
        &mut self,
        situation: &mut LuaSituation,
        world: &LuaWorld,
        random: &mut dyn LuaRandom,
    ) -> Vec<LuaSimAction> {
        let Some(scene) = world.scene else { return self.stop(situation) };

        self.apply_live(situation, world);
        let result = situation.evaluate(world);
        let percent = result.percentages();

        // Common_Battle_Activate: an act at random, in proportion to its weight
        let weights = || result.weights.iter().map(|(&act, &weight)| (act, weight)).filter(|&(_, weight)| weight > 0.0);
        let total = weights().fold(0.0, |sum, (_, weight)| sum + weight);
        let Some((last, _)) = weights().next_back() else {
            self.current = None;
            // Waiting: the character stands (the last act's pose was held for this)
            self.wait(1.0);
            return vec![LuaSimAction::Status(Some(LuaSimMessage::NoWeight)), LuaSimAction::Idle];
        };

        let mut roll = random.next() * total;
        let mut act = last;
        for (id, weight) in weights() {
            if roll < weight {
                act = id;
                break;
            }
            roll -= weight;
        }

        let pick = LuaPick { act, percent: percent.get(&act).copied().unwrap_or_default() };
        self.current = Some(pick);
        self.history.push(pick);
        self.last_picked.insert(act.into(), self.clock);
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }

        // The act's sub-goals, then the after function's (the game queues both when the goal activates)
        let distance = scene.distance();
        let mut steps = situation.plan_act(world, act, distance);
        let after = situation.goal().after_function_node;
        steps.append(&mut situation.plan_function(world, after, distance, None));

        let mut actions = vec![LuaSimAction::Status(None)];
        if steps.iter().all(|step| step.kind == LuaStepKind::Other) {
            // Nothing to show: count it as a short act, so the loop moves on without spinning (standing meanwhile)
            self.wait(0.5);
            actions.push(LuaSimAction::Idle);
        } else {
            actions.push(LuaSimAction::Play(steps));
        }
        actions
    }

    /// The goal's Interrupt took an interrupt and stopped the act: with steps of its own (they play, and the next act
    /// is picked when they have), or without (the next act is picked at once)
    pub fn interrupted(&mut self, with_steps: bool) -> Vec<LuaSimAction> {
        if !self.running {
            return Vec::new();
        }
        self.current = None;
        if !with_steps {
            self.wait(0.0);
        }
        vec![LuaSimAction::Status(Some(LuaSimMessage::Interrupted))]
    }

    fn wait(&mut self, seconds: f32) {
        self.wait_until = self.clock + seconds;
        self.next_pending = true;
    }
}
