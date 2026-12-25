//! What can be typed at a place of a script (`LuaCompletionSource.cs`), and the notes on the methods of the game (`LuaAiMethods.cs`).
//! The page picks those that fit what is typed.

use std::sync::{Arc, OnceLock};

use indexmap::IndexMap;
use sb_contract::{Project, ProjectType, Registry, Result};
use sb_project::project_model::ProjectModel;
use sb_settings::{Assets, Localization};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::library::{parameter_list, Names, OfScript};
use super::{words, BinderKind, LuaBank};
use crate::sim::format_number;

pub(super) fn register(r: &mut Registry) {
    r.query("lua/suggest", |project, args: OfScript| suggest(project, args.script));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
#[ts(rename = "LuaSuggestionKind")]
pub enum SuggestionKind {
    /// Only behind a `:`, the others only without a separator.
    Method,
    Function,
    Constant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct LuaSuggestion {
    pub name: String,
    pub kind: SuggestionKind,
    pub detail: String,
}

/// What is known of a method of the engine (`Assets/LUA/AI Methods.json`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(super) struct MethodNote {
    /// `ai` or `goal`
    pub receiver: Option<String>,
    pub name: String,
    pub args: Option<String>,
    pub returns: Option<String>,
    pub description: Option<String>,
    /// The games that are known to have it. Without them it is only offered where a script calls it.
    pub games: Option<Vec<String>>,
}

pub(super) fn filled(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty())
}

impl MethodNote {
    fn is_for(&self, game: ProjectType) -> bool {
        self.games.iter().flatten().any(|name| name.eq_ignore_ascii_case(&format!("{game:?}")))
    }

    /// `ai:GetDist(target) → number`, then the description
    fn detail(&self) -> String {
        let receiver = self.receiver.as_deref().unwrap_or_default();
        let mut detail = format!("{receiver}:{}({})", self.name, self.args.as_deref().unwrap_or("…"));
        if let Some(returns) = filled(self.returns.as_deref()) {
            detail += &format!(" → {returns}");
        }
        if let Some(description) = filled(self.description.as_deref()) {
            detail += &format!("\n{description}");
        }
        detail
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct MethodNotes {
    methods: Vec<MethodNote>,
}

/// By name, read once. None when the file can't be read.
pub(super) fn method_notes(words: &Localization) -> &'static IndexMap<String, MethodNote> {
    static NOTES: OnceLock<IndexMap<String, MethodNote>> = OnceLock::new();
    NOTES.get_or_init(|| {
        let path = Assets::path("LUA/AI Methods.json");
        let data = std::fs::read(&path).map_err(|error| error.to_string());
        let notes = data.and_then(|data| serde_json::from_slice(&data).map_err(|error| error.to_string()));
        let notes: MethodNotes = notes.unwrap_or_else(|error| {
            tracing::error!("{} {error}", words.format("LUA_AI_Methods_Load_Failed", &[&path.display().to_string()]));
            MethodNotes::default()
        });
        let mut by_name = IndexMap::new();
        for note in notes.methods.into_iter().filter(|note| !note.name.is_empty()) {
            by_name.entry(note.name.clone()).or_insert(note);
        }
        by_name
    })
}

/// The most specific first: the functions of the script's binder, then those and the constants of the library, and the methods that
/// the scripts of both call. What isn't text yet is left out (`lua/names/read`).
fn suggest(project: &Project, script: u32) -> Result<Vec<LuaSuggestion>> {
    let bank = project.parts.get::<LuaBank>()?;
    let Ok(script) = bank.script(script) else { return Ok(Vec::new()) };
    let (words, library) = (words(project), bank.library());
    let common = bank.containers().find(|container| container.kind == BinderKind::Common);
    let common = common.filter(|common| common.doc != script.container);
    let own: Option<Arc<Names>> = bank.container_of(script).map(|container| bank.names(container));
    let common = common.map(|container| bank.names(container));

    let mut found: IndexMap<(SuggestionKind, String), String> = IndexMap::new();
    let mut add = |kind, name: &str, detail: String| {
        found.entry((kind, name.to_owned())).or_insert(detail);
    };
    for (name, (parameters, from)) in own.iter().flat_map(|own| &own.functions) {
        add(SuggestionKind::Function, name, words.format("LUA_Completion_Function", &[name, parameters, from]));
    }
    for (name, function) in &library.functions {
        let parameters = parameter_list(&function.parameters, function.is_vararg);
        let detail = words.format("LUA_Completion_Function", &[name, &parameters, &library.name]);
        add(SuggestionKind::Function, name, detail);
    }
    for (name, value) in &library.constants {
        add(SuggestionKind::Constant, name, words.format("LUA_Completion_Constant", &[name, &format_number(*value)]));
    }

    let mut counts: IndexMap<&str, usize> = IndexMap::new();
    for (name, count) in [&own, &common].into_iter().flatten().flat_map(|names| &names.methods) {
        *counts.entry(name).or_default() += count;
    }
    let notes = method_notes(&words);
    for (name, count) in &counts {
        let uses = words.format("LUA_Completion_Method_Uses", &[count]);
        let detail = notes.get(*name).map_or(uses.clone(), |note| format!("{}\n{uses}", note.detail()));
        add(SuggestionKind::Method, name, detail);
    }
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    for (name, note) in notes.iter().filter(|(_, note)| note.is_for(game)) {
        add(SuggestionKind::Method, name, note.detail());
    }
    Ok(found.into_iter().map(|((kind, name), detail)| LuaSuggestion { name, kind, detail }).collect())
}
