//! What each editor does for the tools that are there once for all editors: `get_status`, `undo`, `save`, `run_checks`,
//! `compare_vanilla` and `revert_to_vanilla`.

use std::sync::Arc;

use sb_contract::{HistoryId, Project, Shared};
use serde_json::Value;

use super::tool::{ToolCall, ToolError, ToolResult};

/// The editors as the tools call them, in the order in which `save` goes through them, with what the user knows them as.
pub const EDITORS: [(&str, &str); 15] = [
    ("params", "Param Editor"),
    ("text", "Text Editor"),
    ("maps", "Map Editor"),
    ("gparams", "Graphics Param Editor"),
    ("timeacts", "Time Act Editor"),
    ("emevd", "EMEVD Editor"),
    ("esd", "ESD Editor"),
    ("lua", "Lua Editor"),
    ("materials", "Material Editor"),
    ("behaviors", "Behavior Editor"),
    ("cutscenes", "Cutscene Editor"),
    ("fx", "FX Editor"),
    ("havok", "Havok Editor"),
    ("models", "Model Editor"),
    ("textures", "Texture Viewer"),
];

/// An editor registers its part as a service: `r.service::<dyn EditorPart>(Arc::new(MapPart))`. As long as there is none,
/// these tools say that this version of Smithbox can't do that yet.
pub trait EditorPart: Send + Sync {
    /// One of [`EDITORS`].
    fn name(&self) -> &'static str;

    /// The editor in the program: `sb_contract::Editor::id`.
    fn id(&self) -> &'static str;

    /// Fails with a text for the client when the project doesn't have the editor, or its data isn't there yet.
    fn require(&self, project: &Project) -> ToolResult<()>;

    /// Where `undo` takes a step back. The project has the editor.
    fn history(&self, project: &Project, call: &ToolCall) -> ToolResult<HistoryId>;

    /// How `save` calls changes and files of this editor: `("text", "text file(s)")`.
    fn words(&self) -> (&'static str, &'static str);

    /// Undo a step, usually the most recent one in the active view.
    fn undo(&self, call: &ToolCall) -> ToolResult<String> {
        use super::tools::vanilla::refused;
        use sb_edit::Edit;
        call.edit(|project| {
            self.require(project)?;
            let history = self.history(project, call)?;
            // One that is being dragged isn't in the history
            project.take_back()?;
            let next = project.steps(history).undo.into_iter().next();
            let next = next.ok_or_else(|| ToolError::new(self.nothing_to_undo()))?;
            project.undo(history).map_err(refused)?;
            Ok(next.name)
        })
    }

    fn nothing_to_undo(&self) -> &'static str {
        "There is nothing to undo."
    }

    /// What `save` answers when these files are still unsaved.
    fn not_saved(&self, files: &[String]) -> String {
        let first: Vec<_> = files.iter().take(10).map(String::as_str).collect();
        format!("{} {} not saved: {}. Check the Smithbox log.", files.len(), self.words().1, first.join(", "))
    }

    /// The problems `run_checks` finds in the argument `file`, or in everything unsaved without one.
    fn check(&self, _call: &ToolCall) -> ToolResult<Checked> {
        Err(no_checks(self.name()))
    }

    /// The answer of `compare_vanilla`. The tool's description says what `file` and `item` are for each editor.
    fn compare(&self, _call: &ToolCall) -> ToolResult<Value> {
        let name = self.name();
        Err(ToolError::new(format!("Comparing {name} with the game's files isn't available here yet.")))
    }

    /// The answer of `revert_to_vanilla`, which is one step to undo. Edits are allowed.
    fn revert(&self, _call: &ToolCall) -> ToolResult<Value> {
        Err(no_revert(self.name()))
    }
}

/// What [`EditorPart::check`] looked at, and what it found.
#[derive(Debug, Clone, Default)]
pub struct Checked {
    pub files: Vec<String>,
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IssueSeverity {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone)]
pub struct Issue {
    pub severity: IssueSeverity,
    pub file: Option<String>,
    pub location: Option<String>,
    pub kind: String,
    pub message: String,
}

pub(super) fn no_checks(name: &str) -> ToolError {
    ToolError::new(format!("Smithbox has no problem checks for {name}. Use compare_vanilla to see what changed."))
}

pub(super) fn no_revert(name: &str) -> ToolError {
    let text =
        format!("Reverting {name} isn't available here yet. The user can revert it in Smithbox's {name} editor.");
    ToolError::new(text)
}

pub(super) fn part(shared: &Shared, name: &str) -> Option<Arc<dyn EditorPart>> {
    shared.services::<dyn EditorPart>().into_iter().find(|part| part.name() == name)
}

/// [`part`], or that there is none yet.
pub(super) fn require_part(shared: &Shared, name: &str) -> ToolResult<Arc<dyn EditorPart>> {
    part(shared, name).ok_or_else(|| {
        let title = EDITORS.iter().find(|(key, _)| *key == name).map_or(name, |(_, title)| title);
        ToolError::new(format!("This version of Smithbox doesn't have the part for the {title} yet."))
    })
}

/// Whether the project has the editor, with its data.
pub(super) fn is_ready(project: &Project, name: &str) -> bool {
    part(&project.shared, name).is_some_and(|part| part.require(project).is_ok())
}

/// The names of the editor's unsaved files, as the prompt before closing lists them.
pub(super) fn unsaved(project: &Project, part: &dyn EditorPart) -> Vec<String> {
    let editor = project.shared.editor(part.id());
    editor.map_or_else(Vec::new, |editor| editor.unsaved(project).into_iter().map(|file| file.name).collect())
}

/// The editor of the argument, in any case. `params` is also called `param`, and so on.
pub(super) fn named(given: &str, names: &[&'static str]) -> Option<&'static str> {
    let given = given.trim().to_lowercase();
    names.iter().copied().find(|name| given == *name || name.strip_suffix('s') == Some(&given))
}

/// The editor of the argument of `undo` and `save`, which know more names than the others.
pub(super) fn any_named(given: &str, or_all: bool) -> ToolResult<&'static str> {
    let names = EDITORS.map(|(name, _)| name);
    let key = given.trim().to_lowercase();
    let other = match key.as_str() {
        "graphics" => Some("gparams"),
        "tae" => Some("timeacts"),
        "events" => Some("emevd"),
        "behaviour" | "behaviours" => Some("behaviors"),
        "effect" | "effects" | "sfx" => Some("fx"),
        "all" if or_all => Some("all"),
        _ => None,
    };
    other.or_else(|| named(given, &names)).ok_or_else(|| {
        let names = names.join(", ");
        ToolError::new(format!("Unknown editor '{given}'. Use one of: {names}{}.", if or_all { ", all" } else { "" }))
    })
}
