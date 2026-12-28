//! A script's text as the page edits it (`LuaScriptView.cs`).

use sb_contract::{AppError, Project, Registry, Result};
use sb_lua::lua_lang::{LuaArgument, LuaMessage};
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::set_text;
use super::library::OfScript;
use super::view::LuaView;
use super::{text, words, LuaBank, LuaText};

pub(super) fn register(r: &mut Registry) {
    r.query("lua/script", |project, args: OfScript| script_text(project, args.script));
    r.edit("lua/script/apply", |project, args: ApplyScript| apply(project, args));
}

/// A place in a script that makes it unusable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "LuaScriptProblem")]
pub struct Problem {
    /// From 0, as `column`, which counts UTF-16 units.
    pub line: usize,
    pub column: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "LuaScriptText")]
pub struct ScriptText {
    pub script: u32,
    /// `430000_battle / 430000_battle.lua`
    pub title: String,
    /// Goes up with every change of the text.
    pub revision: u32,
    pub text: String,
    /// The binder has it as compiled Lua.
    pub is_bytecode: bool,
    pub is_unsaved: bool,
    /// The decompiler left something out, so that a change can't be saved.
    pub is_incomplete: bool,
    /// The first is why it can't be saved.
    pub problems: Vec<Problem>,
}

/// What is wrong with the syntax, in the user's language.
pub fn syntax_message(words: &Localization, message: &LuaMessage) -> String {
    let arguments: Vec<_> = message
        .arguments()
        .into_iter()
        .map(|argument| match argument {
            LuaArgument::Text(text) => text,
            LuaArgument::Key(key) => words.get(key).to_owned(),
        })
        .collect();
    let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
    words.format(message.key(), &arguments)
}

/// Why a script can't be saved.
pub(super) enum FoundProblem<'a> {
    Syntax(&'a sb_lua::lua_lang::LuaProblem),
    Unencodable(&'a sb_lua::lua_lang::shift_jis::LuaUnencodable),
}

pub(super) fn first_problem(text: &LuaText) -> Option<FoundProblem<'_>> {
    let syntax = text.parse().problems.first().map(FoundProblem::Syntax);
    syntax.or_else(|| text.unencodable().map(FoundProblem::Unencodable))
}

/// `Line 3, column 7: …`
pub(super) fn problem_text(words: &Localization, problem: FoundProblem) -> String {
    match problem {
        FoundProblem::Syntax(problem) => {
            let message = syntax_message(words, &problem.message);
            words.format("LUA_Data_Problem_At", &[&problem.line, &problem.column, &message])
        }
        FoundProblem::Unencodable(bad) => {
            words.format("LUA_Data_Unencodable", &[&bad.line, &bad.column, &bad.character.to_string()])
        }
    }
}

fn problems(words: &Localization, text: &LuaText) -> Vec<Problem> {
    let syntax = text.parse().problems.iter().map(|problem| Problem {
        line: problem.line.saturating_sub(1),
        column: usize::try_from(problem.column - 1).unwrap_or_default(),
        message: problem_text(words, FoundProblem::Syntax(problem)),
    });
    let unencodable = text.unencodable().map(|bad| Problem {
        line: bad.line.saturating_sub(1),
        column: bad.column.saturating_sub(1),
        message: problem_text(words, FoundProblem::Unencodable(bad)),
    });
    syntax.chain(unencodable).collect()
}

/// Null as long as it isn't text, or when it is gone.
fn script_text(project: &Project, id: u32) -> Result<Option<ScriptText>> {
    let bank = project.parts.get::<LuaBank>()?;
    let Ok(script) = bank.script(id) else { return Ok(None) };
    let Some(text) = script.text() else { return Ok(None) };
    let binder = bank.container_of(script).map(|container| container.name.as_str()).unwrap_or_default();
    Ok(Some(ScriptText {
        script: id,
        title: format!("{binder} / {}", script.entry_name),
        revision: script.revision,
        text: text.as_str().to_owned(),
        is_bytecode: script.is_bytecode(),
        is_unsaved: script.is_unsaved(),
        is_incomplete: script.is_incomplete,
        problems: problems(&words(project), text),
    }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ApplyLuaScript")]
pub struct ApplyScript {
    pub script: u32,
    pub text: String,
    /// Of the script, when the text was typed.
    pub revision: u32,
    /// It was typed over the text that was applied just before, too.
    pub follows: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "AppliedLuaState")]
pub enum AppliedState {
    Applied,
    /// It is what the script has.
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "AppliedLuaScript")]
pub struct Applied {
    pub state: AppliedState,
    /// Of the script, afterwards.
    pub revision: u32,
}

/// Gives a script the text that was typed, as one step. One with a syntax error is taken too: only the save refuses it.
fn apply(project: &mut Project, args: ApplyScript) -> Result<Applied> {
    let now = project.parts.get::<LuaBank>()?.script(args.script)?.revision;
    let last = project.parts.get::<LuaView>()?.last_applied;
    if now != args.revision && !(args.follows && last == Some((args.script, now))) {
        return Err(AppError::conflict(text(project, "LUA_Edit_Outdated", &[])));
    }
    let state = match set_text(project, args.script, args.text)? {
        true => AppliedState::Applied,
        false => AppliedState::Unchanged,
    };
    let revision = project.parts.get::<LuaBank>()?.script(args.script)?.revision;
    project.parts.get_mut::<LuaView>()?.last_applied = Some((args.script, revision));
    Ok(Applied { state, revision })
}

impl LuaText {
    /// The first problem that prevents this text from being saved. Used
    /// by the editor, the checks panel and external editor integrations.
    pub fn save_problem(&self, words: &Localization, incomplete: bool) -> Option<String> {
        if incomplete {
            Some(words.get("LUA_Data_Decompile_Incomplete").to_owned())
        } else {
            first_problem(self).map(|problem| problem_text(words, problem))
        }
    }
}
