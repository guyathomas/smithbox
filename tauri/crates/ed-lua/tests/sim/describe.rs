//! What the crate says about a script, as the lines that the parity app's ScriptLuaSim makes of it in C#.

use std::sync::Arc;

use ed_lua::sim::{
    LuaActStep, LuaAnswer, LuaBattleGoal, LuaGoalKind, LuaInputKind, LuaInputLabel, LuaInterruptResult, LuaLibrary,
    LuaLiteral, LuaNote, LuaNpcState, LuaScene, LuaSituation, LuaSituationInput, LuaSituationResult, LuaSpan, LuaWorld,
};
use sb_lua::lua_lang::{parse, ExprId, LuaNode};
use sb_params::format_f64;

const VALUES: [f64; 15] = [0.0, 1.0, 2.5, 5.0, 10.0, 30.0, 50.0, 70.0, 100.0, 90.0, -1.0, 180.0, 0.3, 270.0, 45.0];
const DISTANCES: [f64; 10] = [0.0, 0.5, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 20.0, 4.4];
const ANGLES: [f64; 12] = [0.0, 10.0, 44.0, 45.0, 46.0, -90.0, 135.0, 180.0, -179.5, 90.0, -30.0, 1000.0];

/// Random numbers for the values both programs try
struct Dice(u32);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % sides
    }

    fn of(&mut self, values: &[f64]) -> f64 {
        values[self.roll(values.len())]
    }
}

pub struct ScriptedScene {
    pub distance: f64,
    pub target_angle_from_self: f64,
    pub self_angle_from_target: f64,
}

impl LuaScene for ScriptedScene {
    fn distance(&self) -> f64 {
        self.distance
    }

    fn target_angle_from_self(&self) -> f64 {
        self.target_angle_from_self
    }

    fn self_angle_from_target(&self) -> f64 {
        self.self_angle_from_target
    }
}

pub struct ScriptedNpc(pub i32);

impl LuaNpcState for ScriptedNpc {
    fn map_hit_radius(&self) -> Option<f64> {
        (self.0 % 4 != 0).then(|| f64::from(self.0) * 0.25)
    }

    fn has_sp_effect(&self, id: i32) -> bool {
        id.rem_euclid(7) == self.0 % 7
    }

    fn think_param(&self, field: &str) -> Option<f64> {
        let length = field.encode_utf16().count() as i32;
        (length % 3 != 0).then(|| f64::from(length + self.0) * 0.5)
    }

    fn target_has_sp_effect(&self, id: i32) -> bool {
        id.rem_euclid(5) == self.0 % 5
    }

    fn is_target_guarding(&self) -> Option<bool> {
        (self.0 % 3 != 0).then_some(self.0 % 3 == 1)
    }

    fn team_role(&self) -> Option<f64> {
        (self.0 % 5 != 0).then(|| f64::from(self.0 % 5 - 2))
    }
}

pub fn library(scripts: &[String]) -> Arc<LuaLibrary> {
    let mut library = LuaLibrary::default();
    for script in scripts {
        library.add(&Arc::new(parse(script.as_str())), true);
    }
    Arc::new(library)
}

pub fn describe(source: &str, libraries: &[String], seed: u32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut dice = Dice(seed.max(1));
    let library = library(libraries);
    let script = Arc::new(parse(source));
    let first = match LuaBattleGoal::read(&script, None) {
        Ok(goal) => goal,
        Err(why) => return vec![format!("none {}", why.key())],
    };
    if let Err(why) = LuaBattleGoal::read(&script, Some("no such table")) {
        lines.push(format!("other table: {}", why.key()));
    }
    for (index, table) in first.tables.iter().take(3).enumerate() {
        let goal = match LuaBattleGoal::read(&script, Some(table)) {
            Ok(goal) => Arc::new(goal),
            Err(why) => {
                lines.push(format!("table {table}: {}", why.key()));
                continue;
            }
        };
        describe_goal(&mut lines, &goal, &mut dice);
        describe_situation(&mut lines, &goal, &library, &mut dice, if index == 0 { 4 } else { 1 });
    }
    lines
}

/// The lines that differ, the C#'s first. What the C# ends with an exception isn't compared from there on.
pub fn differences(expected: &[String], actual: &[String]) -> Vec<(String, String)> {
    let count = expected.iter().position(|line| line == "throws").unwrap_or(expected.len().max(actual.len()));
    let line = |lines: &[String], index: usize| lines.get(index).cloned().unwrap_or_else(|| "(none)".into());
    let pairs = (0..count).map(|index| (line(expected, index), line(actual, index)));
    pairs.filter(|(expected, actual)| expected != actual).collect()
}

fn text<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "-".into(), |value| value.to_string())
}

pub fn number(value: f64) -> String {
    format_f64(value)
}

fn yes(value: bool) -> &'static str {
    if value {
        "y"
    } else {
        "n"
    }
}

fn literal(literal: Option<LuaLiteral>) -> String {
    text(literal.map(|l| format!("{}:{}:{}:{}", l.first, l.last, number(l.value), l.line)))
}

fn list(values: impl IntoIterator<Item = String>) -> String {
    values.into_iter().collect::<Vec<_>>().join(" ")
}

fn describe_goal(lines: &mut Vec<String>, goal: &LuaBattleGoal, dice: &mut Dice) {
    let tree = goal.script.tree.as_ref().unwrap();
    let range = |node: &dyn LuaNode| format!("{}:{}", node.first(), node.last());
    let node = |expr: Option<ExprId>| text(expr.map(|expr| range(&tree[expr])));
    lines.push(format!(
        "goal {} {} {:?} {} {} activate {} {} interrupt {} {} after {} {} {} tables {}",
        text(goal.goal_name.as_ref()),
        goal.table,
        goal.kind,
        text(goal.weight_table.as_ref()),
        text(goal.function_table.as_ref()),
        goal.activate_line,
        node(Some(goal.activate)),
        goal.interrupt_line,
        node(goal.interrupt),
        text(goal.after_function.as_ref()),
        goal.after_function_line,
        node(goal.after_function_node),
        goal.tables.join(","),
    ));
    let mut functions: Vec<_> = goal.functions.iter().collect();
    functions.sort();
    let functions = functions.into_iter().map(|(name, &function)| format!("{name}:{}", tree[function].first));
    lines.push(format!("functions {}", list(functions)));
    lines.push(format!(
        "observed {} interrupts {} of {} uses {}",
        list(goal.observed_sp_effects.iter().map(|o| format!("{}:{}:{}", o.target, o.id, o.line))),
        list(goal.interrupt_types.iter().map(|(name, line)| format!("{name}:{line}"))),
        list(goal.interrupt_sp_effects.iter().map(|(id, line)| format!("{id}:{line}"))),
        list(goal.sp_effects.iter().map(|s| format!("{}:{}:{}", s.id, s.method, s.line))),
    ));
    if goal.kind == LuaGoalKind::Odds {
        let mut terms: Vec<_> = goal.odds_terms.iter().collect();
        terms.sort();
        let chain = text(goal.odds_chain.map(|chain| range(&tree[chain])));
        lines.push(format!("odds {chain} {}", list(terms.iter().map(|(name, act)| format!("{name}:{act}")))));
    }
    for act in goal.acts.values() {
        let cooldowns =
            act.cooldowns.iter().map(|c| format!("{},{},{}", literal(c.animation), literal(c.seconds), c.line));
        let source = |goal_span: Option<LuaSpan>| goal_span.map_or("SetCoolTime", |span| goal.text(span)).to_string();
        let plays = act.animation_candidates().into_iter().map(|(id, from)| format!("{id}={}", source(from)));
        lines.push(format!(
            "act {} {} {} {} {} {} {} cooldowns {} plays {}",
            act.id,
            text(act.function.as_ref()),
            act.register_line,
            act.function_line,
            node(act.function_node),
            text(act.odds_clause),
            node(act.odds_term),
            list(cooldowns),
            list(plays),
        ));
        for sub in act.sub_goals.iter() {
            let arguments = sub.arguments.iter().map(|a| format!("{}={}", goal.text(a.source), literal(a.literal)));
            let arguments: Vec<_> = arguments.collect();
            lines.push(format!("  sub {} {} {}", goal.text(sub.goal), sub.line, arguments.join("; ")));
        }
    }
    for row in &goal.rows {
        let weights = row.weights.iter().map(|(act, &weight)| format!("{act}={}", literal(Some(weight))));
        lines.push(format!("row {} {}: {}", row.line, goal.path(row).join(" / "), list(weights)));
    }
    if !goal.rows.is_empty() {
        let row = &goal.rows[dice.roll(goal.rows.len())];
        let changed = row.weights.values().next().unwrap();
        let after = goal.replace_literal(changed, dice.of(&VALUES));
        let after: Vec<u16> = after.encode_utf16().collect();
        let start = goal.script.tokens[changed.first].start;
        let shown = String::from_utf16_lossy(&after[start..after.len().min(start + 8)]).replace(['\n', '\r'], " ");
        lines.push(format!("replaced {} {shown}", after.len()));
    }
}

fn input(input: &LuaSituationInput) -> String {
    let choice = input.choice.as_deref().filter(|_| input.kind == LuaInputKind::Choice).unwrap_or("");
    format!("{:?} {} {} {choice}", input.kind, number(input.number), yes(input.boolean))
}

fn notes(notes: &[LuaNote]) -> String {
    notes.iter().map(|note| format!("{} {}", note.line, note.message)).collect::<Vec<_>>().join("; ")
}

pub fn steps<'a>(steps: impl IntoIterator<Item = &'a LuaActStep>) -> String {
    let step = |s: &LuaActStep| {
        format!(
            "{:?} {} {} {} {} {} {}{} {}",
            s.kind,
            s.goal,
            s.line,
            number(s.life),
            s.animation,
            number(s.distance),
            yes(s.walk),
            yes(s.right),
            number(s.angle)
        )
    };
    steps.into_iter().map(step).collect::<Vec<_>>().join("; ")
}

fn result(result: &LuaSituationResult) -> String {
    let mut literals: Vec<_> = result.assigned_literals.iter().collect();
    literals.sort();
    format!(
        "{} literals {} last {} notes {}",
        list(result.weights.iter().map(|(act, &weight)| format!("{act}={}", number(weight)))),
        list(literals.into_iter().map(ToString::to_string)),
        result.last_weight_line,
        notes(&result.notes)
    )
}

pub fn interrupt(result: &LuaInterruptResult) -> String {
    format!(
        "{} {} {}{}{} steps {} calls {} notes {}",
        result.kind,
        text(result.sp_effect),
        yes(result.handled),
        yes(result.clears_sub_goals),
        yes(result.replans),
        steps(&result.steps),
        list(result.calls.iter().map(|(line, call)| format!("{line}:{call}"))),
        notes(&result.notes)
    )
}

fn answer(answer: Option<LuaAnswer>) -> String {
    text(answer.map(|answer| match answer {
        LuaAnswer::Bool(value) => yes(value).into(),
        LuaAnswer::Number(value) => number(value),
    }))
}

/// Sets the inputs to random values
fn set(situation: &mut LuaSituation, dice: &mut Dice) {
    for input in situation.inputs_mut() {
        input.number = dice.of(&VALUES);
        input.boolean = dice.roll(2) == 0;
        if input.kind == LuaInputKind::Choice {
            input.choice = input.choices.get_index(dice.roll(input.choices.len() + 1)).cloned();
        }
    }
}

fn describe_situation(
    lines: &mut Vec<String>,
    goal: &Arc<LuaBattleGoal>,
    library: &Arc<LuaLibrary>,
    dice: &mut Dice,
    rounds: usize,
) {
    let mut situation = LuaSituation::new(goal.clone(), library.clone());
    let (count, set_by_script) = (situation.inputs().len(), situation.indexed_set_by_script());
    lines.push(format!("inputs {count} set by script {set_by_script}"));
    for i in situation.inputs() {
        lines.push(format!(
            "in {} {} [{}] {}{}{} {} {} {} {} | {} | {} | {}",
            i.line,
            input(i),
            i.choices.iter().map(String::as_str).collect::<Vec<_>>().join(","),
            yes(i.is_live()),
            yes(i.scene_query.is_some()),
            yes(i.npc_query.is_some()),
            text(i.cooldown_act),
            text(i.cooldown_animation),
            text(i.cooldown_seconds.map(number)),
            text(i.indexed_key.as_ref()),
            i.key,
            match &i.label {
                LuaInputLabel::Text(text) => text.clone(),
                LuaInputLabel::Message(message) => message.to_string(),
            },
            goal.text(i.detail),
        ));
    }

    for round in 0..rounds {
        if round > 0 {
            set(&mut situation, dice);
        }
        let scene = (dice.roll(3) != 0).then(|| ScriptedScene {
            distance: dice.of(&DISTANCES),
            target_angle_from_self: dice.of(&ANGLES),
            self_angle_from_target: dice.of(&ANGLES),
        });
        let npc = (dice.roll(3) != 0).then(|| ScriptedNpc(dice.roll(60) as i32));
        let world = LuaWorld {
            scene: scene.as_ref().map(|scene| scene as &dyn LuaScene),
            npc: npc.as_ref().map(|npc| npc as &dyn LuaNpcState),
        };
        situation.live = dice.roll(2) == 0;

        let evaluated = situation.evaluate(&world);
        lines.push(format!("weights {}", result(&evaluated)));
        let percent = evaluated.percentages();
        lines.push(format!("percent {}", list(percent.iter().map(|(act, &p)| format!("{act}={}", number(p))))));
        let told = situation.inputs().iter().filter(|i| i.from_npc).map(|i| format!("{}: {}", i.key, input(i)));
        let told: Vec<_> = told.collect();
        if !told.is_empty() {
            lines.push(format!("npc {}", told.join("; ")));
        }
        let queries: Vec<_> = situation.inputs().iter().map(|i| (i.scene_query, i.npc_query)).collect();
        let mut answers = Vec::new();
        for (scene, npc) in queries.into_iter().filter(|(scene, npc)| scene.is_some() || npc.is_some()) {
            let scene = scene.map(|query| answer(situation.scene_value(&world, query))).unwrap_or_default();
            let npc = npc.map(|query| answer(situation.npc_value(&world, query))).unwrap_or_default();
            answers.push(format!("{scene}/{npc}"));
        }
        if !answers.is_empty() {
            lines.push(format!("answers {}", answers.join(" ")));
        }

        let distance = dice.of(&DISTANCES);
        for &act in goal.acts.keys() {
            let plan = situation.plan_act(&world, act, distance);
            lines.push(format!("plan {act} at {}: {}", number(distance), steps(&plan)));
        }
        if goal.after_function_node.is_some() {
            let plan = situation.plan_function(&world, goal.after_function_node, distance, None);
            lines.push(format!("after {}", steps(&plan)));
        }

        let kind = dice.roll(goal.interrupt_types.len() + 1);
        let sp_effect = dice.roll(goal.interrupt_sp_effects.len() + 1);
        let kind = goal.interrupt_types.get(kind).map_or("Damaged", |(kind, _)| kind);
        let sp_effect = goal.interrupt_sp_effects.get(sp_effect).map(|&(id, _)| id);
        let interrupted = situation.run_interrupt(&world, kind, sp_effect, distance);
        if goal.interrupt.is_some() {
            lines.push(format!("interrupt {}", interrupt(&interrupted)));
        }
        lines.push(format!("again {}", result(&situation.evaluate(&world))));
    }
}
