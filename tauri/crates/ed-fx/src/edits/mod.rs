//! The edits of effects, what they use and what uses them, and what the user keeps with the project about them. Package
//! `visual-fx-edits`.
//!
//! Every edit is one [`FxStep`] in the history of a view, made of [`FxChange`]s that take each other back. An edit of a value
//! keeps the item as it was ([`edit_values`](values)), and one of the tree the whole effect, whose clones share what didn't
//! change. The items keep their ids through both, so what is selected stays.

mod clipboard;
mod commands;
mod favorites;
mod lookups;
mod nodes;
mod notes;
mod project_check;
mod references;
mod step;
mod templates;
mod tree;
mod values;

use sb_contract::{Project, Registry};
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use std::sync::Arc;

pub use clipboard::{copy, Copied, Copy, FxClipboard};
pub use favorites::FxFavorites;
pub use lookups::{
    param_uses, resources, scan, started_by, starts, using_resource, ActionChoice, ActionTemplates, Example, FxLookups,
    ParamUse,
};
pub(crate) use nodes::{effect_name, inline_refusal, PROXY_ACTION};
pub(crate) use notes::{after_save, known_notes};
pub use notes::{notes, set_note, FxNotes};
pub use project_check::{check_project, is_changed, Problem, ProjectCheck};
pub use references::{scan as scan_references, ExternalUse, FxReferences, ReferenceScan};
pub use step::{history, restructure, FxChange, FxStep, ItemValues};
pub use templates::{build_starters, Template};
pub use tree::{
    edit_tree, exits_into, node_infos, proxy_info, slots, NodeInfo, ProxyInfo, Slot, SlotChoice, TreeEdit, TreeEdited,
};
pub(crate) use values::{edit_values, plain, Target};
pub use values::{CurveData, CurveFunction, CurveKey, ExitEdit, ModifierEdit, NewValue};

pub fn register(r: &mut Registry) {
    commands::register(r);
}

/// The texts in the user's language.
pub(crate) fn text_of(project: &Project) -> Text {
    let shared = project.shared.clone();
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        shared.get::<Localization>().format(key, &arguments)
    })
}
