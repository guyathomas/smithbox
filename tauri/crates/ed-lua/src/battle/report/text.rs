use crate::sim::{format_number, LuaActStep, LuaNote, LuaSimMessage, LuaStepKind};
use sb_lua::lua_lang::LuaArgument;
use sb_settings::{localization::Argument, Localization};
use serde::Serialize;
use ts_rs::TS;

pub(super) fn translated(words: &Localization, key: &str, args: Vec<LuaArgument>) -> String {
    let texts = args
        .into_iter()
        .map(|arg| match arg {
            LuaArgument::Text(text) => text,
            LuaArgument::Key(key) => words.get(key).to_owned(),
        })
        .collect::<Vec<_>>();
    let values = texts.iter().map(|arg| arg as &dyn Argument).collect::<Vec<_>>();
    words.format(key, &values)
}
pub(super) fn message(words: &Localization, msg: &LuaSimMessage) -> String {
    translated(words, msg.key(), msg.arguments())
}
#[derive(Serialize, TS)]
#[ts(rename = "LuaBattleNote")]
pub(super) struct Note {
    line: usize,
    message: String,
}

pub(super) fn notes(words: &Localization, notes: &[LuaNote], limit: usize) -> Vec<Note> {
    notes.iter().take(limit).map(|n| Note { line: n.line, message: message(words, &n.message) }).collect()
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaBattleStep")]
pub(super) struct Step {
    line: usize,
    goal: String,
    text: String,
    playable: bool,
}

pub(super) fn step(words: &Localization, s: &LuaActStep) -> Step {
    use LuaStepKind::*;
    let value = match s.kind {
        Clip => words.format("LUA_Step_Clip", &[&super::time::animation_name(s.animation)]),
        Approach => {
            words.format(if s.walk { "LUA_Step_Walk_To" } else { "LUA_Step_Run_To" }, &[&format_number(s.distance)])
        }
        Leave => words.format("LUA_Step_Leave", &[&format_number(s.distance)]),
        Sideway => words.get(if s.right { "LUA_Step_Strafe_Right" } else { "LUA_Step_Strafe_Left" }).to_owned(),
        Turn => words.format("LUA_Step_Turn", &[&format_number(s.angle)]),
        Wait => words.format("LUA_Step_Wait", &[&format_number(s.life)]),
        Other => s.goal.clone(),
    };
    Step { line: s.line, goal: s.goal.clone(), text: value, playable: s.kind != Other }
}
pub(super) fn steps(words: &Localization, items: &[LuaActStep]) -> Vec<Step> {
    items.iter().map(|s| step(words, s)).collect()
}
