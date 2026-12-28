use super::{interrupts, text, Battle};
use crate::sim::{LuaAct, LuaBattleGoal, LuaGoalKind, LuaInputKind, LuaInputLabel, LuaSituationInput};
use sb_contract::Project;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[ts(rename = "LuaGoalReport")]
pub(super) struct Goal {
    name: String,
    table: String,
    tables: Vec<String>,
    kind: Option<String>,
    activate: usize,
    inputs: Vec<Input>,
    notes: Vec<text::Note>,
    last_weight: usize,
    acts: Vec<Act>,
    interrupts: Option<interrupts::Options>,
}
#[derive(Serialize, TS)]
#[ts(rename = "LuaSituationValue")]
#[serde(tag = "kind")]
enum Value {
    Boolean { value: bool },
    Number { value: f64 },
    Choice { value: Option<String>, choices: Vec<String> },
}
#[derive(Serialize, TS)]
#[ts(rename = "LuaInputReport")]
struct Input {
    key: String,
    label: String,
    line: usize,
    detail: String,
    live: bool,
    from_npc: bool,
    value: Value,
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaActReport")]
struct Act {
    id: i32,
    function: Option<String>,
    line: usize,
    percent: f64,
    weight: f64,
    steps: Vec<text::Step>,
    subgoals: Vec<String>,
    cooldowns: Vec<String>,
}

fn input(words: &Localization, goal: &LuaBattleGoal, i: &LuaSituationInput) -> Input {
    let label = match &i.label {
        LuaInputLabel::Text(text) => text.clone(),
        LuaInputLabel::Message(msg) => text::message(words, msg),
    };
    let value = match i.kind {
        LuaInputKind::Boolean => Value::Boolean { value: i.boolean },
        LuaInputKind::Number => Value::Number { value: i.number },
        LuaInputKind::Choice => Value::Choice { value: i.choice.clone(), choices: i.choices.iter().cloned().collect() },
    };
    Input {
        key: i.key.clone(),
        label,
        line: i.line,
        detail: goal.text(i.detail).to_owned(),
        live: i.is_live(),
        from_npc: i.from_npc,
        value,
    }
}
fn act(
    words: &Localization,
    goal: &LuaBattleGoal,
    a: &LuaAct,
    percent: f64,
    weight: f64,
    steps: Vec<text::Step>,
) -> Act {
    let cooldowns = a
        .cooldowns
        .iter()
        .map(|c| {
            let animation = c.animation.as_ref().map_or_else(|| "?".into(), |lit| lit.text());
            let seconds = c.seconds.as_ref().map_or_else(|| "?".into(), |lit| lit.text());
            words.format("LUA_Battle_Cooldown", &[&animation, &seconds])
        })
        .collect();
    Act {
        id: a.id,
        function: a.function.clone(),
        line: a.function_line,
        percent,
        weight,
        steps,
        subgoals: a.sub_goals.iter().take(8).map(|s| goal.text(s.goal).to_owned()).collect(),
        cooldowns,
    }
}
pub(super) fn read(p: &Project, words: &Localization, b: &Battle) -> Option<Goal> {
    let situation = b.situation.as_ref()?;
    let goal = situation.goal();
    let result = b.result.as_ref()?;
    let percent = result.percentages();
    let acts = goal
        .acts
        .values()
        .map(|a| {
            let steps = b.plans.acts.get(&a.id).map(|steps| text::steps(words, steps)).unwrap_or_default();
            act(
                words,
                goal,
                a,
                percent.get(&a.id).copied().unwrap_or_default(),
                result.weights.get(&a.id).copied().unwrap_or_default(),
                steps,
            )
        })
        .collect();
    let kind = match goal.kind {
        LuaGoalKind::Table => None,
        LuaGoalKind::Odds => Some("Odds".into()),
        LuaGoalKind::Direct => Some("Direct".into()),
    };
    Some(Goal {
        name: goal.goal_name.clone().unwrap_or_else(|| b.book.name.clone()),
        table: goal.table.clone(),
        tables: goal.tables.clone(),
        kind,
        activate: goal.activate_line,
        inputs: situation.inputs().iter().map(|i| input(words, goal, i)).collect(),
        notes: text::notes(words, &result.notes, 3),
        last_weight: result.last_weight_line,
        acts,
        interrupts: interrupts::options(p, goal),
    })
}
