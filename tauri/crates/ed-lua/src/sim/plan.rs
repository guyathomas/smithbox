//! What an act and the Interrupt do: their sub-goals as steps for the viewer.

use sb_lua::lua_lang::{chars, ExprId, LuaCall, LuaExprKind};

use super::battle_goal::{is_animation_id, LuaBattleGoal};
use super::code::Code;
use super::machine::{Machine, Run, MAX_HELPER_DEPTH};
use super::message::LuaSimMessage;
use super::situation::LuaNote;
use super::value::{Table, Value};

/// The work of a step and of a noted call, as they are kept: a hundred thousand of them is where a run ends.
const KEPT: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LuaStepKind {
    /// Play one animation (an attack, combo or animation goal), facing the target
    #[default]
    Clip,
    /// Walk or run toward the target until within `distance`
    Approach,
    /// Back away from the target until `distance` away
    Leave,
    /// Strafe around the target, to the right or left
    Sideway,
    /// Turn to face the target (within `angle`)
    Turn,
    /// Stand for `life` seconds
    Wait,
    /// A sub-goal the viewer can't show (listed only)
    Other,
}

/// One thing an act does, from a sub-goal on a branch of its function that runs
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LuaActStep {
    pub kind: LuaStepKind,
    pub goal: String,
    pub line: usize,
    /// The goal's life: its time limit, in seconds
    pub life: f64,
    pub animation: i64,
    pub distance: f64,
    pub walk: bool,
    pub right: bool,
    pub angle: f64,
}

/// What one run of Goal.Interrupt gives, for an interrupt
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LuaInterruptResult {
    /// The INTERUPT_ type (without the prefix), and the SpEffect that set it off
    pub kind: String,
    pub sp_effect: Option<i32>,
    /// It returned true: the interrupt was taken, and the current act stops
    pub handled: bool,
    /// It cleared the current sub-goals (goal:ClearSubGoal())
    pub clears_sub_goals: bool,
    /// It asked for the goal to be planned again (ai:Replaning())
    pub replans: bool,
    /// What it queued instead: its sub-goals, and those of the functions it called
    pub steps: Vec<LuaActStep>,
    /// The calls that shaped the reaction (ClearSubGoal, Replaning, functions called), by line
    pub calls: Vec<(usize, String)>,
    pub notes: Vec<LuaNote>,
}

/// What the call statements of a run are given to
pub(super) enum Follower {
    /// Planning a function: how many of the script's functions deep this is (a call to one is planned as its own steps)
    Plan {
        function: ExprId,
        depth: usize,
        steps: Vec<LuaActStep>,
    },
    Interrupt {
        interrupt: ExprId,
        result: Box<LuaInterruptResult>,
    },
}

impl<'a> Machine<'a> {
    pub fn run_interrupt(
        &mut self,
        interrupt: ExprId,
        result: LuaInterruptResult,
        target_distance: f64,
    ) -> LuaInterruptResult {
        let code = self.own;
        let kind = result.kind.clone();
        let sp_effect = result.sp_effect;
        let mut run = Run {
            starts_from_last: true,
            target_distance: Some(target_distance),
            live: self.world.scene.is_some(),
            interrupt: Some((kind, sp_effect)),
            follower: Some(Follower::Interrupt { interrupt, result: Box::new(result) }),
            ..Run::default()
        };
        if let Some(body) = code.body(interrupt) {
            self.exec(code, body, &mut run);
        }
        let Some(Follower::Interrupt { result, .. }) = run.follower else { return LuaInterruptResult::default() };
        let mut result = *result;
        result.handled = run.return_value.is_some_and(|value| value.is_truthy());
        result.notes = run.result.notes;
        if self.gave_up {
            result.notes.push(LuaNote { line: self.data.goal.interrupt_line, message: LuaSimMessage::TooMuch });
        }
        result
    }

    pub fn plan_function(
        &mut self,
        function: ExprId,
        target_distance: f64,
        odds_act: Option<usize>,
        depth: usize,
    ) -> Vec<LuaActStep> {
        let code = self.own;
        let mut run = Run {
            target_distance: Some(target_distance),
            live: self.world.scene.is_some(),
            starts_from_last: true,
            odds_act,
            follower: Some(Follower::Plan { function, depth, steps: Vec::new() }),
            ..Run::default()
        };
        if let Some(body) = code.body(function) {
            self.exec(code, body, &mut run);
        }
        match run.follower {
            Some(Follower::Plan { steps, .. }) => steps,
            _ => Vec::new(),
        }
    }

    /// A call statement that runs, while planning
    pub fn follow(
        &mut self,
        follower: &mut Follower,
        code: Code<'a>,
        expr: ExprId,
        call: &'a LuaCall,
        run: &mut Run<'a>,
    ) {
        let target_distance = run.target_distance.unwrap_or_default();
        let functions = &self.data.goal.functions;
        match follower {
            Follower::Plan { function, depth, steps } => {
                if let Some(step) = self.step_of(code, expr, call, run, target_distance) {
                    self.work(KEPT);
                    steps.push(step);
                    return;
                }
                // One of the script's functions (DS3: Activate calls Name_Act01(ai, goal)): its sub-goals, as the Interrupt
                // follows them
                let called = code.plain_callee(call).and_then(|name| functions.get(name));
                if let Some(called) = called.filter(|called| *depth < MAX_HELPER_DEPTH && *called != function) {
                    steps.append(&mut self.plan_function(*called, target_distance, None, *depth + 1));
                }
            }
            Follower::Interrupt { interrupt, result } => {
                let line = code.line(expr);
                match call.method.as_deref() {
                    Some("ClearSubGoal") => {
                        result.clears_sub_goals = true;
                        result.steps.clear();
                        result.calls.push((line, "ClearSubGoal".into()));
                        return;
                    }
                    Some("Replaning") => {
                        result.replans = true;
                        result.calls.push((line, "Replaning".into()));
                        return;
                    }
                    _ => {}
                }

                // One of the script's functions (an act, or a helper): its sub-goals, with the situation's values
                // (a global, or the goal's method: SDT's self.Parry(ai, goal, …))
                let name = match code.kind(call.callee) {
                    _ if call.method.is_some() => None,
                    LuaExprKind::Name(name) => Some(name.clone()),
                    LuaExprKind::Field { object, name } => code
                        .name(*object)
                        .filter(|&object| object == "Goal" || Some(object) == code.self_name(*interrupt))
                        .map(|_| format!("{}{name}", LuaBattleGoal::METHOD_PREFIX)),
                    _ => None,
                };
                if let Some((name, &function)) = name.and_then(|name| functions.get_key_value(&name)) {
                    self.work(KEPT + name.len() / 32);
                    result.calls.push((line, name.clone()));
                    result.steps.append(&mut self.plan_function(function, target_distance, None, 0));
                } else if let Some(step) = self.step_of(code, expr, call, run, target_distance) {
                    self.work(KEPT);
                    result.steps.push(step);
                }
            }
        }
    }

    fn argument(&mut self, code: Code<'a>, call: &LuaCall, index: usize, run: &mut Run<'a>) -> Option<Value> {
        let &argument = call.arguments.get(index)?;
        Some(self.eval(code, argument, run))
    }

    fn step_of(
        &mut self,
        code: Code<'a>,
        expr: ExprId,
        call: &'a LuaCall,
        run: &mut Run<'a>,
        target_distance: f64,
    ) -> Option<LuaActStep> {
        let line = code.line(expr);

        // AC6: arr:Add(EZOP_SetAct_X(ai, …)): aicommon's EZOP_SetAct_X builds the operation record the engine runs:
        // {EZOP_OPERATION.kind, life, params, end checks, …}; its own code is run for it
        if let (Some("Add"), &[operation]) = (call.method.as_deref(), call.arguments.as_slice()) {
            if let Some(operation) = code.call(operation) {
                let name = code.plain_callee(operation);
                if let Some((name, function)) = name.and_then(|name| Some((name, self.function_named(name)?))) {
                    if let Value::Table(record) = self.call_helper(function, code, operation, run) {
                        return Some(ezop_step(&record, name, line));
                    }
                }
            }
        }

        let mut value = |index| self.argument(code, call, index, run);
        let as_number = |value: Option<Value>| value.and_then(|value| value.as_number());

        // Approach_Act_Flex(ai, goal, distance, runDistance, alwaysRunDistance, runOdds, guardOdds[, walkLife, runLife])
        if code.callee(call) == Some("Approach_Act_Flex") && call.arguments.len() >= 7 {
            let mut number = |index| as_number(value(index));
            let distance = number(2).unwrap_or(0.0);
            let walk = !(number(4).is_some_and(|always| always <= target_distance)
                || number(3).is_some_and(|run_from| run_from <= target_distance) && number(5).unwrap_or(0.0) >= 50.0);
            if distance > target_distance {
                return None;
            }
            let life = if walk { number(7).unwrap_or(3.0) } else { number(8).unwrap_or(8.0) };
            let (kind, goal) = (LuaStepKind::Approach, "Approach_Act_Flex".into());
            return Some(LuaActStep { kind, goal, line, distance, walk, life, ..Default::default() });
        }

        // goal:AddSubGoal(GOAL_…, life, args…)
        let &[goal, _, ..] = call.arguments.as_slice() else { return None };
        if call.method.as_deref() != Some("AddSubGoal") {
            return None;
        }
        let goal = code.name(goal).unwrap_or_else(|| code.parse.source_of(&code.tree[goal]));
        if !self.work(goal.len() / 32) {
            return None;
        }
        let mut value = |index| self.argument(code, call, index, run);
        let life = as_number(value(1)).unwrap_or(5.0);
        let name = goal.strip_prefix("GOAL_COMMON_").filter(|_| chars::starts_with_culture(goal, "GOAL_COMMON_"));
        let name = name.unwrap_or(goal);
        let starts = |prefix| chars::starts_with_culture(name, prefix);
        let mut step = LuaActStep { goal: goal.into(), line, life, ..Default::default() };

        if starts("ApproachTarget") || starts("ApproachSettingDirection") {
            // (life, target, distance, turnTarget, walk, guard)
            step.kind = LuaStepKind::Approach;
            step.distance = as_number(value(3)).unwrap_or(1.0);
            step.walk = value(5).is_some_and(|walk| walk.is_truthy());
        } else if starts("LeaveTarget") {
            // (life, target, distance, turnTarget, walk, guard)
            step.kind = LuaStepKind::Leave;
            step.distance = as_number(value(3)).unwrap_or(5.0);
            step.walk = value(5).is_some_and(|walk| walk.is_truthy());
        } else if starts("SidewayMove") || starts("FlexibleSideway") {
            // (life, target, right (0 or 1), angle, turnTarget, walk, guard)
            step.kind = LuaStepKind::Sideway;
            step.right = as_number(value(3)).unwrap_or(0.0) >= 1.0;
            step.angle = as_number(value(4)).unwrap_or(45.0);
        } else if name == "Turn" || starts("Turn_") || name == "SpecialTurn" {
            // (life, target, facing angle, guard…)
            step.kind = LuaStepKind::Turn;
            step.angle = as_number(value(3)).unwrap_or(30.0);
        } else if name == "Wait" {
            step.kind = LuaStepKind::Wait;
        } else if name == "StepSafety" {
            // (life, front, back, left, right priorities, turnTarget, …): the highest priority that is set (>= 0)
            // plays its step, a000_006000 (front), 6001 (back), 6002 (left) or 6003 (right)
            let mut best: Option<(i64, f64)> = None;
            for direction in 0..4 {
                let priority = as_number(value(2 + direction)).filter(|&priority| priority >= 0.0);
                if let Some(priority) = priority.filter(|&priority| best.is_none_or(|(_, best)| priority > best)) {
                    best = Some((direction as i64, priority));
                }
            }
            step.kind = if best.is_some() { LuaStepKind::Clip } else { LuaStepKind::Other };
            step.animation = 6000 + best.map_or(0, |(direction, _)| direction);
        } else {
            // An attack, combo or animation goal: (life, animation, target, …) (see `MIN_ANIMATION_ID`). A named
            // constant there isn't an animation: a target (ToTargetWarp's TARGET_ENE_0, POINT_EVENT) or an NPC_ATK_ action,
            // even through a local (local target = TARGET_ENE_0)
            step.kind = LuaStepKind::Other;
            if let Some(Value::Number(animation, None)) = value(2) {
                if is_animation_id(animation) {
                    step.kind = LuaStepKind::Clip;
                    step.animation = animation as i64;
                }
            }
        }
        Some(step)
    }
}

/// An EZOP operation record as a step: its kind (EZOP_OPERATION.MOVE_APPROACH …) says what it does; an approach runs
/// until its end check (EZOP_OpEndChk_CloserThan {target, distance}) holds, a leave until FartherThan does. Attacks,
/// boosts and jumps are engine operations without an animation of their own: listed, not played.
fn ezop_step(record: &Table, operation: &str, line: usize) -> LuaActStep {
    let at = |index: usize| record.get(&format!("n:{index}"));
    let kind = match at(1) {
        Value::Symbol(name) => name.strip_prefix("EZOP_OPERATION.").unwrap_or(&name).to_string(),
        Value::Number(_, Some(name)) => name.to_string(),
        _ => String::new(),
    };
    let mut step = LuaActStep {
        goal: format!("{operation} ({kind})"),
        line,
        life: at(2).as_number().unwrap_or(5.0),
        ..Default::default()
    };
    let end_distance = |check: &str| {
        let checks = at(4);
        // The first end check: {label, check, {target, distance, …}}
        checks.as_table()?.items.values().find_map(|entry| {
            let entry = entry.as_table()?;
            if !matches!(entry.get("n:2"), Value::Symbol(name) if &*name == check) {
                return None;
            }
            entry.get("n:3").as_table()?.get("n:2").as_number()
        })
    };

    if kind.contains("APPROACH") {
        step.kind = LuaStepKind::Approach;
        step.distance = end_distance("EZOP_OpEndChk_CloserThan").unwrap_or(5.0);
    } else if kind.contains("LEAVE") {
        step.kind = LuaStepKind::Leave;
        step.distance = end_distance("EZOP_OpEndChk_FartherThan").unwrap_or(10.0);
    } else if kind.contains("SIDEWAY") {
        step.kind = LuaStepKind::Sideway;
        step.angle = 45.0;
    } else if kind.contains("TURN") {
        step.kind = LuaStepKind::Turn;
        step.angle = 30.0;
    } else if kind == "WAIT" {
        step.kind = LuaStepKind::Wait;
    } else {
        step.kind = LuaStepKind::Other;
    }
    step
}
