use std::collections::VecDeque;

use sb_lua::lua_lang::LuaArgument;

use super::plan::{LuaInterruptResult, LuaStepKind};
use super::simulation::{LuaSimAction, LuaSimulation};
use super::situation::LuaSituation;
use super::world::LuaWorld;

const HISTORY_LIMIT: usize = 30;

/// What fired an interrupt. `key` and `arguments` are its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LuaFiredBy {
    Hand,
    /// The character's TAE put a SpEffect on it
    TimeAct,
    /// A SpEffect was put on the target, by the player
    TargetSpEffect,
    /// What the player did in First Person Mode, by the key of its text (LUA_FirstPerson_Action_Attack)
    Player(&'static str),
}

impl LuaFiredBy {
    /// The key of the text in the localization files
    pub fn key(self) -> &'static str {
        match self {
            Self::Hand => "LUA_Interrupt_Manual",
            Self::TimeAct => "LUA_Interrupt_Auto",
            Self::TargetSpEffect => "LUA_Interrupt_By_Target_SpEffect",
            Self::Player(_) => "LUA_Interrupt_By_Player",
        }
    }

    /// What the text's `{0}` stands for
    pub fn arguments(self) -> Vec<LuaArgument> {
        match self {
            Self::Player(action) => vec![LuaArgument::Key(action)],
            _ => Vec::new(),
        }
    }
}

/// One interrupt that was fired: when (scene clock), what the goal's Interrupt did with it, and what fired it
#[derive(Debug, Clone, PartialEq)]
pub struct LuaInterruptFiring {
    pub scene_time: f32,
    pub result: LuaInterruptResult,
    pub fired_by: LuaFiredBy,
}

/// Fires the battle goal's Goal.Interrupt:
/// - by itself, when the character's TAE puts on a SpEffect the goal observes on TARGET_SELF
///   (AddObserveSpecialEffectAttribute): INTERUPT_ActivateSpecialEffect with that SpEffect;
/// - by hand, from the AI Simulation window: any interrupt type the Interrupt tests, and any observed SpEffect
///   (on the character or the target), for what the simulation doesn't make happen (damage, the target attacking, …).
///
/// A handled interrupt (Interrupt returned true) stops the playing act: its queued steps play instead, and the
/// simulation picks its next act when they have played (at once, when there are none).
#[derive(Debug, Clone, Default)]
pub struct LuaInterrupts {
    /// SpEffects put on since the last update, on the character (by its TAE) or the target (by the player): fired on
    /// the update, not from inside the TAE's or the player's
    activated: VecDeque<(i32, LuaFiredBy)>,
    history: Vec<LuaInterruptFiring>,
    version: u64,
}

impl LuaInterrupts {
    pub const ACTIVATE_SPECIAL_EFFECT: &'static str = "ActivateSpecialEffect";

    /// The interrupts fired, newest last
    pub fn history(&self) -> &[LuaInterruptFiring] {
        &self.history
    }

    /// Goes up with each firing, for the window to follow
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The character's TAE put a SpEffect on it
    pub fn sp_effect_activated(&mut self, id: i32) {
        self.activated.push_back((id, LuaFiredBy::TimeAct));
    }

    /// The player put a SpEffect on the target
    pub fn target_sp_effect_activated(&mut self, id: i32) {
        self.activated.push_back((id, LuaFiredBy::TargetSpEffect));
    }

    /// Another goal is shown (`LuaInterrupts.Bind`): what was put on before isn't for its Interrupt
    pub fn forget_activated(&mut self) {
        self.activated.clear();
    }

    pub fn clear(&mut self) {
        self.history.clear();
        self.activated.clear();
        self.version += 1;
    }

    /// Fires what was put on since the last update, if the goal observes it. `situation` is that of the goal shown.
    pub fn update(
        &mut self,
        situation: &mut LuaSituation,
        world: &LuaWorld,
        simulation: &mut LuaSimulation,
        scene_time: f32,
        target_distance: f64,
    ) -> Vec<LuaSimAction> {
        let mut actions = Vec::new();
        while let Some((id, fired_by)) = self.activated.pop_front() {
            let target = if fired_by == LuaFiredBy::TargetSpEffect { "TARGET_ENE_0" } else { "TARGET_SELF" };
            if situation.goal().observed_sp_effects.iter().any(|seen| seen.target == target && seen.id == id) {
                let interrupt = (Self::ACTIVATE_SPECIAL_EFFECT, Some(id));
                let fired = self.fire(interrupt, fired_by, situation, world, simulation, scene_time, target_distance);
                actions.extend(fired);
            }
        }
        actions
    }

    /// Runs the Interrupt for an interrupt (the INTERUPT_ type without the prefix, and the SpEffect that set it off), and
    /// plays its reaction when it takes it. What it did is the last of `history`. Nothing happens if the goal has no
    /// Interrupt, nor without a scene: there is no character then that could react.
    #[allow(clippy::too_many_arguments)] // What the C# has in the viewer
    pub fn fire(
        &mut self,
        (kind, sp_effect): (&str, Option<i32>),
        fired_by: LuaFiredBy,
        situation: &mut LuaSituation,
        world: &LuaWorld,
        simulation: &mut LuaSimulation,
        scene_time: f32,
        target_distance: f64,
    ) -> Vec<LuaSimAction> {
        if situation.goal().interrupt.is_none() || world.scene.is_none() {
            return Vec::new();
        }
        let result = situation.run_interrupt(world, kind, sp_effect, target_distance);
        let is_handled = result.handled;
        let steps: Vec<_> = result.steps.iter().filter(|step| step.kind != LuaStepKind::Other).cloned().collect();
        self.history.push(LuaInterruptFiring { scene_time, result, fired_by });
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }
        self.version += 1;

        // Taken: the act stops, and what the Interrupt queued plays instead
        if !is_handled {
            Vec::new()
        } else if !steps.is_empty() {
            let mut actions = simulation.interrupted(true);
            actions.push(LuaSimAction::Play(steps));
            actions
        } else if simulation.is_running() {
            // The simulation picks its next act at once: the pose is held until then (it blends from it)
            let mut actions = vec![LuaSimAction::Stop];
            actions.extend(simulation.interrupted(false));
            actions
        } else {
            vec![LuaSimAction::Idle]
        }
    }
}
