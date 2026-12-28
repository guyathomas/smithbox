use super::text;
use crate::sim::{LuaBattleGoal, LuaInterruptFiring, LuaInterrupts};
use sb_contract::Project;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[ts(rename = "LuaInterruptEffect")]
struct Effect {
    line: usize,
    id: i32,
    name: String,
    target: Option<String>,
    reacts: bool,
}
#[derive(Serialize, TS)]
#[ts(rename = "LuaInterruptOptions")]
pub(super) struct Options {
    line: usize,
    kinds: Vec<(String, usize)>,
    effects: Vec<Effect>,
}

pub(super) fn options(p: &Project, goal: &LuaBattleGoal) -> Option<Options> {
    goal.interrupt?;
    let kinds = goal
        .interrupt_types
        .iter()
        .filter(|(name, _)| name != LuaInterrupts::ACTIVATE_SPECIAL_EFFECT)
        .cloned()
        .collect();
    let observed = goal.observed_sp_effects.iter().map(|o| (o.id, Some(o.target.clone()), o.line));
    let mentioned = goal
        .interrupt_sp_effects
        .iter()
        .filter(|(id, _)| !goal.observed_sp_effects.iter().any(|o| o.id == *id))
        .map(|&(id, line)| (id, None, line));
    let effects = observed
        .chain(mentioned)
        .map(|(id, target, line)| Effect {
            id,
            line,
            target,
            name: super::cast::effect_name(p, id),
            reacts: goal.interrupt_sp_effects.iter().any(|&(n, _)| n == id),
        })
        .collect();
    Some(Options { line: goal.interrupt_line, kinds, effects })
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaInterruptHistory")]
pub(super) struct Firing {
    at: f32,
    kind: String,
    effect: Option<i32>,
    by: String,
    handled: bool,
    replans: bool,
    calls: Vec<String>,
    steps: Vec<text::Step>,
    notes: Vec<text::Note>,
}

pub(super) fn firing(words: &Localization, f: &LuaInterruptFiring) -> Firing {
    let r = &f.result;
    let by = text::translated(words, f.fired_by.key(), f.fired_by.arguments());
    let calls = r
        .calls
        .iter()
        .filter(|(_, call)| !matches!(call.as_str(), "ClearSubGoal" | "Replaning"))
        .map(|(_, call)| call.clone())
        .collect();
    Firing {
        at: f.scene_time,
        kind: r.kind.clone(),
        effect: r.sp_effect,
        by,
        handled: r.handled,
        replans: r.replans,
        calls,
        steps: text::steps(words, &r.steps),
        notes: text::notes(words, &r.notes, 6),
    }
}
