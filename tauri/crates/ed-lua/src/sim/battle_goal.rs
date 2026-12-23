use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_lua::lua_lang::{BlockId, ExprId, LuaExprKind, LuaParseResult, LuaStatKind, StatId, MIN_ANIMATION_ID};

use super::code::{Code, LuaSpan};
use super::numbers::format_number;

/// How many uses of special effects are listed. Acts that share a function list its uses again for each, which in a script
/// made for it could be any number.
const MAX_SP_EFFECTS: usize = 200_000;

/// A number literal in the source: its token range (a leading minus included) and value
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LuaLiteral {
    pub first: usize,
    pub last: usize,
    pub value: f64,
    pub line: usize,
}

impl LuaLiteral {
    pub fn text(&self) -> String {
        format_number(self.value)
    }
}

/// One act: the function Common_Battle_Activate runs when the act is picked
#[derive(Debug, Clone, Default)]
pub struct LuaAct {
    pub id: i32,
    pub function: Option<String>,
    pub register_line: usize,
    /// The act function's definition line; 0 when it isn't defined in this script
    pub function_line: usize,
    /// The act function itself, if it is defined in this script, for planning what the act does
    pub function_node: Option<ExprId>,
    /// An odds goal's act: its clause of the odds chain (`function_node` is then Activate), and the weight term
    pub odds_clause: Option<usize>,
    pub odds_term: Option<ExprId>,
    /// SetCoolTime(ai, goal, anim, seconds, weight, k) calls on this act's weight
    pub cooldowns: Vec<LuaCooldown>,
    /// Shared by the acts that share a function
    pub sub_goals: Arc<Vec<LuaSubGoal>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LuaCooldown {
    pub animation: Option<LuaLiteral>,
    pub seconds: Option<LuaLiteral>,
    pub line: usize,
}

/// goal:AddSubGoal(GOAL_..., life, args...) in an act function
#[derive(Debug, Clone, PartialEq)]
pub struct LuaSubGoal {
    /// The goal as the script writes it, mostly the name of a constant; for an operation of AC6 the name of its function.
    /// `LuaBattleGoal::text` gives the text.
    pub goal: LuaSpan,
    pub line: usize,
    /// The arguments after the goal ID
    pub arguments: Vec<LuaSubGoalArgument>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LuaSubGoalArgument {
    pub source: LuaSpan,
    /// The literal behind it (directly, or through a local set once to a number)
    pub literal: Option<LuaLiteral>,
}

impl LuaAct {
    /// The animations the act plays, in order: each sub-goal's animation argument (AddSubGoal(GOAL_…, life, anim, …):
    /// the literal after life, followed through a local), then the cooldown animations if no sub-goal gave one.
    /// Candidates only: the viewer keeps the ones the character's TAE has, as some sub-goals take other numbers there.
    /// Each comes with the goal it is from, or nothing for a cooldown.
    pub fn animation_candidates(&self) -> Vec<(i64, Option<LuaSpan>)> {
        let mut list: Vec<(i64, Option<LuaSpan>)> = Vec::new();
        for sub in self.sub_goals.iter() {
            if let Some(literal) = sub.arguments.get(1).and_then(|argument| argument.literal) {
                if is_animation_id(literal.value) {
                    list.push((literal.value as i64, Some(sub.goal)));
                }
            }
        }
        if list.is_empty() {
            let mut seen = HashSet::new();
            for animation in self.cooldowns.iter().filter_map(|cooldown| cooldown.animation) {
                if is_animation_id(animation.value) && seen.insert(animation.value as i64) {
                    list.push((animation.value as i64, None));
                }
            }
        }
        list
    }
}

/// Whether a number can be an animation: whole, and neither a flag or count nor too large
pub(super) fn is_animation_id(value: f64) -> bool {
    value == value.floor() && value >= MIN_ANIMATION_ID as f64 && value < 1_000_000.0
}

/// A run of weight assignments in one branch of Activate's conditions
#[derive(Debug, Clone)]
pub struct LuaWeightRow {
    pub line: usize,
    pub weights: BTreeMap<i32, LuaLiteral>,
    /// In `LuaBattleGoal::branches`
    branch: Option<usize>,
}

/// One branch of a condition, or a loop, inside another or not
#[derive(Debug, Clone, Copy)]
struct Branch {
    parent: Option<usize>,
    word: &'static str,
    condition: Option<LuaSpan>,
}

/// How a battle goal picks an act
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LuaGoalKind {
    /// A weight table and Common_Battle_Activate (ER, SDT, most of DS3 and BB)
    #[default]
    Table,
    /// Activate's own odds chain: weights in locals, then if roll <= w1 … elseif roll <= w1 + w2 … (DS3)
    Odds,
    /// Activate adds its sub-goals itself, by its conditions: one act, Activate
    Direct,
}

/// A special effect ID the script checks or observes (ai:HasSpecialEffectId(target, id), …)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaSpEffectUse {
    pub id: i32,
    pub method: &'static str,
    pub line: usize,
}

/// A special effect the script observes: on whom, which, where
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaObservedSpEffect {
    pub target: String,
    pub id: i32,
    pub line: usize,
}

/// Why a script has no battle goal. `Display` is the English text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LuaNoBattleGoal {
    #[error("The script has a syntax error. Fix it to see its battle goal.")]
    Invalid,
    #[error("Not a battle goal: the script has no Goal.Activate.")]
    NoActivate,
    #[error("Not a battle goal: no Goal.Activate in the script calls Common_Battle_Activate(ai, goal, weights, funcs, after[, params]).")]
    NoBattleActivate,
    #[error("Not a battle goal: no act is registered with REGIST_FUNC.")]
    NoActs,
    #[error("This battle goal has no such act table.")]
    NoTable,
    #[error("Not a battle goal: the tactics function (TacCtrlFuncArr) doesn't return EZOP_MakeActLotTable(...) of a weight table.")]
    NoEzopTable,
}

impl LuaNoBattleGoal {
    /// The key of the text in the localization files
    pub fn key(self) -> &'static str {
        match self {
            Self::Invalid => "LUA_Battle_Why_Invalid",
            Self::NoActivate => "LUA_Battle_Why_No_Activate",
            Self::NoBattleActivate => "LUA_Battle_Why_No_Battle_Activate",
            Self::NoActs => "LUA_Battle_Why_No_Acts",
            Self::NoTable => "LUA_Battle_Why_No_Table",
            Self::NoEzopTable => "LUA_Battle_Why_No_Ezop_Table",
        }
    }
}

/// The battle-goal template (395 of ER's 396 battle scripts): Goal.Activate fills a weight table and a function table
/// per act, then calls Common_Battle_Activate(ai, goal, weights, funcs, after, params), which picks an act by weight.
/// This reads the template from the syntax tree: the acts (REGIST_FUNC), the weights by condition branch, the
/// cooldowns (SetCoolTime), each act function's sub-goals, and the special effects used. Values are literals with
/// their token ranges, so the inspector can edit them in the text.
///
/// The ids of nodes are good for the tree of `script`.
#[derive(Debug, Clone)]
pub struct LuaBattleGoal {
    pub script: Arc<LuaParseResult>,

    pub goal_name: Option<String>,

    /// The battle goal's Goal.Activate, and the names of its weight and function tables
    pub activate: ExprId,
    pub weight_table: Option<String>,
    pub function_table: Option<String>,

    pub activate_line: usize,
    /// 0 without one
    pub interrupt_line: usize,
    pub after_function: Option<String>,
    pub after_function_line: usize,

    /// The function Common_Battle_Activate runs after each act (…ActAfter_AdjustSpace), if it is in this script
    pub after_function_node: Option<ExprId>,

    /// The battle section's Goal.Interrupt (or Goal.Interupt), if it has one
    pub interrupt: Option<ExprId>,

    /// The script's global functions by name, for calls the Interrupt makes (an act function, a helper), and the goal's
    /// methods as `Goal.X`
    pub functions: HashMap<String, ExprId>,

    /// The SpEffects the script observes (AddObserveSpecialEffectAttribute)
    pub observed_sp_effects: Vec<LuaObservedSpEffect>,

    /// The interrupt types the Interrupt tests (IsInterupt(INTERUPT_x)) with the line, x without the prefix, first use first
    pub interrupt_types: Vec<(String, usize)>,

    /// The SpEffect IDs the Interrupt tests (GetSpecialEffectActivateInterruptId(id)), with the line
    pub interrupt_sp_effects: Vec<(i32, usize)>,

    pub acts: BTreeMap<i32, LuaAct>,
    pub rows: Vec<LuaWeightRow>,
    pub sp_effects: Vec<LuaSpEffectUse>,

    /// The act table this was read from: the function that picks its acts (see `tables`)
    pub table: String,

    /// The battle goal's act tables, by the function that picks each one's acts: `MAIN_TABLE` when Activate does; SDT's
    /// deflect-exchange table (`KENGEKI_ENTRY`); and any function of the script Activate calls that picks acts itself
    /// (BB: Avater_B_BoarKing701000Battle, called from some of Activate's branches)
    pub tables: Vec<String>,

    /// How the goal picks its acts
    pub kind: LuaGoalKind,

    /// An odds goal's chain: if roll <= w1 then … elseif roll <= w1 + w2 then …; each clause is an act, the term it adds
    /// (w2) its weight
    pub odds_chain: Option<StatId>,

    /// The locals an odds goal's weights are (w1, w2, … when they are names), each with its act
    pub odds_terms: HashMap<String, i32>,

    branches: Vec<Branch>,
}

/// A function, with the line of the statement that defines it.
#[derive(Clone, Copy)]
struct Defined {
    line: usize,
    function: ExprId,
}

type Functions = IndexMap<String, Defined>;

/// One RegisterTableGoal section: its goal, Activate, Interrupt, and other Goal.X functions
#[derive(Default)]
struct Section {
    goal: Option<String>,
    activate: Option<ExprId>,
    interrupt: Option<ExprId>,
    methods: Functions,
}

/// An act table's function, and the call in it that picks an act.
struct ActTable {
    name: String,
    function: ExprId,
    picker: ExprId,
}

/// Where a goal's weights are set.
enum WeightKeys<'a> {
    /// weights[act] = n
    Table(&'a str),
    /// w = n and local w = n, for the locals of an odds chain
    Odds(HashMap<String, i32>),
    /// tbl[act] = n, and calls handed the table with a literal act and weight (EZOP_CActLot)
    Ezop(&'a str),
}

/// The functions that pick an act from a weight table: aicommon's Common_Battle_Activate, SDT's Common_Kengeki_Activate,
/// DB_NT's Common_Battle_Activate_PCbot (player-companion NPCs) — the same (ai, goal, weights, funcs, after[, params])
const PICKERS: [&str; 2] = ["Common_Battle_Activate", "Common_Kengeki_Activate"];

/// The older global form's Activate: Shousitai_Fist104000Battle_Activate(ai, goal)
const GLOBAL_ACTIVATE_SUFFIX: &str = "_Activate";

const SP_EFFECT_METHODS: [&str; 3] =
    ["HasSpecialEffectId", "AddObserveSpecialEffectAttribute", "DeleteObserveSpecialEffectAttribute"];

impl LuaBattleGoal {
    /// The table Activate picks itself
    pub const MAIN_TABLE: &'static str = "Activate";

    /// The goal method of SDT's deflect-exchange act table
    pub const KENGEKI_ENTRY: &'static str = "Goal.Kengeki_Activate";

    /// How a goal's method is named among `functions` and act functions (Goal.Act01)
    pub const METHOD_PREFIX: &'static str = "Goal.";

    pub const INTERRUPT_PREFIX: &'static str = "INTERUPT_";

    /// The single act of a direct goal: Activate itself
    pub const DIRECT_ACT: i32 = 1;

    /// Reads the template, or says why the script doesn't follow it. Another act table (one of `tables`; `None` for the
    /// first) is read as the battle table is, from its function in place of Activate (the script's functions, Interrupt
    /// and observed SpEffects are the same).
    pub fn read(script: &Arc<LuaParseResult>, table: Option<&str>) -> Result<Self, LuaNoBattleGoal> {
        let code = Code::of(script).ok_or(LuaNoBattleGoal::Invalid)?;
        let (mut sections, mut functions) = read_sections(code);

        // The older form (BB): a goal's functions are globals named after it, X_Activate(ai, goal) with X_Interupt
        // (X_Update, X_Terminate) beside it, and no goal table. Each X_Activate is a section, after the table ones.
        for (name, defined) in &functions {
            let Some(goal) = name.strip_suffix(GLOBAL_ACTIVATE_SUFFIX).filter(|goal| !goal.is_empty()) else {
                continue;
            };
            let interrupt =
                functions.get(&format!("{goal}_Interupt")).or_else(|| functions.get(&format!("{goal}_Interrupt")));
            sections.push(Section {
                goal: Some(goal.into()),
                activate: Some(defined.function),
                interrupt: interrupt.map(|defined| defined.function),
                methods: Functions::new(),
            });
        }

        // AC6: the logic script is the battle goal, in aicommon's EZOP framework (TacCtrlFuncArr, OpSetArr)
        if let Some(ezop) = Self::read_ezop(script, code, &functions)? {
            return Ok(ezop);
        }
        if sections.iter().all(|section| section.activate.is_none()) {
            return Err(LuaNoBattleGoal::NoActivate);
        }

        // The first section that has act tables is the battle goal
        let mut pickers = HashMap::new();
        for section in &sections {
            let Some(activate) = section.activate else { continue };
            let mut found = act_tables(code, section, activate, &functions, &mut pickers);
            if found.is_empty() {
                continue;
            }
            // The battle section's methods, beside the globals (a global of the same name is kept)
            for (name, method) in &section.methods {
                functions.entry(name.clone()).or_insert(*method);
            }
            let tables = found.iter().map(|found| found.name.clone()).collect();
            let picked = table.map_or(Some(0), |table| found.iter().position(|found| found.name == table));
            let picked = found.swap_remove(picked.ok_or(LuaNoBattleGoal::NoTable)?);
            return Self::read_table(script, code, section, &functions, picked, tables);
        }

        // No act table: Activate picks what to do itself (DS3's older goals): its odds chain, or Activate as one act
        Self::read_without_table(script, code, &sections, functions)
    }

    fn new(script: &Arc<LuaParseResult>, activate: ExprId, table: &str) -> Self {
        Self {
            script: script.clone(),
            goal_name: None,
            activate,
            weight_table: None,
            function_table: None,
            activate_line: 0,
            interrupt_line: 0,
            after_function: None,
            after_function_line: 0,
            after_function_node: None,
            interrupt: None,
            functions: HashMap::new(),
            observed_sp_effects: Vec::new(),
            interrupt_types: Vec::new(),
            interrupt_sp_effects: Vec::new(),
            acts: BTreeMap::new(),
            rows: Vec::new(),
            sp_effects: Vec::new(),
            table: table.into(),
            tables: Vec::new(),
            kind: LuaGoalKind::Table,
            odds_chain: None,
            odds_terms: HashMap::new(),
            branches: Vec::new(),
        }
    }

    fn read_table(
        script: &Arc<LuaParseResult>,
        code: Code,
        section: &Section,
        functions: &Functions,
        table: ActTable,
        tables: Vec<String>,
    ) -> Result<Self, LuaNoBattleGoal> {
        let activate = table.function;
        let (Some(battle), Some(body)) = (code.call(table.picker), code.body(activate)) else {
            return Err(LuaNoBattleGoal::NoBattleActivate);
        };
        let argument = |index: usize| battle.arguments.get(index).and_then(|&argument| code.name(argument));
        let (Some(weights), Some(funcs)) = (argument(2), argument(3)) else {
            return Err(LuaNoBattleGoal::NoBattleActivate);
        };

        let mut result = Self::new(script, activate, &table.name);
        result.goal_name = section.goal.clone();
        result.weight_table = Some(weights.into());
        result.function_table = Some(funcs.into());
        result.activate_line = code.line(activate);
        result.tables = tables;
        let after_name = argument(4);

        // REGIST_FUNC's function: a global (ER: Name_Act01), or the goal's method (SDT: self.Act01, Goal.Act01)
        let self_name = code.self_name(activate);
        let registered = |value: ExprId| {
            let call = code.call(value).filter(|call| code.callee(call) == Some("REGIST_FUNC"))?;
            function_name(code, *call.arguments.get(2)?, self_name)
        };

        // Acts, cooldowns and the after function
        for stat in code.tree.all_statements(body) {
            match &code.tree[stat].kind {
                LuaStatKind::Assign { targets, values } => {
                    let (&[target], &[value]) = (targets.as_slice(), values.as_slice()) else { continue };
                    let line = code.parse.line_of(&code.tree[stat]);
                    let act = code.numbered_field(target, funcs).zip(registered(value));
                    if let Some((act, function)) = act {
                        let act = result.act(act);
                        act.function = Some(function);
                        act.register_line = line;
                    } else if let Some(act) = code.numbered_field(target, weights) {
                        let Some(call) = code.call(value) else { continue };
                        if code.callee(call) == Some("SetCoolTime") && call.arguments.len() >= 4 {
                            let (animation, seconds) =
                                (literal(code, call.arguments[2]), literal(code, call.arguments[3]));
                            result.act(act).cooldowns.push(LuaCooldown { animation, seconds, line });
                        }
                    }
                }
                LuaStatKind::Local { names, values } => {
                    let ([name], &[value]) = (names.as_slice(), values.as_slice()) else { continue };
                    if Some(name.as_str()) == after_name {
                        if let Some(function) = registered(value) {
                            result.after_function = Some(function);
                        }
                    }
                    // The function table built in one go: local funcs = {[1] = REGIST_FUNC(ai, goal, GeneralNPC_Act01), …}
                    // (ER / NR's common NPC goal, 029999_battle)
                    let LuaExprKind::Table(fields) = code.kind(value) else { continue };
                    if name != funcs {
                        continue;
                    }
                    for field in fields {
                        let Some(key) = field.key else { continue };
                        if let Some((act, function)) = code.number(key).zip(registered(field.value)) {
                            let act = result.act(act as i32);
                            act.function = Some(function);
                            act.register_line = code.line(key);
                        }
                    }
                }
                _ => {}
            }
        }

        if result.acts.is_empty() {
            return Err(LuaNoBattleGoal::NoActs);
        }

        // Weights, by the branch that sets them
        result.read_rows(code, body, &WeightKeys::Table(weights));

        // Act functions: sub-goals
        let mut read = HashMap::new();
        for act in result.acts.values_mut() {
            let Some(defined) = act.function.as_ref().and_then(|name| functions.get(name)) else { continue };
            act.function_line = defined.line;
            act.function_node = Some(defined.function);
            let Some(body) = code.body(defined.function) else { continue };
            act.sub_goals = read.entry(body).or_insert_with(|| Arc::new(read_sub_goals(code, body))).clone();
        }
        if let Some(after) = result.after_function.as_ref().and_then(|name| functions.get(name)) {
            result.after_function_line = after.line;
            result.after_function_node = Some(after.function);
        }

        result.finish(code, section.interrupt, functions, body);
        Ok(result)
    }

    /// What every kind of goal reads besides its acts: the Interrupt, the script's functions it can call and what it
    /// reacts to, the SpEffects observed, and those Activate, the Interrupt and the act functions use
    fn finish(&mut self, code: Code, interrupt: Option<ExprId>, functions: &Functions, body: BlockId) {
        // The Interrupt, the functions it can call, and what it reacts to
        self.interrupt = interrupt;
        self.interrupt_line = interrupt.map_or(0, |interrupt| code.line(interrupt));
        self.functions = functions.iter().map(|(name, defined)| (name.clone(), defined.function)).collect();

        // Observed SpEffects, in every function of the script (Goal.X = function … included)
        let assigned = code.tree.top_level().filter_map(|stat| match &stat.kind {
            LuaStatKind::Assign { values, .. } => Some(values),
            _ => None,
        });
        let bodies = assigned.flatten().filter_map(|&value| code.body(value));
        let mut seen = HashSet::new();
        for (expr, call) in std::iter::once(code.tree.main()).chain(bodies).flat_map(|block| code.calls(block)) {
            let &[target, id] = call.arguments.as_slice() else { continue };
            if call.method.as_deref() != Some("AddObserveSpecialEffectAttribute") {
                continue;
            }
            if let Some((target, id)) = code.name(target).zip(code.number(id)) {
                let id = id as i32;
                if seen.insert((target, id)) {
                    let line = code.line(expr);
                    self.observed_sp_effects.push(LuaObservedSpEffect { target: target.into(), id, line });
                }
            }
        }

        let interrupt_body = interrupt.and_then(|interrupt| code.body(interrupt));
        if let Some(body) = interrupt_body {
            let (mut types, mut sp_effects) = (HashSet::new(), HashSet::new());
            for (expr, call) in code.calls(body) {
                let &[argument] = call.arguments.as_slice() else { continue };
                match call.method.as_deref() {
                    Some("IsInterupt") => {
                        let name = code.name(argument).and_then(|name| name.strip_prefix(Self::INTERRUPT_PREFIX));
                        if let Some(name) = name.filter(|&name| types.insert(name)) {
                            self.interrupt_types.push((name.into(), code.line(expr)));
                        }
                    }
                    Some("GetSpecialEffectActivateInterruptId") => {
                        let id = code.number(argument).map(|id| id as i32);
                        if let Some(id) = id.filter(|&id| sp_effects.insert(id)) {
                            self.interrupt_sp_effects.push((id, code.line(expr)));
                        }
                    }
                    _ => {}
                }
            }
        }

        // Special effects, in Activate, Interrupt and the act functions
        let acts = self.acts.values().filter_map(|act| functions.get(act.function.as_ref()?));
        let acts = acts.filter_map(|defined| code.body(defined.function));
        let mut read = HashMap::new();
        for block in std::iter::once(body).chain(interrupt_body).chain(acts) {
            let uses = read.entry(block).or_insert_with(|| read_sp_effects(code, block));
            let left = MAX_SP_EFFECTS.saturating_sub(self.sp_effects.len());
            self.sp_effects.extend(uses.iter().take(left).cloned());
        }
    }

    // --- goals without an act table ---

    /// A battle goal whose Activate picks what to do itself (no Common_Battle_Activate): its odds chain as acts, else
    /// Activate as its one act. Only a battle section (its goal named …Battle…) is read so, not aicommon's goals.
    fn read_without_table(
        script: &Arc<LuaParseResult>,
        code: Code,
        sections: &[Section],
        mut functions: Functions,
    ) -> Result<Self, LuaNoBattleGoal> {
        let is_battle = |section: &Section, body: BlockId| {
            let is_named_so = section
                .goal
                .as_ref()
                .is_some_and(|goal| goal.as_bytes().windows(6).any(|part| part.eq_ignore_ascii_case(b"Battle")));
            is_named_so
                && code.calls(body).any(|(_, call)| match &call.method {
                    Some(method) => method == "AddSubGoal",
                    None => code.callee(call).is_some_and(|name| functions.contains_key(name)),
                })
        };
        let found = sections.iter().find_map(|section| {
            let activate = section.activate?;
            let body = code.body(activate)?;
            is_battle(section, body).then_some((section, activate, body))
        });
        let (section, activate, body) = found.ok_or(LuaNoBattleGoal::NoBattleActivate)?;
        for (name, method) in &section.methods {
            functions.entry(name.clone()).or_insert(*method);
        }

        let mut result = Self::new(script, activate, Self::MAIN_TABLE);
        result.goal_name = section.goal.clone();
        result.activate_line = code.line(activate);
        result.tables.push(Self::MAIN_TABLE.into());

        if let Some((chain, clauses)) = find_odds_chain(code, body) {
            // Each clause an act (Branch01, …), its weight the term it adds; the else (if any) is the rest of the roll
            result.kind = LuaGoalKind::Odds;
            result.odds_chain = Some(chain);
            for (index, clause) in clauses.iter().enumerate() {
                let id = index as i32 + 1;
                let act = result.act(id);
                act.function = Some(format!("Branch{id:02}"));
                act.register_line = code.line(clause.condition);
                act.function_line = act.register_line;
                act.function_node = Some(activate);
                act.odds_clause = Some(index);
                act.odds_term = Some(clause.term);
                act.sub_goals = Arc::new(read_sub_goals(code, clause.body));
                if let Some(term) = code.name(clause.term) {
                    result.odds_terms.entry(term.into()).or_insert(id);
                }
            }

            // Weights: the literals the terms are set to, by the branch that sets them; a literal term is its own row
            let keys = WeightKeys::Odds(std::mem::take(&mut result.odds_terms));
            result.read_rows(code, body, &keys);
            if let WeightKeys::Odds(terms) = keys {
                result.odds_terms = terms;
            }
            let literals = clauses.iter().zip(1..).filter_map(|(clause, act)| Some((act, literal(code, clause.term)?)));
            let weights: BTreeMap<_, _> = literals.collect();
            if !weights.is_empty() {
                let line = code.parse.line_of(&code.tree[chain]);
                result.rows.push(LuaWeightRow { line, weights, branch: None });
            }
        } else {
            // Activate is the act: what it does in the situation is its plan
            result.kind = LuaGoalKind::Direct;
            let act = result.act(Self::DIRECT_ACT);
            act.function = Some("Activate".into());
            act.register_line = code.line(activate);
            act.function_line = act.register_line;
            act.function_node = Some(activate);
            act.sub_goals = Arc::new(read_sub_goals(code, body));
        }

        result.finish(code, section.interrupt, &functions, body);
        Ok(result)
    }

    // --- AC6: aicommon's EZOP framework ---

    /// An AC6 logic script as a battle goal (aicommon's EZOP framework): TacCtrlFuncArr[logicId] = function (ai, goal)
    /// is the act table — weights by branch (tbl[act] = n, or EZOP_CActLot(tbl, act, weight, otherwise, conditions…)),
    /// cooldowns (EZOP_SetCoolTime(ai, tbl, act, seconds, weight)), return EZOP_MakeActLotTable(tbl); OpSetArr[logicId]
    /// = { [act] = function (ai, goal) … arr:Add(EZOP_SetAct_X(ai, …)) … end } are the acts; the interrupt is the
    /// function EZOP_SetUpInterruptFunc registers. Each is found inline or through a main-chunk local. `None` when the
    /// script isn't one, an error when it is but has no act table.
    fn read_ezop(
        script: &Arc<LuaParseResult>,
        code: Code,
        functions: &Functions,
    ) -> Result<Option<Self>, LuaNoBattleGoal> {
        // Main-chunk locals by name (local f0_local10 = function …, local f0_local8 = { … })
        let mut chunk_locals = HashMap::new();
        for stat in code.tree.top_level() {
            if let LuaStatKind::Local { names, values } = &stat.kind {
                chunk_locals.extend(names.iter().map(String::as_str).zip(values.iter().copied()));
            }
        }
        let resolve = |expr: ExprId| match code.name(expr) {
            Some(name) => match chunk_locals.get(name) {
                Some(&value) => value,
                None => functions.get(name).map_or(expr, |defined| defined.function),
            },
            None => expr,
        };
        let registered = |array: &str| {
            code.tree.top_level().find_map(|stat| match &stat.kind {
                LuaStatKind::Assign { targets, values } => match (targets.as_slice(), values.as_slice()) {
                    (&[target], &[value]) => match code.kind(target) {
                        LuaExprKind::Index { object, .. } if code.is_name(*object, array) => Some(resolve(value)),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            })
        };

        let Some(tactics) = registered("TacCtrlFuncArr") else { return Ok(None) };
        let Some(body) = code.body(tactics) else { return Ok(None) };
        let weights = code.tree.all_statements(body).find_map(|stat| {
            let LuaStatKind::Return { values } = &code.tree[stat].kind else { return None };
            let &[value] = values.as_slice() else { return None };
            let made = code.call(value).filter(|call| code.callee(call) == Some("EZOP_MakeActLotTable"))?;
            let &[table] = made.arguments.as_slice() else { return None };
            code.name(table)
        });
        let weights = weights.ok_or(LuaNoBattleGoal::NoEzopTable)?;

        let mut result = Self::new(script, tactics, Self::MAIN_TABLE);
        result.goal_name = Some("TacCtrlFuncArr".into());
        result.weight_table = Some(weights.into());
        result.activate_line = code.line(tactics);
        result.tables.push(Self::MAIN_TABLE.into());

        // Acts: the OpSetArr table's [act] = function entries, and their operations (arr:Add(EZOP_SetAct_X(ai, …)))
        if let Some(LuaExprKind::Table(fields)) = registered("OpSetArr").map(|acts| code.kind(acts)) {
            for field in fields {
                let Some(key) = field.key else { continue };
                let (Some(id), Some(function)) = (code.number(key), code.function(field.value)) else { continue };
                let act = result.act(id as i32);
                act.function = Some(format!("Act{}", format_number(id)));
                act.register_line = code.line(key);
                act.function_line = act.register_line;
                act.function_node = Some(field.value);
                let sub_goals = Arc::make_mut(&mut act.sub_goals);
                for (_, call) in code.calls(function.body) {
                    let &[operation] = call.arguments.as_slice() else { continue };
                    let Some(operated) = code.call(operation).filter(|_| call.method.as_deref() == Some("Add")) else {
                        continue;
                    };
                    if code.plain_callee(operated).is_none() {
                        continue;
                    }
                    let arguments = operated.arguments.iter().skip(1);
                    sub_goals.push(LuaSubGoal {
                        goal: code.span(operated.callee),
                        line: code.line(operation),
                        arguments: arguments
                            .map(|&arg| LuaSubGoalArgument { source: code.span(arg), literal: literal(code, arg) })
                            .collect(),
                    });
                }
            }
        }

        // Cooldowns
        for stat in code.tree.all_statements(body) {
            let LuaStatKind::Call { call } = code.tree[stat].kind else { continue };
            let Some(call) = code.call(call).filter(|call| code.plain_callee(call) == Some("EZOP_SetCoolTime")) else {
                continue;
            };
            if call.arguments.len() >= 5 && code.is_name(call.arguments[1], weights) {
                if let Some(act) = code.number(call.arguments[2]) {
                    let seconds = literal(code, call.arguments[3]);
                    let line = code.parse.line_of(&code.tree[stat]);
                    result.act(act as i32).cooldowns.push(LuaCooldown { animation: None, seconds, line });
                }
            }
        }

        // Weights by branch
        result.read_rows(code, body, &WeightKeys::Ezop(weights));
        let weighted: Vec<_> = result.rows.iter().flat_map(|row| row.weights.keys().copied()).collect();
        for id in weighted {
            result.act(id);
        }

        if result.acts.is_empty() {
            return Err(LuaNoBattleGoal::NoActs);
        }

        // The interrupt: EZOP_SetUpInterruptFunc(ai, InterrunptCallBack_…) in the setup
        let interrupt = code.calls(code.tree.main()).find_map(|(_, call)| {
            if code.plain_callee(call) != Some("EZOP_SetUpInterruptFunc") {
                return None;
            }
            let function = resolve(*call.arguments.get(1)?);
            code.function(function).map(|_| function)
        });

        result.finish(code, interrupt, functions, body);
        Ok(Some(result))
    }

    fn act(&mut self, id: i32) -> &mut LuaAct {
        self.acts.entry(id).or_insert_with(|| LuaAct { id, ..LuaAct::default() })
    }

    fn read_rows(&mut self, code: Code, block: BlockId, keys: &WeightKeys) {
        /// A block that is being read: its branch, and the row that the next assignment belongs to
        struct Reading<'a> {
            left: std::slice::Iter<'a, StatId>,
            branch: Option<usize>,
            run: Option<usize>,
        }

        let mut pending = vec![Reading { left: code.tree[block].stats.iter(), branch: None, run: None }];
        while let Some(reading) = pending.last_mut() {
            let Some(&stat) = reading.left.next() else {
                pending.pop();
                continue;
            };
            let parent = reading.branch;
            let stat = &code.tree[stat];

            if let Some((act, value)) = weight_set(code, &stat.kind, keys) {
                let row = *reading.run.get_or_insert_with(|| {
                    let line = code.parse.line_of(stat);
                    self.rows.push(LuaWeightRow { line, weights: BTreeMap::new(), branch: parent });
                    self.rows.len() - 1
                });
                self.rows[row].weights.insert(act, value);
                continue;
            }

            // Other statements (a SetCoolTime, a call) end the run, so rows keep their source order
            reading.run = None;
            let mut inside = Vec::new();
            let mut enter = |word, condition: Option<ExprId>, body: BlockId| {
                self.branches.push(Branch { parent, word, condition: condition.map(|expr| code.span(expr)) });
                let branch = Some(self.branches.len() - 1);
                inside.push(Reading { left: code.tree[body].stats.iter(), branch, run: None });
            };
            match &stat.kind {
                LuaStatKind::If { clauses, else_body } => {
                    for (index, clause) in clauses.iter().enumerate() {
                        enter(if index == 0 { "if" } else { "elseif" }, Some(clause.condition), clause.body);
                    }
                    if let Some(body) = else_body {
                        enter("else", None, *body);
                    }
                }
                LuaStatKind::Loop { keyword, body } => enter(keyword, None, *body),
                _ => {}
            }
            pending.extend(inside.into_iter().rev());
        }
    }

    /// The branch conditions leading to a row, outermost first ("if …", "elseif …", "else")
    pub fn path(&self, row: &LuaWeightRow) -> Vec<String> {
        let mut path = Vec::new();
        let mut next = row.branch;
        while let Some(branch) = next.and_then(|branch| self.branches.get(branch)) {
            path.push(match &branch.condition {
                Some(condition) => format!("{} {}", branch.word, self.script.source_of(condition)),
                None if branch.word == "else" => branch.word.into(),
                None => format!("{} …", branch.word),
            });
            next = branch.parent;
        }
        path.reverse();
        path
    }

    /// The source text of a part of the script
    pub fn text(&self, span: LuaSpan) -> &str {
        self.script.source_of(&span)
    }

    /// The source with one literal replaced by a new value
    pub fn replace_literal(&self, literal: &LuaLiteral, value: f64) -> String {
        let source = &self.script.source;
        let (Some(first), Some(last)) = (self.script.tokens.get(literal.first), self.script.tokens.get(literal.last))
        else {
            return source.as_str().into();
        };
        let end = last.end();
        let rest = source.slice(end, source.len().saturating_sub(end));
        [source.slice(0, first.start), &format_number(value), rest].concat()
    }
}

/// A script can register several goals: each RegisterTableGoal(GOAL_…, "…") starts a section with its own Goal
/// table (Goal.Activate = function (self, ai, goal) … end). The battle goal is the section whose Activate
/// calls Common_Battle_Activate; the others are helpers (e.g. an AfterAttackAct goal).
/// Each section's other Goal.X = function … are its methods (SDT's acts: Goal.Act01, registered as self.Act01),
/// named "Goal.X" beside the script's global functions.
fn read_sections(code: Code) -> (Vec<Section>, Functions) {
    let mut sections = Vec::new();
    let mut functions = Functions::new();
    let mut current = Section::default();
    let mut add = |section: Section| {
        if section.activate.is_some() || section.goal.is_some() {
            sections.push(section);
        }
    };

    for stat in code.tree.top_level() {
        let line = code.parse.line_of(stat);
        match &stat.kind {
            LuaStatKind::Call { call } => {
                let Some(call) = code.call(*call).filter(|call| code.callee(call) == Some("RegisterTableGoal")) else {
                    continue;
                };
                if let Some(&goal) = call.arguments.first() {
                    let next = Section { goal: code.name(goal).map(String::from), ..Section::default() };
                    add(std::mem::replace(&mut current, next));
                }
            }
            LuaStatKind::Assign { targets, values } => {
                let (&[target], &[function]) = (targets.as_slice(), values.as_slice()) else { continue };
                let LuaExprKind::Field { object, name } = code.kind(target) else { continue };
                if !code.is_name(*object, "Goal") || code.function(function).is_none() {
                    continue;
                }
                match name.as_str() {
                    "Activate" => current.activate = Some(function),
                    "Interrupt" | "Interupt" => current.interrupt = Some(function),
                    _ => {
                        let name = format!("{}{name}", LuaBattleGoal::METHOD_PREFIX);
                        current.methods.entry(name).or_insert(Defined { line, function });
                    }
                }
            }
            LuaStatKind::Function { name, is_local: false, function } => {
                functions.entry(name.clone()).or_insert(Defined { line, function: *function });
            }
            _ => {}
        }
    }
    add(current);
    (sections, functions)
}

/// The call in an act table's function that picks an act (Common_Battle_Activate(ai, goal, weights, funcs, after[, params]))
fn picker_call(code: Code, function: ExprId) -> Option<ExprId> {
    let is_picker = |name: &str| PICKERS.iter().any(|picker| name.starts_with(picker));
    code.calls(code.body(function)?)
        .find(|(_, call)| code.callee(call).is_some_and(is_picker) && matches!(call.arguments.len(), 5 | 6))
        .map(|(expr, _)| expr)
}

/// A section's act tables, in order: Activate itself, the Kengeki method, then the functions Activate calls that
/// pick acts (a global, or the goal's method self.X / Goal.X), each once. `pickers` keeps what was found in a function.
fn act_tables(
    code: Code,
    section: &Section,
    activate: ExprId,
    functions: &Functions,
    pickers: &mut HashMap<ExprId, Option<ExprId>>,
) -> Vec<ActTable> {
    let mut list = Vec::new();
    let mut names = HashSet::new();
    let mut add = |name: &str, function: ExprId| {
        let picker = *pickers.entry(function).or_insert_with(|| picker_call(code, function));
        if let Some(picker) = picker {
            if names.insert(name.to_owned()) {
                list.push(ActTable { name: name.into(), function, picker });
            }
        }
    };
    add(LuaBattleGoal::MAIN_TABLE, activate);
    if let Some(kengeki) = section.methods.get(LuaBattleGoal::KENGEKI_ENTRY) {
        add(LuaBattleGoal::KENGEKI_ENTRY, kengeki.function);
    }

    let self_name = code.self_name(activate);
    let Some(body) = code.body(activate) else { return list };
    for (_, call) in code.calls(body) {
        if call.method.is_some() {
            continue;
        }
        let Some(name) = function_name(code, call.callee, self_name) else { continue };
        let defined = functions.get(&name).or_else(|| section.methods.get(&name));
        if let Some(defined) = defined.filter(|defined| defined.function != activate) {
            add(&name, defined.function);
        }
    }
    list
}

/// How a function is named that a goal's method names: a global, or the goal's method (self.X, Goal.X)
pub(super) fn function_name(code: Code, expr: ExprId, self_name: Option<&str>) -> Option<String> {
    match code.kind(expr) {
        LuaExprKind::Name(name) => Some(name.clone()),
        LuaExprKind::Field { object, name } => {
            let object = code.name(*object)?;
            (Some(object) == self_name || object == "Goal").then(|| format!("{}{name}", LuaBattleGoal::METHOD_PREFIX))
        }
        _ => None,
    }
}

fn literal(code: Code, expr: ExprId) -> Option<LuaLiteral> {
    let span = code.span(expr);
    code.number(expr).map(|value| LuaLiteral { first: span.first, last: span.last, value, line: code.line(expr) })
}

/// The act and the number, for a statement that sets a weight to a literal.
fn weight_set(code: Code, stat: &LuaStatKind, keys: &WeightKeys) -> Option<(i32, LuaLiteral)> {
    let (act, value) = match (stat, keys) {
        (LuaStatKind::Assign { targets, values }, _) => {
            let (&[target], &[value]) = (targets.as_slice(), values.as_slice()) else { return None };
            let act = match keys {
                WeightKeys::Table(table) | WeightKeys::Ezop(table) => code.numbered_field(target, table)?,
                WeightKeys::Odds(terms) => *terms.get(code.name(target)?)?,
            };
            (act, value)
        }
        (LuaStatKind::Local { names, values }, WeightKeys::Odds(terms)) => {
            let ([name], &[value]) = (names.as_slice(), values.as_slice()) else { return None };
            (*terms.get(name)?, value)
        }
        (LuaStatKind::Call { call }, WeightKeys::Ezop(table)) => {
            let &[given, act, weight, ..] = code.call(*call)?.arguments.as_slice() else { return None };
            if !code.is_name(given, table) {
                return None;
            }
            (code.number(act)? as i32, weight)
        }
        _ => return None,
    };
    Some((act, literal(code, value)?))
}

fn read_sub_goals(code: Code, body: BlockId) -> Vec<LuaSubGoal> {
    // Locals set once to a number (local anim = 3000 … AddSubGoal(…, anim, …)): their literal is the value to edit
    let mut assigned = HashSet::new();
    for stat in code.tree.all_statements(body) {
        if let LuaStatKind::Assign { targets, .. } = &code.tree[stat].kind {
            assigned.extend(targets.iter().filter_map(|&target| code.name(target)));
        }
    }
    let mut constants: HashMap<&str, Option<LuaLiteral>> = HashMap::new();
    for stat in code.tree.all_statements(body) {
        if let LuaStatKind::Local { names, values } = &code.tree[stat].kind {
            let ([name], &[value]) = (names.as_slice(), values.as_slice()) else { continue };
            let Some(value) = literal(code, value).filter(|_| !assigned.contains(name.as_str())) else { continue };
            // Declared twice: not one value
            constants.entry(name).and_modify(|constant| *constant = None).or_insert(Some(value));
        }
    }

    let mut sub_goals = Vec::new();
    for (expr, call) in code.calls(body) {
        if call.method.as_deref() != Some("AddSubGoal") || call.arguments.len() < 2 {
            continue;
        }
        let through_local = |arg| code.name(arg).and_then(|name| constants.get(name).copied().flatten());
        let arguments = call.arguments.iter().skip(1).map(|&arg| LuaSubGoalArgument {
            source: code.span(arg),
            literal: literal(code, arg).or_else(|| through_local(arg)),
        });
        sub_goals.push(LuaSubGoal {
            goal: code.span(call.arguments[0]),
            line: code.line(expr),
            arguments: arguments.collect(),
        });
    }
    sub_goals
}

fn read_sp_effects(code: Code, block: BlockId) -> Vec<LuaSpEffectUse> {
    let uses = code.calls(block).filter_map(|(expr, call)| {
        let method = SP_EFFECT_METHODS.into_iter().find(|&method| call.method.as_deref() == Some(method))?;
        let id = code.number(*call.arguments.get(1)?)? as i32;
        Some(LuaSpEffectUse { id, method, line: code.line(expr) })
    });
    uses.take(MAX_SP_EFFECTS).collect()
}

/// A clause of an odds chain, and the term its sum adds to the last one's.
struct OddsClause {
    condition: ExprId,
    body: BlockId,
    term: ExprId,
}

/// The odds chain in a block: an if / elseif chain of two or more clauses whose conditions are roll <= (or <)
/// a sum, the same roll each time, each sum the last one plus one term.
fn find_odds_chain(code: Code, block: BlockId) -> Option<(StatId, Vec<OddsClause>)> {
    code.tree.all_statements(block).find_map(|stat| {
        let LuaStatKind::If { clauses, .. } = &code.tree[stat].kind else { return None };
        if clauses.len() < 2 {
            return None;
        }
        let mut roll = None;
        let mut found: Vec<OddsClause> = Vec::new();
        for clause in clauses {
            let LuaExprKind::Binary { operator: "<=" | "<", left, right } = code.kind(clause.condition) else {
                return None;
            };
            let name = code.name(*left)?;
            if *roll.get_or_insert(name) != name {
                return None;
            }
            // Each sum is the last one plus one term (compared by source position of the same names)
            let sum = summands(code, *right);
            let (&term, before) = sum.split_last()?;
            if before.len() != found.len() || !before.iter().zip(&found).all(|(&a, b)| is_same_term(code, a, b.term)) {
                return None;
            }
            found.push(OddsClause { condition: clause.condition, body: clause.body, term });
        }
        Some((stat, found))
    })
}

fn summands(code: Code, expr: ExprId) -> Vec<ExprId> {
    let mut sum = Vec::new();
    let mut next = expr;
    while let LuaExprKind::Binary { operator: "+", left, right } = code.kind(next) {
        sum.push(*right);
        next = *left;
    }
    sum.push(match code.kind(next) {
        LuaExprKind::Paren(inner) => *inner,
        _ => next,
    });
    sum.reverse();
    sum
}

fn is_same_term(code: Code, a: ExprId, b: ExprId) -> bool {
    match (code.name(a), code.name(b)) {
        (Some(a), Some(b)) => a == b,
        _ => code.number(a).is_some_and(|a| code.number(b) == Some(a)),
    }
}
