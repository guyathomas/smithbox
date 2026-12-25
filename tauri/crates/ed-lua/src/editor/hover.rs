//! What is shown about a word of a script that the mouse rests on (`LuaHoverDocs.cs`).

use sb_contract::{Project, Registry, Result};
use sb_core::script_docs::{ScriptDoc, ScriptDocs, ScriptHover, ScriptHoverParam};
use sb_project::project_model::ProjectModel;
use serde::Deserialize;
use ts_rs::TS;

use super::library::parameter_list;
use super::suggest::{filled, method_notes};
use super::{words, LuaBank};
use crate::sim::format_number;

pub(super) fn register(r: &mut Registry) {
    r.query("lua/hover", hover);
}

/// A word of a line that the mouse rests on.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct HoverLua {
    /// The whole line, as it is typed.
    pub line: String,
    /// In UTF-16 units, as `end`.
    pub start: usize,
    pub end: usize,
}

/// The text up to a place that is counted in UTF-16 units, and the rest.
fn split_at(text: &str, place: usize) -> (&str, &str) {
    let mut units = 0;
    let at = text.char_indices().find(|(_, letter)| {
        units += letter.len_utf16();
        units > place
    });
    text.split_at(at.map_or(text.len(), |(at, _)| at))
}

fn param_names<'a>(params: impl IntoIterator<Item = (&'a str, bool)>) -> String {
    let name = |(name, optional): (&str, bool)| if optional { format!("[{name}]") } else { name.to_owned() };
    params.into_iter().map(name).collect::<Vec<_>>().join(", ")
}

fn doc_params(doc: &ScriptDoc) -> Option<String> {
    let params = doc.params.as_ref().filter(|params| !params.is_empty())?;
    Some(param_names(params.iter().map(|param| (param.name.as_deref().unwrap_or_default(), param.optional))))
}

fn with_returns(signature: String, returns: Option<&str>) -> String {
    match filled(returns) {
        Some(returns) => format!("{signature} → {returns}"),
        None => signature,
    }
}

fn hover(project: &Project, args: HoverLua) -> Result<Option<ScriptHover>> {
    let (before, rest) = split_at(&args.line, args.start);
    let (name, _) = split_at(rest, args.end.saturating_sub(args.start));
    let before = before.trim_end();
    let docs = ScriptDocs::of("LUA/Docs", project.parts.get::<ProjectModel>()?.descriptor.project_type);
    let find =
        |of: &str| docs.entries.iter().find(|doc| doc.of.as_deref() == Some(of) && doc.name.as_deref() == Some(name));
    let words = words(project);
    if let Some(before) = before.strip_suffix(':') {
        return Ok(method(project, name, before, &docs));
    }
    if before.ends_with('.') || name.is_empty() {
        return Ok(None);
    }
    let library = project.parts.get::<LuaBank>()?.library();
    let value = library.constants.get(name);
    let constant = value.map(|value| words.format("LUA_Completion_Constant", &[&name, &format_number(*value)]));

    if let Some(doc) = find("Goal") {
        let params = doc_params(doc).map(|params| format!(", {params}")).unwrap_or_default();
        let signature = format!("goal:AddSubGoal({name}, lifeTime{params})");
        let hover = ScriptHover { signature, notes: constant.into_iter().collect(), ..ScriptHover::default() };
        return Ok(Some(hover.with(Some(doc))));
    }
    if let Some(function) = library.functions.get(name) {
        let doc = find("Function");
        let parameters = parameter_list(&function.parameters, function.is_vararg);
        let signature = format!("function {name}({parameters})");
        let param = |name: &String| ScriptHoverParam { name: name.clone(), ..ScriptHoverParam::default() };
        let hover = ScriptHover {
            signature: with_returns(signature, doc.and_then(|doc| doc.returns.as_deref())),
            params: function.parameters.iter().map(param).collect(),
            ..ScriptHover::default()
        };
        return Ok(Some(hover.with(doc)));
    }
    let constant = constant.map(|signature| ScriptHover { signature, ..ScriptHover::default() });
    Ok(constant.map(|hover| hover.with(find("Constant"))))
}

/// A method of the engine: as written in the descriptions, or else in the notes.
fn method(project: &Project, name: &str, before: &str, docs: &ScriptDocs) -> Option<ScriptHover> {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_';
    let receiver = &before[before.trim_end_matches(is_part).len()..];
    // As it is written when it is readable. Names don't repeat across the two
    let receiver = matches!(receiver, "ai" | "goal").then_some(receiver);
    let is_it = |doc: &&ScriptDoc| doc.of.as_deref() == Some("Method") && doc.name.as_deref() == Some(name);
    let of_receiver = |doc: &&ScriptDoc| receiver.is_none() || doc.receiver.as_deref() == receiver;
    let mut entries = docs.entries.iter().filter(is_it);
    let doc = docs.entries.iter().filter(is_it).find(of_receiver).or_else(|| entries.next());
    let note = method_notes(&words(project)).get(name);
    if doc.is_none() && note.is_none() {
        return None;
    }
    let of_doc = doc.and_then(|doc| doc.receiver.as_deref());
    let of = of_doc.or(note.and_then(|note| note.receiver.as_deref())).or(receiver).unwrap_or("ai");
    let params = doc.and_then(doc_params).or_else(|| note?.args.clone()).unwrap_or_default();
    let note_returns = note.and_then(|note| note.returns.as_deref());
    let returns = doc.and_then(|doc| doc.returns.as_deref()).or(note_returns);
    let hover = ScriptHover {
        signature: with_returns(format!("{of}:{name}({params})"), returns),
        description: note.and_then(|note| note.description.clone()).unwrap_or_default(),
        returns: note_returns.unwrap_or_default().to_owned(),
        ..ScriptHover::default()
    };
    Some(hover.with(doc))
}
