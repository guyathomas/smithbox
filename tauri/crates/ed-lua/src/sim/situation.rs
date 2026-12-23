use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexSet;
use sb_lua::lua_lang::{chars, BlockId, ExprId, LuaCall, LuaExprKind, LuaParseResult, LuaStatKind, StatId};

use super::battle_goal::{LuaBattleGoal, LuaGoalKind};
use super::code::{is_arithmetic, is_cooldown, random_range, Code, LuaSpan};
use super::machine::{Callable, Helpers, Machine, Run};
use super::message::LuaSimMessage;
use super::numbers::format_number;
use super::plan::{LuaActStep, LuaInterruptResult};
use super::value::Value;
use super::world::{is_npc_query, is_scene_query, npc_value, LuaAnswer, LuaWorld};

/// How often a use of a local may be noted on the calls it is set from. A script with thousands of both, which no game has,
/// would take minutes and gigabytes.
const MAX_MARKS: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LuaInputKind {
    #[default]
    Boolean,
    Number,
    /// One of the named constants the value is compared with (ROLE_TYPE_Kankyaku, …), or "other"
    Choice,
}

/// What an input is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaInputLabel {
    /// The local it is stored in (targetDist), else a short form of the call
    Text(String),
    Message(LuaSimMessage),
}

/// One thing Goal.Activate's conditions depend on that the script can't work out itself: a call into the game
/// (ai:GetDist(TARGET_ENE_0), ai:IsInsideTargetCustom(…)), a script helper, or a global. The user sets its value.
#[derive(Debug, Clone)]
pub struct LuaSituationInput {
    /// What identifies it: the call's source text, a global's name, or "cooldown:<anim>"
    pub key: String,
    pub label: LuaInputLabel,
    /// The full source (the call), for a tooltip: `LuaParseResult::source_of` gives the text
    pub detail: LuaSpan,
    pub line: usize,

    pub kind: LuaInputKind,
    pub number: f64,
    pub boolean: bool,
    /// For a Choice: the constant it is, or `None` for one the script never compares with
    pub choice: Option<String>,
    /// For a Choice: the constants it is compared with, in first-use order
    pub choices: IndexSet<String>,

    // Kind hints from the static pass
    used_as_number: bool,
    used_as_boolean: bool,
    /// A random roll or HP rate: a number box, even when it is only tested for truth
    prefers_number: bool,

    /// A question about where the characters stand (distance, facing, angles: see `LuaSituation::scene_value`):
    /// the call, which the simulation answers from the scene
    pub scene_query: Option<ExprId>,
    /// For an EZOP cooldown (AC6): the act it is about (the simulation knows when that act last ran)
    pub cooldown_act: Option<i64>,
    /// For ai:GetStringIndexedNumber(key): the key's source text ("Dist_Step_Small"); the script may set it
    pub indexed_key: Option<String>,
    /// A SetCoolTime input: the animation and seconds, which the simulation checks against what it played
    pub cooldown_animation: Option<i64>,
    pub cooldown_seconds: Option<f64>,

    /// A question the character's NpcParam / NpcThinkParam rows answer (see `LuaSituation::npc_value`)
    pub npc_query: Option<ExprId>,
    /// Answered by the NPC rows at the last evaluation (the value shown is theirs, not the user's)
    pub from_npc: bool,
}

impl LuaSituationInput {
    /// Set by the simulation, not the user, while it runs
    pub fn is_live(&self) -> bool {
        self.scene_query.is_some() || self.cooldown_animation.is_some() || self.cooldown_act.is_some()
    }
}

/// Something the user should know about a run: a condition that couldn't be decided (counted as false), a statement skipped
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaNote {
    pub line: usize,
    pub message: LuaSimMessage,
}

/// What one evaluation of Goal.Activate gives: each act's final weight, and what was set on the way
#[derive(Debug, Clone, Default)]
pub struct LuaSituationResult {
    pub weights: BTreeMap<i32, f64>,
    /// The weight literals the run assigned (their first token), to show which situations ran
    pub assigned_literals: HashSet<usize>,
    pub notes: Vec<LuaNote>,
    /// The line of the last weight assignment that ran (the situation's own block)
    pub last_weight_line: usize,
}

impl LuaSituationResult {
    /// Each act's share of the total weight, as a percentage (0 when nothing has weight)
    pub fn percentages(&self) -> BTreeMap<i32, f64> {
        let total = self.weights.values().filter(|&&weight| weight > 0.0).fold(0.0, |sum, weight| sum + weight);
        let share = |weight: f64| if total > 0.0 && weight > 0.0 { 100.0 * weight / total } else { 0.0 };
        self.weights.iter().map(|(&act, &weight)| (act, share(weight))).collect()
    }
}

/// What the scripts of a game share (aicommon), for the scripts that use it.
#[derive(Debug, Clone, Default)]
pub struct LuaLibrary {
    /// Numeric global constants (goal IDs, enums), to compare by value
    pub constants: HashMap<String, f64>,
    /// Global functions by name (SpaceCheck, …), run when a script calls one
    pub functions: HashMap<String, (Arc<LuaParseResult>, ExprId)>,
}

impl LuaLibrary {
    /// A script of the library, as `LuaDefinitionIndex` reads them one after the other: the last value of a constant counts,
    /// and the first function of a name. `is_complete` is false for a script the decompiler couldn't fully turn into text: its
    /// functions are missing code, so running one would give a wrong answer.
    pub fn add(&mut self, script: &Arc<LuaParseResult>, is_complete: bool) {
        let Some(tree) = &script.tree else { return };
        if is_complete {
            for (name, function) in tree.global_functions() {
                self.functions.entry(name.into()).or_insert_with(|| (script.clone(), function));
            }
        }
        for stat in tree.top_level() {
            let LuaStatKind::Assign { targets, values } = &stat.kind else { continue };
            if let (&[target], &[value]) = (targets.as_slice(), values.as_slice()) {
                if let (Some(name), Some(value)) = (tree.name(target), tree.as_number(value)) {
                    self.constants.insert(name.into(), value);
                }
            }
        }
    }
}

/// Where an input is.
#[derive(Debug, Clone, Copy)]
enum Slot {
    /// In `Data::inputs`
    Shown(usize),
    /// Nothing the acts depend on reads it. It counts as false.
    Hidden,
}

/// What a run reads and doesn't change.
#[derive(Debug, Clone)]
pub(super) struct Data {
    pub goal: Arc<LuaBattleGoal>,
    pub library: Arc<LuaLibrary>,
    inputs: Vec<LuaSituationInput>,
    by_key: HashMap<String, Slot>,

    /// The main chunk's locals: their names, and the values it gives them (see `LuaSituation::new`); what the last
    /// evaluation left them at (Activate can set them: f0_local15 = 1), for act planning and the Interrupt
    pub chunk_names: HashSet<String>,
    pub chunk_values: HashMap<String, Value>,
    pub last_chunk: HashMap<String, Value>,

    /// The string-indexed numbers the last evaluation left set (they stay on the character): act planning and the
    /// Interrupt read them
    pub last_indexed: HashMap<String, Value>,
}

impl Data {
    pub fn constant(&self, name: &str) -> Option<f64> {
        self.library.constants.get(name).copied()
    }

    /// A name aicommon defines, or one that looks like a constant
    pub fn is_constant_name(&self, name: &str) -> bool {
        self.library.constants.contains_key(name) || looks_like_constant(name)
    }

    /// Global functions a call may name: the script's own, then aicommon's
    pub fn function_named<'a>(&'a self, own: Code<'a>, name: &str) -> Option<Callable<'a>> {
        if let Some(&function) = self.goal.functions.get(name) {
            return Some(Callable { code: own, function: own.function(function)? });
        }
        let (script, function) = self.library.functions.get(name)?;
        let code = Code::of(script)?;
        Some(Callable { code, function: code.function(*function)? })
    }

    /// AC6's EZOP_SetCoolTime(ai, tbl, act, seconds, weight), on the goal's weight table
    pub fn is_ezop_cooldown(&self, code: Code, call: &LuaCall) -> bool {
        code.plain_callee(call) == Some("EZOP_SetCoolTime")
            && call.arguments.len() >= 5
            && self.is_weight_table(code, call.arguments[1])
    }

    /// A call statement handing the goal's weight table to a function (EZOP_CActLot(tbl, …)), which may set weights
    pub fn passes_weight_table(&self, code: Code, call: &LuaCall) -> bool {
        call.arguments.iter().any(|&argument| self.is_weight_table(code, argument))
    }

    fn is_weight_table(&self, code: Code, expr: ExprId) -> bool {
        self.goal.weight_table.as_deref().is_some_and(|table| code.is_name(expr, table))
    }

    pub fn cooldown_key(animation: &str) -> String {
        format!("cooldown:{animation}")
    }

    pub fn ezop_cooldown_key(act: &str) -> String {
        format!("cooldown-act:{act}")
    }

    /// Whether a yes-or-no input is set
    pub fn is_on(&self, key: &str) -> bool {
        matches!(self.by_key.get(key), Some(&Slot::Shown(index)) if self.inputs[index].boolean)
    }

    /// The value of an input, if there is such a one
    pub fn input(&self, key: &str) -> Option<Value> {
        let input = match *self.by_key.get(key)? {
            Slot::Shown(index) => &self.inputs[index],
            Slot::Hidden => return Some(Value::Bool(false)),
        };
        Some(match (input.kind, &input.choice) {
            (LuaInputKind::Boolean, _) => Value::Bool(input.boolean),
            (LuaInputKind::Number, _) => Value::number(input.number),
            // What no name in a script can be
            (LuaInputKind::Choice, None) => Value::symbol("\0other"),
            (LuaInputKind::Choice, Some(choice)) => {
                self.constant(choice).map_or_else(|| Value::symbol(choice), Value::number)
            }
        })
    }
}

/// Whether a name is written as the games write their constants: all capitals (TARGET_ENE_0, AI_DIR_TYPE_F), or an
/// all-capitals prefix before an underscore with a mixed-case name after it (ROLE_TYPE_Torimaki, ORDER_TYPE_Role,
/// INTERUPT_FindAttack, GOAL_COMMON_ApproachTarget). Locals (f2_local0) and globals in mixed case (BackSlash_Int)
/// aren't. A constant mistaken for a global would be read as an input of its own, so two of them compared would be
/// equal (ROLE_TYPE_Kankyaku == GetTeamOrder(…), both false).
pub fn looks_like_constant(name: &str) -> bool {
    if name.encode_utf16().nth(1).is_none() || !name.chars().next().is_some_and(chars::is_letter) {
        return false;
    }
    if !name.chars().any(chars::is_lower) {
        return name.chars().any(chars::is_letter);
    }
    name.split_once('_').is_some_and(|(prefix, _)| {
        prefix.encode_utf16().nth(1).is_some() && prefix.chars().all(|c| chars::is_upper(c) || chars::is_digit(c))
    })
}

/// Runs a battle goal's Goal.Activate for a situation the user describes. A static pass first finds everything its
/// conditions read from the game (the inputs) and how each is used: compared with numbers, used as a condition, or
/// compared with named constants. Evaluating then follows Activate's locals, if / elseif / else chains and weight
/// assignments with those values, as Lua would (nil and false are false, everything else true; SetCoolTime gives
/// 0 when the user marks its animation as recently used). Loops and other statements are skipped and noted.
///
/// A script that does too much, or nests too deep, isn't followed to its end: what a run found until then is given, and the
/// last of its notes is `LuaSimMessage::TooMuch`.
#[derive(Debug, Clone)]
pub struct LuaSituation {
    data: Data,
    helpers: Helpers,
    indexed_set_by_script: usize,

    /// Set while the simulation runs: `evaluate` answers scene queries from the scene, not the inputs
    pub live: bool,
}

impl LuaSituation {
    pub fn new(goal: Arc<LuaBattleGoal>, library: Arc<LuaLibrary>) -> Self {
        let data = Data {
            goal: goal.clone(),
            library,
            inputs: Vec::new(),
            by_key: HashMap::new(),
            chunk_names: HashSet::new(),
            chunk_values: HashMap::new(),
            last_chunk: HashMap::new(),
            last_indexed: HashMap::new(),
        };
        let mut situation = Self { data, helpers: Helpers::new(), indexed_set_by_script: 0, live: false };
        let Some(code) = Code::of(&goal.script) else { return situation };
        situation.read_chunk(code);

        let mut reader = Reader {
            data: &situation.data,
            helpers: &mut situation.helpers,
            code,
            declared: None,
            inputs: Vec::new(),
            by_key: HashMap::new(),
            local_inputs: HashMap::new(),
            marks: 0,
        };
        let Some(activate) = code.body(goal.activate) else { return situation };
        reader.collect(activate);
        let Reader { mut inputs, by_key, .. } = reader;

        // Only what a condition or a weight reads is shown: a call whose result nothing tests (an act function
        // registration, a local never compared) can't change which act is picked. Evaluation still knows them all.
        let is_read =
            |input: &LuaSituationInput| input.used_as_number || input.used_as_boolean || !input.choices.is_empty();

        // A string-indexed number Activate always sets first (ai:SetStringIndexedNumber("Dist_Step_Small", 2) at its
        // top level) is the script's value, not the user's: no input. One set only on some branches stays an input
        // (the value an earlier Activate left).
        let always_set: HashSet<&str> =
            code.tree.stats_of(activate).filter_map(|stat| situation.data.key_set_by(code, &stat.kind)).collect();
        let is_set_by_script = |input: &LuaSituationInput| {
            input.indexed_key.as_deref().is_some_and(|key| always_set.contains(key)) && is_read(input)
        };
        let indexed_set_by_script = inputs.iter().filter(|input| is_set_by_script(input)).count();

        let mut shown = 0;
        let slots: Vec<Slot> = inputs
            .iter()
            .map(|input| {
                if !is_read(input) || is_set_by_script(input) {
                    return Slot::Hidden;
                }
                shown += 1;
                Slot::Shown(shown - 1)
            })
            .collect();
        inputs.retain(|input| is_read(input) && !is_set_by_script(input));

        for input in &mut inputs {
            input.kind = if !input.choices.is_empty() {
                LuaInputKind::Choice
            } else if input.used_as_number || input.prefers_number && !input.used_as_boolean {
                LuaInputKind::Number
            } else {
                LuaInputKind::Boolean
            };
            // A choice starts on the first constant compared; a team role on none of them (no role named: the attacker,
            // as a lone enemy is), not on the first role the script happens to test (the spectator)
            if !input.key.contains(":GetTeamOrder(") {
                input.choice = input.choices.first().cloned();
            }
        }

        situation.indexed_set_by_script = indexed_set_by_script;
        situation.data.by_key = by_key.into_iter().map(|(key, index)| (key, slots[index])).collect();
        situation.data.inputs = inputs;
        situation
    }

    /// The main chunk's locals, as it sets them when the script loads (BB: local f0_local2 = 2.6 - f0_local0; AC6: local
    /// f0_local3 = {_GOOD = 1, …}, compared as f0_local3._GOOD): the goal's functions read them. A value the simulation
    /// can't know is left out (read as nil).
    fn read_chunk(&mut self, code: Code) {
        let mut values = HashMap::new();
        let mut names = HashSet::new();
        let mut machine = Machine::new(&self.data, &mut self.helpers, LuaWorld::default(), code);
        let mut chunk = Run::default();
        for stat in code.tree.top_level() {
            let LuaStatKind::Local { names: declared, values: given } = &stat.kind else { continue };
            for (index, name) in declared.iter().enumerate() {
                let value = given.get(index).map_or(Value::Nil, |&value| machine.eval(code, value, &mut chunk));
                chunk.locals.insert(name, value.clone());
                if matches!(value, Value::Number(..) | Value::Bool(_) | Value::Symbol(_) | Value::Table(_)) {
                    values.insert(name.clone(), value);
                }
                names.insert(name.clone());
            }
        }
        self.data.chunk_names = names;
        self.data.chunk_values = values;
    }

    pub fn goal(&self) -> &Arc<LuaBattleGoal> {
        &self.data.goal
    }

    /// What the user sets, in the order Activate reads it
    pub fn inputs(&self) -> &[LuaSituationInput] {
        &self.data.inputs
    }

    /// For setting `number`, `boolean` and `choice`
    pub fn inputs_mut(&mut self) -> &mut [LuaSituationInput] {
        &mut self.data.inputs
    }

    /// Takes over what the user set in an earlier situation of the same script, before an edit: inputs match by their key,
    /// and only those of the same kind (`LuaBattleView.Rebuild`)
    pub fn keep_values_of(&mut self, earlier: &Self) {
        for input in &mut self.data.inputs {
            let Some(&Slot::Shown(index)) = earlier.data.by_key.get(&input.key) else { continue };
            let old = &earlier.data.inputs[index];
            if old.kind != input.kind {
                continue;
            }
            input.boolean = old.boolean;
            input.number = old.number;
            if old.choice.as_ref().is_none_or(|choice| input.choices.contains(choice)) {
                input.choice.clone_from(&old.choice);
            }
        }
    }

    /// The GetStringIndexedNumber reads that aren't inputs, as Activate always sets their key first
    pub fn indexed_set_by_script(&self) -> usize {
        self.indexed_set_by_script
    }

    /// The NPC's answer to an NPC query of the goal's script (`LuaSituationInput::npc_query`), or `None` when it has none:
    /// the map hit radius; true for a resident SpEffect (any other is the user's to set, as events and the TAE give them); a
    /// NpcThinkParam field's value
    pub fn npc_value(&self, world: &LuaWorld, query: ExprId) -> Option<LuaAnswer> {
        let code = Code::of(&self.data.goal.script)?;
        npc_value(world.npc?, code, code.call(query)?, |name| self.data.constant(name))
    }

    /// The scene's answer to a scene query of the goal's script (`LuaSituationInput::scene_query`), or `None` without a scene
    /// or for a query it can't answer
    pub fn scene_value(&mut self, world: &LuaWorld, query: ExprId) -> Option<LuaAnswer> {
        self.scene_value_within(world, query, &mut 0)
    }

    /// As `scene_value`, for one of several questions that may do only as much together as one run: `work` is what the ones
    /// before it did
    pub(super) fn scene_value_within(
        &mut self,
        world: &LuaWorld,
        query: ExprId,
        work: &mut usize,
    ) -> Option<LuaAnswer> {
        let code = Code::of(&self.data.goal.script)?;
        let mut machine = Machine::new(&self.data, &mut self.helpers, *world, code);
        machine.done = *work;
        let answer = machine.scene_value(code, code.call(query)?);
        *work = machine.done;
        answer
    }

    /// Shows the NPC's answers in their inputs (which then can't be set), and frees the rest
    fn apply_npc(&mut self, world: &LuaWorld) {
        for index in 0..self.data.inputs.len() {
            let answer = self.data.inputs[index].npc_query.and_then(|query| self.npc_value(world, query));
            let Data { inputs, library, .. } = &mut self.data;
            let input = &mut inputs[index];
            input.from_npc = answer.is_some();
            match answer {
                Some(LuaAnswer::Bool(value)) => {
                    input.boolean = value;
                    input.number = if value { 1.0 } else { 0.0 };
                }
                Some(LuaAnswer::Number(value)) => {
                    input.number = value;
                    input.boolean = value != 0.0;
                    // A choice: the constant of that value, else "other"
                    if input.kind == LuaInputKind::Choice {
                        let is_it = |choice: &&String| library.constants.get(*choice) == Some(&value);
                        input.choice = input.choices.iter().find(is_it).cloned();
                    }
                }
                None => {}
            }
        }
    }

    /// Runs Activate with the inputs' current values
    pub fn evaluate(&mut self, world: &LuaWorld) -> LuaSituationResult {
        self.apply_npc(world);
        let goal = self.data.goal.clone();
        let Some(code) = Code::of(&goal.script) else { return LuaSituationResult::default() };
        let mut machine = Machine::new(&self.data, &mut self.helpers, *world, code);
        let mut run = Run { live: self.live && world.scene.is_some(), ..Run::default() };
        run.result.weights = goal.acts.keys().map(|&act| (act, 0.0)).collect();
        if let Some(body) = code.body(goal.activate) {
            machine.exec(code, body, &mut run);
        }
        if machine.gave_up {
            run.result.notes.push(LuaNote { line: goal.activate_line, message: LuaSimMessage::TooMuch });
        }
        let Run { locals, mut result, indexed, .. } = run;
        // A direct goal: Activate is the one act, so it is always the one picked
        if goal.kind == LuaGoalKind::Direct {
            result.weights.insert(LuaBattleGoal::DIRECT_ACT, 100.0);
        }
        let indexed: HashMap<_, _> =
            indexed.into_iter().filter_map(|(key, value)| Some((key.into(), value?))).collect();
        let is_of_chunk = |(name, _): &(&str, Value)| self.data.chunk_names.contains(*name);
        let chunk: HashMap<_, _> =
            locals.into_iter().filter(is_of_chunk).map(|(name, value)| (name.to_string(), value)).collect();
        self.data.last_indexed = indexed;
        self.data.last_chunk = chunk;
        result
    }

    /// What an act does in this situation, as steps for the viewer: its function runs with the situation's values
    /// (ai:GetDist(TARGET_ENE_0) is the live distance to the target; a random roll is its middle), and each sub-goal
    /// on a branch that runs becomes a step, in order. Approach_Act_Flex (aicommon's approach helper) is followed
    /// as the game would: walk or run by distance, then approach if further than its distance.
    pub fn plan_act(&mut self, world: &LuaWorld, act: i32, target_distance: f64) -> Vec<LuaActStep> {
        let goal = self.data.goal.clone();
        let Some(act) = goal.acts.get(&act) else { return Vec::new() };
        self.plan_function(world, act.function_node, target_distance, act.odds_clause)
    }

    /// As `plan_act`, for any function of the goal (the after function, …ActAfter_AdjustSpace). `odds_act` is for an odds
    /// goal's act: the clause of Activate's odds chain to run (the function is Activate).
    pub fn plan_function(
        &mut self,
        world: &LuaWorld,
        function: Option<ExprId>,
        target_distance: f64,
        odds_act: Option<usize>,
    ) -> Vec<LuaActStep> {
        let (Some(function), Some(code)) = (function, Code::of(&self.data.goal.script)) else { return Vec::new() };
        let mut machine = Machine::new(&self.data, &mut self.helpers, *world, code);
        machine.plan_function(function, target_distance, odds_act, 0)
    }

    /// Runs Goal.Interrupt for an interrupt, as the game calls it, with the situation's values (and the scene and the
    /// NPC answering as they do for Activate): IsInterupt(INTERUPT_x) is true for that type only, and
    /// GetSpecialEffectActivateInterruptId(id) for that SpEffect only. Gives whether it handled the interrupt (returned
    /// true), whether it cleared the current sub-goals, and the steps it queued: its sub-goals, and the sub-goals of the
    /// script's functions it calls (an act function), as act planning reads them.
    ///
    /// `kind` is the INTERUPT_ type without the prefix (ActivateSpecialEffect, Damaged, …).
    pub fn run_interrupt(
        &mut self,
        world: &LuaWorld,
        kind: &str,
        sp_effect: Option<i32>,
        target_distance: f64,
    ) -> LuaInterruptResult {
        let result = LuaInterruptResult { kind: kind.into(), sp_effect, ..Default::default() };
        let goal = self.data.goal.clone();
        let Some(interrupt) = goal.interrupt else { return result };
        self.apply_npc(world);
        let Some(code) = Code::of(&goal.script) else { return result };
        Machine::new(&self.data, &mut self.helpers, *world, code).run_interrupt(interrupt, result, target_distance)
    }
}

impl Data {
    /// The key a statement gives a value the simulation knows (ai:SetStringIndexedNumber(key, 2))
    fn key_set_by<'a>(&self, code: Code<'a>, stat: &LuaStatKind) -> Option<&'a str> {
        let LuaStatKind::Call { call } = stat else { return None };
        let call = code.call(*call)?;
        let (Some("SetStringIndexedNumber"), &[key, value]) = (call.method.as_deref(), call.arguments.as_slice())
        else {
            return None;
        };
        let is_known = code.number(value).is_some() || code.name(value).is_some_and(|name| self.is_constant_name(name));
        is_known.then(|| code.parse.source_of(&code.tree[key]))
    }
}

/// How the value of an expression is used
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Hint {
    Boolean,
    Number,
}

/// A use of a value: what it is taken for, or the constant it is compared with
type Use<'a> = (Option<Hint>, Option<&'a str>);

/// The calls a local is set from (local targetDist = ai:GetDist(TARGET_ENE_0))
#[derive(Default)]
struct LocalInputs<'a> {
    inputs: IndexSet<usize>,
    /// How many of them know about each use of the local so far
    marked: HashMap<Use<'a>, usize>,
}

/// The static pass: the inputs, and how each is used.
struct Reader<'a> {
    data: &'a Data,
    helpers: &'a mut Helpers,
    code: Code<'a>,
    /// Every name declared in Activate, once it is needed
    declared: Option<HashSet<&'a str>>,
    inputs: Vec<LuaSituationInput>,
    by_key: HashMap<String, usize>,
    local_inputs: HashMap<&'a str, LocalInputs<'a>>,
    marks: usize,
}

/// What is still to be read. A list of it in place of recursion: scripts can nest deeper than the stack is.
enum Pending<'a> {
    Block(BlockId),
    Stat(StatId),
    Bind(&'a str, ExprId),
    Visit(ExprId, Use<'a>),
}

impl<'a> Reader<'a> {
    fn collect(&mut self, block: BlockId) {
        let mut pending = vec![Pending::Block(block)];
        while let Some(next) = pending.pop() {
            // What this one has to read comes before the rest, in order
            let from = pending.len();
            match next {
                Pending::Block(block) => {
                    pending.extend(self.code.tree[block].stats.iter().map(|&stat| Pending::Stat(stat)));
                }
                Pending::Stat(stat) => self.collect_stat(stat, &mut pending),
                Pending::Bind(name, value) => self.bind(name, value, &mut pending),
                Pending::Visit(expr, used) => self.visit(expr, used, &mut pending),
            }
            pending[from..].reverse();
        }
    }

    fn collect_stat(&mut self, stat: StatId, pending: &mut Vec<Pending<'a>>) {
        let (code, goal) = (self.code, &self.data.goal);
        match &code.tree[stat].kind {
            LuaStatKind::Local { names, values } => {
                pending.extend(names.iter().zip(values).map(|(name, &value)| Pending::Bind(name, value)));
            }
            LuaStatKind::Assign { targets, values } => {
                for (&target, &value) in targets.iter().zip(values) {
                    match code.kind(target) {
                        LuaExprKind::Name(name) => pending.push(Pending::Bind(name, value)),
                        // weights[n] = <value>: what the value reads decides a weight
                        LuaExprKind::Index { object, .. } if self.data.is_weight_table(code, *object) => {
                            pending.push(Pending::Visit(value, (Some(Hint::Number), None)));
                        }
                        // Other tables (the act functions: funcs[n] = REGIST_FUNC(…), the params) don't change the weights
                        _ => {}
                    }
                }
            }
            // An odds goal's chain: what its terms read decides the weights; the roll and the branches (an act's own
            // plan) don't
            LuaStatKind::If { .. } if goal.odds_chain == Some(stat) => {
                let terms = goal.acts.values().filter_map(|act| act.odds_term);
                pending.extend(terms.map(|term| Pending::Visit(term, (Some(Hint::Number), None))));
            }
            LuaStatKind::If { clauses, else_body } => {
                for clause in clauses {
                    pending.push(Pending::Visit(clause.condition, (Some(Hint::Boolean), None)));
                    pending.push(Pending::Block(clause.body));
                }
                pending.extend(else_body.map(Pending::Block));
            }
            LuaStatKind::Loop { body, .. } => pending.push(Pending::Block(*body)),
            LuaStatKind::Call { call: expr } => {
                let Some(call) = code.call(*expr) else { return };
                if self.data.is_ezop_cooldown(code, call) {
                    self.ezop_cooldown(*expr, call);
                } else if self.data.passes_weight_table(code, call) && self.is_helper(call) {
                    // A call handing over the weight table to a function the simulation runs (EZOP_CActLot(tbl, act, weight,
                    // otherwise, conditions…); not Common_Battle_Activate, which it doesn't): what its
                    // other arguments read decides the weight
                    let arguments = call.arguments.iter().skip(1);
                    pending.extend(arguments.map(|&argument| Pending::Visit(argument, (Some(Hint::Boolean), None))));
                }
            }
            LuaStatKind::Function { .. } | LuaStatKind::Return { .. } | LuaStatKind::Break => {}
        }
    }

    /// EZOP_SetCoolTime: whether the act ran within its seconds is the user's (or the simulation's) to say
    fn ezop_cooldown(&mut self, expr: ExprId, call: &LuaCall) {
        let (act, seconds) = (call.arguments[2], call.arguments[3]);
        let key = Data::ezop_cooldown_key(self.text(act));
        let index = self.input(key, expr, |reader| {
            let (act, seconds) = (reader.number_or_text(act), reader.number_or_text(seconds));
            LuaInputLabel::Message(LuaSimMessage::CooldownAct { act, seconds })
        });
        let input = &mut self.inputs[index];
        input.used_as_boolean = true;
        input.cooldown_act = self.code.number(act).map(|act| act as i64);
        input.cooldown_seconds = self.code.number(seconds);
    }

    /// name = <call> (local or not): the call is an input, named after the variable, and the variable's uses tell its
    /// kind. A variable can be set from several calls (f = ai:GetRandam_Int(10, 120) in one branch, (10, 80) in
    /// another): each is its own input, and every use of the variable marks all of them.
    fn bind(&mut self, name: &'a str, value: ExprId, pending: &mut Vec<Pending<'a>>) {
        let code = self.code;
        let Some(call) = code.call(value).filter(|call| !is_cooldown(code, call)) else {
            pending.push(Pending::Visit(value, (None, None)));
            return;
        };
        let index = self.call_input(value, call, |_| LuaInputLabel::Text(name.into()));
        self.local_inputs.entry(name).or_default().inputs.insert(index);

        let input = &mut self.inputs[index];
        // It starts in the middle, on a whole number even for GetRandam_Float
        if let Some((low, high)) = random_range(code, call) {
            input.prefers_number = true;
            input.number = ((low + high) / 2.0).round_ties_even();
        }
        if call.method.as_deref() == Some("GetHpRate") {
            input.prefers_number = true;
            input.number = 1.0;
        }
    }

    /// Registers the inputs an expression reads; `used` is how its value is used
    fn visit(&mut self, expr: ExprId, used: Use<'a>, pending: &mut Vec<Pending<'a>>) {
        let code = self.code;
        let (hint, _) = used;
        let number = (Some(Hint::Number), None);
        match code.kind(expr) {
            LuaExprKind::Call(call) if is_cooldown(code, call) => {
                let (animation, seconds) = (call.arguments[2], call.arguments[3]);
                let key = Data::cooldown_key(self.text(animation));
                let index = self.input(key, expr, |reader| {
                    let (animation, seconds) = (reader.number_or_text(animation), reader.number_or_text(seconds));
                    LuaInputLabel::Message(LuaSimMessage::Cooldown { animation, seconds })
                });
                let input = &mut self.inputs[index];
                input.used_as_boolean = true;
                input.cooldown_animation = code.number(animation).map(|animation| animation as i64);
                input.cooldown_seconds = code.number(seconds);
                pending.push(Pending::Visit(call.arguments[4], number));
            }
            LuaExprKind::Call(call) => {
                let index = self.call_input(expr, call, |reader| LuaInputLabel::Text(reader.short_call(call)));
                if let (Some("GetStringIndexedNumber"), &[key]) = (call.method.as_deref(), call.arguments.as_slice()) {
                    self.inputs[index].indexed_key = Some(self.text(key).into());
                }
                mark(&mut self.inputs[index], used);
            }
            LuaExprKind::Name(name) => {
                if let Some(local) = self.local_inputs.get_mut(name.as_str()) {
                    let marked = local.marked.entry(used).or_default();
                    for &index in local.inputs.get_range(*marked..).into_iter().flatten() {
                        self.marks += 1;
                        if self.marks <= MAX_MARKS {
                            mark(&mut self.inputs[index], used);
                        }
                    }
                    *marked = local.inputs.len();
                } else if !self.data.is_constant_name(name)
                    && !self.data.is_weight_table(code, expr)
                    && !self.is_declared(name)
                {
                    // A global the script reads (set elsewhere): the user sets it too. Locals the script computes
                    // aren't inputs (they are evaluated), and aren't distinguishable here, so only names never
                    // declared in Activate count
                    let index = self.input(name.clone(), expr, |_| LuaInputLabel::Text(name.clone()));
                    mark(&mut self.inputs[index], used);
                }
            }
            LuaExprKind::Binary { operator, left, right } => {
                let (of_left, of_right) = match *operator {
                    "==" | "~=" => (self.describe(*right), self.describe(*left)),
                    // They only compare numbers, whatever the other side is (dist <= randInt2)
                    "<" | "<=" | ">" | ">=" => {
                        let or_number = |(hint, constant): Use<'a>| (hint.or(Some(Hint::Number)), constant);
                        (or_number(self.describe(*right)), or_number(self.describe(*left)))
                    }
                    "and" | "or" => ((hint, None), (hint, None)),
                    operator if is_arithmetic(operator) => (number, number),
                    _ => ((None, None), (None, None)),
                };
                pending.push(Pending::Visit(*left, of_left));
                pending.push(Pending::Visit(*right, of_right));
            }
            LuaExprKind::Unary { operator, operand } => {
                let hint = if *operator == "not" { Hint::Boolean } else { Hint::Number };
                pending.push(Pending::Visit(*operand, (Some(hint), None)));
            }
            LuaExprKind::Paren(inner) => pending.push(Pending::Visit(*inner, used)),
            LuaExprKind::Index { key, .. } => pending.push(Pending::Visit(*key, number)),
            LuaExprKind::Number(_)
            | LuaExprKind::String
            | LuaExprKind::Constant(_)
            | LuaExprKind::Field { .. }
            | LuaExprKind::Function(_)
            | LuaExprKind::Table(_) => {}
        }
    }

    /// How the other side of a comparison makes this side be read: a number, a boolean, or a named constant
    fn describe(&self, other: ExprId) -> Use<'a> {
        let code = self.code;
        match code.kind(other) {
            LuaExprKind::Constant("true" | "false") => (Some(Hint::Boolean), None),
            LuaExprKind::Name(name) if self.data.is_constant_name(name) => (None, Some(name)),
            LuaExprKind::Binary { operator, .. } if is_arithmetic(operator) => (Some(Hint::Number), None),
            _ if code.number(other).is_some() => (Some(Hint::Number), None),
            _ => (None, None),
        }
    }

    fn is_declared(&mut self, name: &str) -> bool {
        let (data, code) = (self.data, self.code);
        let declared = self.declared.get_or_insert_with(|| {
            let mut names: HashSet<&str> = data.chunk_names.iter().map(String::as_str).collect();
            if let Some(activate) = code.function(data.goal.activate) {
                names.extend(activate.parameters.iter().map(String::as_str));
                for stat in code.tree.all_statements(activate.body) {
                    if let LuaStatKind::Local { names: declared, .. } = &code.tree[stat].kind {
                        names.extend(declared.iter().map(String::as_str));
                    }
                }
            }
            names
        });
        declared.contains(name)
    }

    fn input(&mut self, key: String, at: ExprId, label: impl FnOnce(&Self) -> LuaInputLabel) -> usize {
        if let Some(&index) = self.by_key.get(&key) {
            return index;
        }
        let input = LuaSituationInput {
            key: key.clone(),
            label: label(self),
            detail: self.code.span(at),
            line: self.code.line(at),
            kind: LuaInputKind::Boolean,
            number: 0.0,
            boolean: false,
            choice: None,
            choices: IndexSet::new(),
            used_as_number: false,
            used_as_boolean: false,
            prefers_number: false,
            scene_query: None,
            cooldown_act: None,
            indexed_key: None,
            cooldown_animation: None,
            cooldown_seconds: None,
            npc_query: None,
            from_npc: false,
        };
        self.by_key.insert(key, self.inputs.len());
        self.inputs.push(input);
        self.inputs.len() - 1
    }

    /// The input a call is, marked if the simulation answers it from the scene (distance, facing, angles), or if the NPC's
    /// rows may answer it
    fn call_input(&mut self, expr: ExprId, call: &'a LuaCall, label: impl FnOnce(&Self) -> LuaInputLabel) -> usize {
        let index = self.input(self.text(expr).into(), expr, label);
        // A scene query, or a helper the scene answers by running its code (SpaceCheck(ai, goal, 90, 1))
        if is_scene_query(self.code, call) || self.is_helper(call) {
            self.inputs[index].scene_query = Some(expr);
        }
        if is_npc_query(self.code, call) {
            self.inputs[index].npc_query = Some(expr);
        }
        index
    }

    fn is_helper(&mut self, call: &'a LuaCall) -> bool {
        Machine::new(self.data, self.helpers, LuaWorld::default(), self.code).helper(self.code, call).is_some()
    }

    fn text(&self, expr: ExprId) -> &'a str {
        self.code.parse.source_of(&self.code.tree[expr])
    }

    fn number_or_text(&self, expr: ExprId) -> String {
        self.code.number(expr).map_or_else(|| self.text(expr).into(), format_number)
    }

    /// name(arguments), cut at 48 characters
    fn short_call(&self, call: &LuaCall) -> String {
        const LONGEST: usize = 48;
        let name = call.method.as_deref().or_else(|| self.code.callee(call)).unwrap_or_else(|| self.text(call.callee));
        let mut text = format!("{name}(");
        for (index, &argument) in call.arguments.iter().enumerate() {
            text.push_str(if index > 0 { ", " } else { "" });
            // (an argument can be the rest of the script)
            text.extend(self.text(argument).chars().take(LONGEST + 1));
            if text.len() > LONGEST * 3 {
                break;
            }
        }
        text.push(')');
        if text.encode_utf16().count() <= LONGEST {
            return text;
        }
        let mut units = 0;
        text.chars().take_while(|c| (units += c.len_utf16(), units <= LONGEST - 3).1).chain("...)".chars()).collect()
    }
}

fn mark(input: &mut LuaSituationInput, (hint, compared_with): Use) {
    if let Some(constant) = compared_with {
        if !input.choices.contains(constant) {
            input.choices.insert(constant.into());
        }
        return;
    }
    match hint {
        Some(Hint::Number) => input.used_as_number = true,
        Some(Hint::Boolean) => input.used_as_boolean = true,
        None => {}
    }
}
