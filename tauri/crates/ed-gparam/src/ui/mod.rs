//! The views with their lists of files, groups, fields and values. Package `script-gparam-ui`
//! (tauri/docs/packages/script-gparam-ui.md).
//!
//! [`GparamViews`] is a part of the project, there as long as the editor is loaded. Each view has its own history,
//! `HistoryId { editor: "gparam", view }`, as in C#.

mod commands;
mod file_checks;
mod lists;
mod panels;
mod provider;
pub(crate) mod values;
mod views;

use std::sync::Arc;

use sb_contract::{HistoryId, Project, Registry};
use sb_settings::Localization;

pub use commands::*;
pub use panels::*;
pub(crate) use views::is_listed;
pub use views::{GparamView, GparamViews, Search, Searched, Shown};

pub(crate) const EDITOR: &str = "gparam";

pub fn register(r: &mut Registry) {
    commands::register(r);
    file_checks::register(r);
    panels::register(r);
    r.list("gparam/files", Arc::new(lists::FileList));
    r.list("gparam/groups", Arc::new(lists::GroupList));
    r.list("gparam/fields", Arc::new(lists::FieldList));
    r.list("gparam/values", Arc::new(lists::ValueList));
    r.provider("gparam/value", Arc::new(provider::ValueProvider));
}

/// Every view has a history of its own.
pub(crate) fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

/// A text in the user's language.
fn text(project: &Project, key: &str) -> String {
    project.shared.get::<Localization>().get(key).to_owned()
}
