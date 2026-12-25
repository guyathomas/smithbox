//! What can be typed in a script (`HavokCompletionSource.cs`), besides its own words and the keywords, which the page has. The page picks
//! those that fit what is typed and where.

use std::collections::HashSet;
use std::sync::LazyLock;

use fancy_regex::Regex;
use sb_contract::{Project, Registry, Result};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::bank::Paired;
use super::script_text::regex;
use super::view::OfBehaviorScript;
use super::{Annotation, Annotations, Call, ScriptText, Scripts};
use crate::behavior_ui::{event_names, variable_names};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/script/suggest", |project, args: OfBehaviorScript| suggest(project, args));
}

/// What the engine gives to scripts: all that those of the games call.
pub(super) const ENGINE: [&str; 16] = [
    "env",
    "act",
    "hkbGetVariable",
    "hkbSetVariable",
    "hkbFireEvent",
    "hkbIsNodeActive",
    "hkbIsBoneValid",
    "hkbGetBoneLocalSpace",
    "hkbGetBoneModelSpace",
    "hkbGetOldBoneModelSpace",
    "hkbGetWorldFromModel",
    "hkbSetBoneLocalSpace",
    "hkbSetBoneModelSpace",
    "hkVector4",
    "hkQuaternion",
    "hkQsTransform",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum ScriptSuggestionKind {
    /// Not in the brackets of `act(…)`.
    Env,
    /// Not in the brackets of `env(…)`.
    Act,
    Function,
    Engine,
    /// Only in the string of `hkbFireEvent("…")`.
    Event,
    /// Only in the string of `hkbGetVariable("…")` and `hkbSetVariable("…")`.
    Variable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ScriptSuggestion {
    pub name: String,
    pub kind: ScriptSuggestionKind,
    pub detail: String,
    /// What is typed for it. Null for the name.
    pub insert: Option<String>,
}

/// The names that the top of a script defines: lines such as `GetSpEffectID = 1116`, up to the first of another kind.
fn defined(text: &ScriptText) -> HashSet<&str> {
    static DEFINITION: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*([A-Za-z_]\w*)\s*=\s*-?\d+\s*(--.*)?$"));
    let lines = text.as_str().split('\n').filter(|line| {
        let line = line.trim_start();
        !line.is_empty() && !line.starts_with("--")
    });
    let names = lines.map_while(|line| DEFINITION.captures(line).ok().flatten()?.get(1).map(|name| name.as_str()));
    names.collect()
}

pub(super) fn filled(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.is_empty())
}

pub(super) fn call_key(call: Call) -> &'static str {
    match call {
        Call::Env => "HAVOK_Completion_Env",
        Call::Act => "HAVOK_Completion_Act",
    }
}

fn detail(words: &Localization, entry: &Annotation, call: Call, inserts_id: bool) -> String {
    let line = |key: &str, text: &Option<String>| filled(text).map(|text| words.format(key, &[&text]));
    let mut lines = vec![words.format(call_key(call), &[&entry.id])];
    lines.extend(line("HAVOK_Completion_Takes", &entry.takes));
    lines.extend(line("HAVOK_Completion_Returns", &entry.returns));
    lines.extend(filled(&entry.comment).map(str::to_owned));
    lines.extend(line("HAVOK_Completion_Official", &entry.official));
    if entry.handled == Some(false) {
        lines.push(words.get("HAVOK_Completion_Not_Handled").to_owned());
    }
    if inserts_id {
        lines.push(words.get("HAVOK_Completion_Inserts_Id").to_owned());
    }
    lines.join("\n")
}

fn suggest(project: &Project, args: OfBehaviorScript) -> Result<Vec<ScriptSuggestion>> {
    let words = project.shared.get::<Localization>();
    let Ok(script) = project.parts.get::<Scripts>()?.get(args.script) else { return Ok(Vec::new()) };
    let mut found = Vec::new();
    if let Some(names) = Annotations::of(project.parts.get::<ProjectModel>()?.descriptor.project_type) {
        let defined = defined(&script.text);
        for (call, kind) in [(Call::Env, ScriptSuggestionKind::Env), (Call::Act, ScriptSuggestionKind::Act)] {
            for entry in names.entries(call) {
                let Some(name) = filled(&entry.name) else { continue };
                // The number does the same in any script
                let insert = (!defined.contains(name)).then(|| entry.id.to_string());
                let detail = detail(&words, entry, call, insert.is_some());
                found.push(ScriptSuggestion { name: name.to_owned(), kind, detail, insert });
            }
        }
    }
    let mut add = |name: &str, kind, detail| {
        found.push(ScriptSuggestion { name: name.to_owned(), kind, detail, insert: None });
    };
    for script in Paired::of(project, args.view)?.read() {
        for (name, line) in script.text.functions() {
            let detail = words.format("HAVOK_Completion_Function", &[&script.name, &(line + 1)]);
            add(name, ScriptSuggestionKind::Function, detail);
        }
    }
    for name in ENGINE {
        add(name, ScriptSuggestionKind::Engine, String::new());
    }
    let events = (event_names(project, args.view)?.0, ScriptSuggestionKind::Event, "HAVOK_Completion_Event");
    let variables = (variable_names(project, args.view)?, ScriptSuggestionKind::Variable, "HAVOK_Completion_Variable");
    for (names, kind, key) in [events, variables] {
        let mut seen = HashSet::new();
        for (index, name) in names.iter().enumerate().filter(|(_, name)| !name.is_empty()) {
            if seen.insert(name) {
                add(name, kind, words.format(key, &[&index]));
            }
        }
    }
    Ok(found)
}
