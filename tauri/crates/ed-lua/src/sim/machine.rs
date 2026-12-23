//! Running a script's functions with what a situation says, as Lua would: nil and false are false, everything else true.
//! Loops and what the simulation can't know are left out.
//!
//! The C# follows a script wherever it leads. Functions that call each other several times over, or many that call the next
//! one, keep it busy for ever or overflow its stack, so here a run has an end: `MAX_WORK` and `MAX_DEPTH`.

use std::collections::HashMap;
use std::sync::Arc;

use sb_lua::lua_lang::{
    BlockId, ExprId, LuaCall, LuaClause, LuaExprKind, LuaFunction, LuaNode, LuaStat, LuaStatKind, LuaTableField, StatId,
};

use super::code::{is_arithmetic, is_cooldown, random_range, Code};
use super::message::LuaSimMessage;
use super::numbers::max;
use super::plan::Follower;
use super::situation::{Data, LuaNote, LuaSituationResult};
use super::value::{Table, Value};
use super::world::{is_query, navmesh_value, npc_value, scene_value, LuaAnswer, LuaWorld};

/// How many steps one run may take: statements, values, and the length of texts it looks at. A function with a hundred
/// thousand conditions fits. A run that is cut off takes a fraction of a second.
const MAX_WORK: usize = 2_000_000;

/// How many blocks, values and functions can be inside each other in a run. Lua's own compiler refuses 200 in a script.
const MAX_DEPTH: usize = 250;

/// How many helpers deep a helper is followed.
pub(super) const MAX_HELPER_DEPTH: usize = 4;

/// Which helpers can be answered (see `Machine::helper`). It is kept for the life of a situation, as what was asked first
/// can make a difference to what a deep one is.
pub(super) type Helpers = HashMap<String, bool>;

/// A function a script defines, the goal's own or aicommon's.
#[derive(Clone, Copy)]
pub(super) struct Callable<'a> {
    pub code: Code<'a>,
    pub function: &'a LuaFunction,
}

/// What happens while a function runs.
#[derive(Default)]
pub(super) struct Run<'a> {
    pub locals: HashMap<&'a str, Value>,
    pub result: LuaSituationResult,
    pub returned: bool,
    pub return_value: Option<Value>,

    /// Act planning and the Interrupt: what each call statement that runs is given to, and the live distance to the target
    pub follower: Option<Follower>,
    pub target_distance: Option<f64>,

    /// Scene queries are answered from the scene (the simulation, or planning an act)
    pub live: bool,

    /// Running Goal.Interrupt: the interrupt that happened (its INTERUPT_ type without the prefix), and the SpEffect that
    /// set it off
    pub interrupt: Option<(String, Option<i32>)>,

    /// Running a helper (see `call_helper`): code from another script mostly (no input is looked up by source text and no
    /// weight is set), how deep, and whether a condition was undecided
    pub foreign: bool,
    pub helper_depth: usize,
    pub undecided: bool,

    /// Planning an odds goal's act: the clause of the odds chain that runs (the roll isn't)
    pub odds_act: Option<usize>,

    /// The character's string-indexed numbers (ai:SetStringIndexedNumber("Dist_Step_Small", 2)), by the key's source
    /// text: what this run has set or taken away, over what the last evaluation left if that counts
    pub indexed: HashMap<&'a str, Option<Value>>,
    pub starts_from_last: bool,
}

pub(super) struct Machine<'a> {
    pub data: &'a Data,
    pub helpers: &'a mut Helpers,
    pub world: LuaWorld<'a>,
    /// The goal's script
    pub own: Code<'a>,
    /// The work so far
    pub done: usize,
    depth: usize,
    /// The script does too much, or nests too deep: nothing runs any more
    pub gave_up: bool,
}

impl<'a> Machine<'a> {
    pub fn new(data: &'a Data, helpers: &'a mut Helpers, world: LuaWorld<'a>, own: Code<'a>) -> Self {
        Self { data, helpers, world, own, done: 0, depth: 0, gave_up: false }
    }

    /// Before anything that takes time. False when there was too much already.
    pub fn work(&mut self, amount: usize) -> bool {
        self.done = self.done.saturating_add(amount);
        self.gave_up |= self.done > MAX_WORK;
        !self.gave_up
    }

    /// Before anything that can be inside itself; `leave` after it, if this is true
    pub fn enter(&mut self) -> bool {
        self.gave_up |= self.depth >= MAX_DEPTH;
        self.depth += usize::from(!self.gave_up);
        !self.gave_up
    }

    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// The source text of a node. As in the C# it is looked up in the goal's script, whichever the node is from.
    pub fn text(&mut self, node: &impl LuaNode) -> &'a str {
        let text = self.own.parse.source_of(node);
        self.work(1 + text.len() / 32);
        text
    }

    fn text_of(&mut self, code: Code<'a>, expr: ExprId) -> &'a str {
        self.text(&code.tree[expr])
    }

    // --- aicommon's helpers ---

    /// The function a call runs, when it is a global function (the script's own, or aicommon's) that the scene can
    /// answer by running it: every call it makes is a scene, navmesh or NPC query, or such a helper itself
    /// (aicommon's SpaceCheck: ai:GetMapHitRadius and ai:GetExistMeshOnLineDistSpecifyAngleEx; SpaceCheck_SidewayMove:
    /// SpaceCheck). Its own code then gives the answer, with the scene answering only the queries.
    pub fn helper(&mut self, code: Code<'a>, call: &'a LuaCall) -> Option<Callable<'a>> {
        let name = code.plain_callee(call)?;
        if !self.is_answerable(name, 0) {
            return None;
        }
        self.function_named(name)
    }

    pub fn function_named(&self, name: &str) -> Option<Callable<'a>> {
        self.data.function_named(self.own, name)
    }

    fn is_answerable(&mut self, name: &str, depth: usize) -> bool {
        if let Some(&known) = self.helpers.get(name) {
            return known;
        }
        if depth >= MAX_HELPER_DEPTH {
            return false;
        }
        let Some(Callable { code, function }) = self.function_named(name) else { return false };

        // While checking: a recursive helper isn't one
        self.helpers.insert(name.into(), false);
        let tree = code.tree;
        let is_loop = |stat: StatId| matches!(tree[stat].kind, LuaStatKind::Loop { .. });
        let is_answerable = !tree.all_statements(function.body).any(is_loop)
            && code.calls(function.body).all(|(_, call)| {
                is_query(code, call)
                    || code.plain_callee(call).is_some_and(|inner| self.is_answerable(inner, depth + 1))
            });
        self.helpers.insert(name.into(), is_answerable);
        is_answerable
    }

    /// Runs a helper with the caller's argument values (live: the scene and the NPC answer its queries). Unknown when
    /// one of its conditions or its result can't be decided (a value nothing gives, such as a radius without an
    /// NpcParam row), so the caller falls back to the input.
    pub fn call_helper(&mut self, helper: Callable<'a>, code: Code<'a>, call: &'a LuaCall, run: &mut Run<'a>) -> Value {
        if run.helper_depth >= MAX_HELPER_DEPTH || !self.enter() {
            return Value::Unknown;
        }
        let mut sub = Run {
            live: true,
            foreign: true,
            helper_depth: run.helper_depth + 1,
            target_distance: run.target_distance,
            ..Run::default()
        };
        for (index, parameter) in helper.function.parameters.iter().enumerate() {
            let value = match call.arguments.get(index) {
                Some(&argument) => self.eval(code, argument, run),
                None => Value::Nil,
            };
            sub.locals.insert(parameter, value);
        }
        // Its weight writes, through a weight table passed to it, are the caller's: EZOP_CActLot
        sub.result = std::mem::take(&mut run.result);
        self.exec(helper.code, helper.function.body, &mut sub);
        run.result = sub.result;
        self.leave();
        if sub.undecided || self.gave_up {
            return Value::Unknown;
        }
        sub.return_value.unwrap_or(Value::Nil)
    }

    /// The scene's answer to a scene query, or `None` without a scene or for a query it can't answer. A helper
    /// (SpaceCheck(ai, goal, 90, 1)) runs its own code, with literal arguments (`eval` passes the caller's values).
    pub fn scene_value(&mut self, code: Code<'a>, call: &'a LuaCall) -> Option<LuaAnswer> {
        let scene = self.world.scene?;
        let Some(helper) = self.helper(code, call) else { return scene_value(scene, code, call) };
        let mut run = Run { live: true, starts_from_last: true, ..Run::default() };
        match self.call_helper(helper, code, call, &mut run) {
            Value::Bool(value) => Some(LuaAnswer::Bool(value)),
            Value::Number(value, _) => Some(LuaAnswer::Number(value)),
            Value::Nil => Some(LuaAnswer::Bool(false)),
            _ => None,
        }
    }

    // --- statements ---

    pub fn exec(&mut self, code: Code<'a>, block: BlockId, run: &mut Run<'a>) {
        if !self.enter() {
            return;
        }
        for &stat in &code.tree[block].stats {
            if run.returned || !self.work(1) {
                break;
            }
            let at = &code.tree[stat];
            let goes_on = match &at.kind {
                LuaStatKind::Local { names, values } => self.exec_local(code, at, names, values, run),
                LuaStatKind::Assign { targets, values } => self.exec_assign(code, at, targets, values, run),
                LuaStatKind::If { .. } if !run.foreign && self.data.goal.odds_chain == Some(stat) => {
                    self.exec_odds(code, at, run)
                }
                LuaStatKind::If { clauses, else_body } => self.exec_if(code, clauses, *else_body, run),
                LuaStatKind::Call { call } => self.exec_call(code, at, *call, run),
                LuaStatKind::Return { values } => {
                    run.return_value = Some(match values.first() {
                        Some(&value) => self.eval(code, value, run),
                        None => Value::Nil,
                    });
                    run.returned = true;
                    false
                }
                LuaStatKind::Loop { keyword, .. } => {
                    if run.foreign {
                        run.undecided = true;
                        false
                    } else {
                        let line = code.parse.line_of(at);
                        run.result.notes.push(LuaNote { line, message: LuaSimMessage::LoopSkipped(keyword) });
                        true
                    }
                }
                LuaStatKind::Function { .. } | LuaStatKind::Break => true,
            };
            if !goes_on {
                break;
            }
        }
        self.leave();
    }

    fn exec_local(
        &mut self,
        code: Code<'a>,
        at: &LuaStat,
        names: &'a [String],
        values: &[ExprId],
        run: &mut Run<'a>,
    ) -> bool {
        for (index, name) in names.iter().enumerate() {
            let value = values.get(index).copied();
            let evaluated = value.map_or(Value::Nil, |value| self.eval(code, value, run));
            run.locals.insert(name, evaluated);
            self.mark_odds_literal(code, name, value, at, run);
        }
        true
    }

    fn exec_assign(
        &mut self,
        code: Code<'a>,
        at: &LuaStat,
        targets: &[ExprId],
        values: &[ExprId],
        run: &mut Run<'a>,
    ) -> bool {
        for (index, &target) in targets.iter().enumerate() {
            let source = values.get(index).copied();
            let value = source.map_or(Value::Nil, |source| self.eval(code, source, run));
            let weight = value.as_number().unwrap_or(0.0);
            match code.kind(target) {
                // A helper writing the weight table it was given (EZOP_CActLot: tbl[act] = weight)
                LuaExprKind::Index { object, key } if run.foreign => {
                    let held = code.name(*object).and_then(|name| run.locals.get(name));
                    if matches!(held, Some(Value::WeightTable)) {
                        if let Some(act) = self.eval(code, *key, run).as_number() {
                            run.result.weights.insert(act as i32, weight);
                        }
                    }
                }
                LuaExprKind::Index { .. } => {
                    let Some(act) = self.data.goal.weight_table.as_ref().and_then(|t| code.numbered_field(target, t))
                    else {
                        continue;
                    };
                    run.result.weights.insert(act, weight);
                    if let Some(source) = source.filter(|&source| code.number(source).is_some()) {
                        run.result.assigned_literals.insert(code.tree[source].first);
                        run.result.last_weight_line = code.parse.line_of(at);
                    }
                }
                LuaExprKind::Name(name) => {
                    run.locals.insert(name, value);
                    self.mark_odds_literal(code, name, source, at, run);
                }
                _ => {}
            }
        }
        true
    }

    /// An odds goal's weight local set to a literal (w = 30): that literal is the weight in effect, for the inspector
    fn mark_odds_literal(&self, code: Code, name: &str, value: Option<ExprId>, at: &LuaStat, run: &mut Run) {
        let Some(value) = value.filter(|&value| code.number(value).is_some()) else { return };
        if !run.foreign && self.data.goal.odds_terms.contains_key(name) {
            run.result.assigned_literals.insert(code.tree[value].first);
            run.result.last_weight_line = code.parse.line_of(at);
        }
    }

    /// An odds goal's chain. Evaluating: each act's weight is its term now (the roll isn't made), and nothing
    /// after the chain changes a weight. Planning an act: its clause runs, and the plan ends with it.
    fn exec_odds(&mut self, code: Code<'a>, at: &'a LuaStat, run: &mut Run<'a>) -> bool {
        let LuaStatKind::If { clauses, .. } = &at.kind else { return true };
        if let Some(chosen) = run.odds_act {
            if let Some(clause) = clauses.get(chosen) {
                self.exec(code, clause.body, run);
            }
        } else {
            let data = self.data;
            for act in data.goal.acts.values() {
                let Some(term) = act.odds_term else { continue };
                let weight = self.eval(code, term, run).as_number().map_or(0.0, |weight| max(weight, 0.0));
                run.result.weights.insert(act.id, weight);
                if code.number(term).is_some() {
                    run.result.assigned_literals.insert(code.tree[term].first);
                }
            }
        }
        run.returned = true;
        false
    }

    fn exec_if(
        &mut self,
        code: Code<'a>,
        clauses: &[LuaClause],
        else_body: Option<BlockId>,
        run: &mut Run<'a>,
    ) -> bool {
        for clause in clauses {
            let condition = self.eval(code, clause.condition, run);
            if self.gave_up {
                return false;
            }
            if condition.is_unknown() {
                if run.foreign {
                    // A helper's branch can't be picked: its answer is unknown, not this branch's guess
                    run.undecided = true;
                    return false;
                }
                let line = code.line(clause.condition);
                let message = LuaSimMessage::Undecided(self.text_of(code, clause.condition).into());
                run.result.notes.push(LuaNote { line, message });
            } else if condition.is_truthy() {
                self.exec(code, clause.body, run);
                return true;
            }
        }
        if let Some(body) = else_body {
            self.exec(code, body, run);
        }
        true
    }

    fn exec_call(&mut self, code: Code<'a>, at: &LuaStat, expr: ExprId, run: &mut Run<'a>) -> bool {
        let Some(call) = code.call(expr) else { return true };
        if run.foreign {
            return true;
        }
        let data = self.data;

        // EZOP_SetCoolTime(ai, tbl, act, seconds, weight): the act's weight is that while it is cooling down
        if data.is_ezop_cooldown(code, call) {
            let key = Data::ezop_cooldown_key(self.text_of(code, call.arguments[2]));
            if let Some(act) = code.number(call.arguments[2]).filter(|_| data.is_on(&key)) {
                let weight = self.eval(code, call.arguments[4], run).as_number().unwrap_or(0.0);
                run.result.weights.insert(act as i32, weight);
            }
            return true;
        }

        // A helper given the weight table (EZOP_CActLot(tbl, act, weight, otherwise, conditions…)): its own code
        // sets the weight; the literal it set is the one in effect
        if data.passes_weight_table(code, call) {
            if let Some(setter) = self.helper(code, call) {
                self.call_helper(setter, code, call, run);
                if let &[_, act, weight, ..] = call.arguments.as_slice() {
                    let set = code.number(act).and_then(|act| run.result.weights.get(&(act as i32)).copied());
                    if set.is_some() && set == code.number(weight) {
                        run.result.assigned_literals.insert(code.tree[weight].first);
                        run.result.last_weight_line = code.parse.line_of(at);
                    }
                }
            }
        }

        // ai:SetStringIndexedNumber(key, value): the script's own value, for GetStringIndexedNumber(key) to read
        // (a value the simulation can't know, such as a random roll, isn't kept: the read falls back to its input)
        if let (Some("SetStringIndexedNumber"), &[key, value]) = (call.method.as_deref(), call.arguments.as_slice()) {
            let value = self.eval(code, value, run);
            let key = self.text_of(code, key);
            let is_known = matches!(value, Value::Number(..) | Value::Symbol(_));
            run.indexed.insert(key, is_known.then_some(value));
        }

        if let Some(mut follower) = run.follower.take() {
            self.follow(&mut follower, code, expr, call, run);
            run.follower = Some(follower);
        }
        true
    }

    // --- expressions ---

    pub fn eval(&mut self, code: Code<'a>, expr: ExprId, run: &mut Run<'a>) -> Value {
        let mut expr = expr;
        while let LuaExprKind::Paren(inner) = code.kind(expr) {
            expr = *inner;
        }
        if !self.work(1) || !self.enter() {
            return Value::Unknown;
        }
        let value = match code.kind(expr) {
            LuaExprKind::Number(value) => Value::number(*value),
            LuaExprKind::Constant("nil") => Value::Nil,
            LuaExprKind::Constant(word) => Value::Bool(*word == "true"),
            LuaExprKind::Name(name) => self.eval_name(name, run),
            LuaExprKind::Call(call) => self.eval_call(code, expr, call, run),
            LuaExprKind::Field { .. } | LuaExprKind::Index { .. } => self.eval_field(code, expr, run),
            LuaExprKind::Table(fields) => self.eval_table(code, fields, run),
            LuaExprKind::Binary { .. } => self.eval_binary(code, expr, run),
            LuaExprKind::Unary { operator, operand } => match (*operator, self.eval(code, *operand, run)) {
                ("not", Value::Unknown) => Value::Unknown,
                ("not", value) => Value::Bool(!value.is_truthy()),
                (_, Value::Number(value, _)) => Value::number(-value),
                _ => Value::Unknown,
            },
            LuaExprKind::String | LuaExprKind::Function(_) | LuaExprKind::Paren(_) => Value::Unknown,
        };
        self.leave();
        value
    }

    fn eval_name(&mut self, name: &str, run: &Run<'a>) -> Value {
        let data = self.data;
        self.work(name.len() / 32);
        // The goal's weight table by name (passed to an EZOP helper: EZOP_CActLot(tbl, act, weight, …))
        if !run.foreign && data.goal.weight_table.as_deref() == Some(name) {
            return Value::WeightTable;
        }
        if let Some(local) = run.locals.get(name) {
            return local.clone();
        }
        if !run.foreign {
            if let Some(global) = data.input(name) {
                return global;
            }
            // A main chunk local (an upvalue of the goal's functions): as Activate last left it, else as the chunk set it
            if data.chunk_names.contains(name) {
                let value = data.last_chunk.get(name).or_else(|| data.chunk_values.get(name));
                return value.cloned().unwrap_or(Value::Nil);
            }
        }
        // (a constant's number keeps its name, so a target ID isn't taken for an animation ID; see step_of)
        match data.library.constants.get(name) {
            Some(&value) => Value::Number(value, Some(name.into())),
            None if data.is_constant_name(name) => Value::symbol(name),
            None => Value::Nil,
        }
    }

    fn eval_call(&mut self, code: Code<'a>, expr: ExprId, call: &'a LuaCall, run: &mut Run<'a>) -> Value {
        let data = self.data;
        if is_cooldown(code, call) {
            let key = Data::cooldown_key(self.text_of(code, call.arguments[2]));
            if data.is_on(&key) {
                return Value::number(0.0);
            }
            return self.eval(code, call.arguments[4], run);
        }

        // A string-indexed number the script has set (Activate starts with ai:SetStringIndexedNumber("Dist_Step_Small", 2))
        if let (Some("GetStringIndexedNumber"), &[key]) = (call.method.as_deref(), call.arguments.as_slice()) {
            if !run.foreign {
                let key = self.text_of(code, key);
                let last = || data.last_indexed.get(key).filter(|_| run.starts_from_last);
                if let Some(stored) = run.indexed.get(key).map_or_else(last, Option::as_ref) {
                    return stored.clone();
                }
            }
        }

        if run.live && self.world.scene.is_some() {
            // Live: a helper the scene answers runs its own code with these argument values (SpaceCheck(ai, goal, 45,
            // dist)); undecided, it falls back to its input below
            if let Some(helper) = self.helper(code, call) {
                let value = self.call_helper(helper, code, call, run);
                if !value.is_unknown() {
                    return value;
                }
            }
            // Live: a navmesh line check, with the length as the caller has it (the ground is flat and open)
            if let Some(mesh) = navmesh_value(code, call, |length| self.eval(code, length, run).as_number()) {
                return value_of_answer(mesh);
            }
            // Live (the simulation, or planning an act): where the characters stand answers the distance and facing
            if let Some(scene) = self.scene_value(code, call) {
                return value_of_answer(scene);
            }
        }

        // Running the Interrupt: which interrupt happened, and the SpEffect that set it off
        if let (Some((kind, sp_effect)), &[argument]) = (&run.interrupt, call.arguments.as_slice()) {
            match call.method.as_deref() {
                Some("IsInterupt") => {
                    if let Some(name) = code.name(argument) {
                        let tested = name.strip_prefix(super::LuaBattleGoal::INTERRUPT_PREFIX);
                        return Value::Bool(tested == Some(kind.as_str()));
                    }
                }
                Some("GetSpecialEffectActivateInterruptId") => {
                    let is_it = sp_effect.is_some_and(|fired| code.number(argument) == Some(fired.into()));
                    return Value::Bool(is_it);
                }
                _ => {}
            }
        }

        // What the character's rows say about it (its radius, resident SpEffects, think param): in Activate and in
        // the act functions alike
        let npc = self.world.npc;
        if let Some(value) = npc.and_then(|npc| npc_value(npc, code, call, |name| data.constant(name))) {
            return value_of_answer(value);
        }

        // Planning without a scene: the distance given
        if let (Some(distance), Some("GetDist" | "GetDistXZ" | "GetOriginDist"), &[target]) =
            (run.target_distance, call.method.as_deref(), call.arguments.as_slice())
        {
            if code.is_name(target, "TARGET_ENE_0") {
                return Value::number(distance);
            }
        }

        if !run.foreign {
            let text = self.text_of(code, expr);
            if let Some(input) = data.input(text) {
                return input;
            }
        }
        // A random roll the situation doesn't set (in an act function): its middle
        if let Some((low, high)) = random_range(code, call).filter(|_| run.target_distance.is_some()) {
            let middle = (low + high) / 2.0;
            let is_int = call.method.as_deref() == Some("GetRandam_Int");
            return Value::number(if is_int { middle.round_ties_even() } else { middle });
        }
        Value::Unknown
    }

    /// `a.b[c].d` …: tables the script builds (an EZOP operation record), read by index and field; a field of a constant
    /// table (EZOP_OPERATION.MOVE_APPROACH) is that name. Such a chain can be of any length, so this is a loop.
    fn eval_field(&mut self, code: Code<'a>, expr: ExprId, run: &mut Run<'a>) -> Value {
        enum Part<'a> {
            Name(&'a str),
            Key(ExprId),
        }
        let mut parts = Vec::new();
        let mut next = expr;
        let mut value = loop {
            match code.kind(next) {
                LuaExprKind::Field { object, name } => {
                    parts.push(Part::Name(name));
                    next = *object;
                }
                LuaExprKind::Index { object, key } => {
                    let weights = self.data.goal.weight_table.as_ref().filter(|_| !run.foreign);
                    if let Some(act) = weights.and_then(|weights| code.numbered_field(next, weights)) {
                        break Value::number(run.result.weights.get(&act).copied().unwrap_or_default());
                    }
                    parts.push(Part::Key(*key));
                    next = *object;
                }
                _ => break self.eval(code, next, run),
            }
        };
        for part in parts.into_iter().rev() {
            if !self.work(1) {
                return Value::Unknown;
            }
            value = match (value, part) {
                (Value::Table(table), Part::Key(key)) => {
                    let key = self.eval(code, key, run);
                    Table::key_of(&key).map_or(Value::Nil, |key| table.get(&key))
                }
                (Value::Table(table), Part::Name(name)) => table.get(&Table::key_of_name(name)),
                (Value::Symbol(owner), Part::Name(name)) => {
                    self.work(owner.len() / 32);
                    Value::Symbol(format!("{owner}.{name}").into())
                }
                _ => Value::Unknown,
            };
        }
        value
    }

    /// A table constructor's value: positional fields from 1, [key] = value, name = value
    fn eval_table(&mut self, code: Code<'a>, fields: &[LuaTableField], run: &mut Run<'a>) -> Value {
        let mut table = Table::default();
        let mut next = 1;
        for field in fields {
            let key = match (field.key, &field.name) {
                (Some(key), _) => Table::key_of(&self.eval(code, key, run)),
                (None, Some(name)) => Some(Table::key_of_name(name)),
                (None, None) => {
                    next += 1;
                    Some(format!("n:{}", next - 1))
                }
            };
            if let Some(key) = key {
                let value = self.eval(code, field.value, run);
                table.items.insert(key, value);
            }
        }
        Value::Table(Arc::new(table))
    }

    /// `a + b + c` … is each inside the next one's left side. Such a chain can be of any length, so this is a loop.
    fn eval_binary(&mut self, code: Code<'a>, expr: ExprId, run: &mut Run<'a>) -> Value {
        let mut parts = Vec::new();
        let mut first = expr;
        while let LuaExprKind::Binary { operator, left, right } = code.kind(first) {
            parts.push((*operator, *right));
            first = *left;
        }
        let mut value = self.eval(code, first, run);
        for (operator, right) in parts.into_iter().rev() {
            if !self.work(1) {
                return Value::Unknown;
            }
            value = match operator {
                // They stop at what decides, and give one of their operands, as in Lua
                "and" | "or" if value.is_unknown() => Value::Unknown,
                "and" if !value.is_truthy() => value,
                "or" if value.is_truthy() => value,
                "and" | "or" => self.eval(code, right, run),
                _ => {
                    let right = self.eval(code, right, run);
                    combine(operator, &value, &right)
                }
            };
        }
        value
    }
}

fn value_of_answer(answer: LuaAnswer) -> Value {
    match answer {
        LuaAnswer::Bool(value) => Value::Bool(value),
        LuaAnswer::Number(value) => Value::number(value),
    }
}

fn combine(operator: &str, x: &Value, y: &Value) -> Value {
    if x.is_unknown() || y.is_unknown() {
        return Value::Unknown;
    }
    match operator {
        "==" => return Value::Bool(x.is_same(y)),
        "~=" => return Value::Bool(!x.is_same(y)),
        _ => {}
    }
    let (Some(x), Some(y)) = (x.as_number(), y.as_number()) else { return Value::Unknown };
    match operator {
        "+" => Value::number(x + y),
        "-" => Value::number(x - y),
        "*" => Value::number(x * y),
        "/" => Value::number(x / y),
        "^" => Value::number(x.powf(y)),
        "<" => Value::Bool(x < y),
        "<=" => Value::Bool(x <= y),
        ">" => Value::Bool(x > y),
        ">=" => Value::Bool(x >= y),
        _ => {
            debug_assert!(!is_arithmetic(operator));
            Value::Unknown
        }
    }
}
