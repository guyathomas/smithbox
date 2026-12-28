//! The Lua Editor: the AI scripts of a game in their binders (`*.luabnd`), as text. Package `script-lua-editor`
//! (tauri/docs/packages/script-lua-editor.md).
//!
//! [`LuaBank`] and [`LuaView`] are parts of the project, there as long as the binders are listed. A binder is a document; what
//! can be undone is changed by the actions of `actions`. A script is made into text when it is needed for the first time, by a
//! task and without a lock, because that can take seconds.

mod actions;
mod containers;
mod files;
mod hover;
mod library;
mod loading;
mod outline;
mod revision;
mod saving;
mod script;
mod search;
mod structs;
mod suggest;
mod view;

use std::sync::Arc;

use sb_contract::{AppError, HistoryId, Project, Registry};
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use actions::set_text;
pub use containers::{
    BinderKind, Container, Contents, Goals, LuaBank, LuaText, Origin, Script, ScriptContent, Template,
};
pub use files::Unfold;
pub use hover::HoverLua;
pub(crate) use library::read_library;
pub use library::{Library, LibraryFunction};
pub use loading::{load, open, read_text, unload, LuaEditor};
pub use outline::{Outline, OutlineDefinition, OutlineReference, OutlineUse};
pub use saving::pending_files;
pub use script::{syntax_message, Applied, AppliedState, ApplyScript, Problem, ScriptText};
pub use search::{RunSearch, SearchState};
pub use structs::{DeleteScript, DeleteState, NewKind, NewOf, NewScript, PlanState};
pub use suggest::{LuaSuggestion, SuggestionKind};
pub use view::{LuaView, Search, ShownContainer, ShownScript, ViewPanel};

/// The editor's id, also for the keys of its documents.
const EDITOR: &str = "lua";
/// There is one view, as in C#, and one history for all scripts.
const VIEW: u32 = 0;
const HISTORY: HistoryId = HistoryId { editor: EDITOR, view: VIEW };

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(LuaEditor));
    loading::register(r);
    library::register(r);
    view::register(r);
    files::register(r);
    script::register(r);
    hover::register(r);
    suggest::register(r);
    structs::register(r);
    search::register(r);
    outline::register(r);
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

/// A text in the user's language.
fn text(project: &Project, key: &str, arguments: &[&dyn Argument]) -> String {
    words(project).format(key, arguments)
}

fn text_of(words: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        words.format(key, &arguments)
    })
}

/// The same error under a message for the user. What it said before is in the details.
fn explained(message: String, error: AppError) -> AppError {
    let details = match error.details {
        Some(details) => format!("{}\n{details}", error.message),
        None => error.message,
    };
    AppError { code: error.code, message, details: Some(details) }
}
