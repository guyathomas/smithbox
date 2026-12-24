//! The views with their lists of containers, files and entries, and what is done with the selected entries. Package
//! `script-text-ui` (tauri/docs/packages/script-text-ui.md).
//!
//! [`TextViews`] is a part of the project, there as long as the texts are loaded. Each view has its own history,
//! `HistoryId { editor: "text", view }`, as in C#.

mod clipboard;
mod creator;
mod listing;
mod lists;
mod panels;
mod selection;
mod views;

use std::sync::Arc;

use sb_contract::{Action, Changes, DocId, HistoryId, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use crate::text_core::FmgDoc;

pub use clipboard::*;
pub use creator::*;
pub use lists::*;
pub use panels::*;
pub use selection::*;
pub use views::{TextSearch, TextSearched, TextView, TextViews};

const EDITOR: &str = "text";

pub fn register(r: &mut Registry) {
    views::register(r);
    lists::register(r);
    panels::register(r);
    selection::register(r);
    clipboard::register(r);
    creator::register(r);
    r.list("text/view-entries", Arc::new(listing::EntryList));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfTextView")]
pub struct OfView {
    pub view: u32,
}

/// Every view has a history of its own.
fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

/// Runs an action in the history of the view. Null when there is nothing to do.
fn execute<A: Action + 'static>(project: &mut Project, view: u32, action: Option<A>) -> Result<Option<Changes>> {
    action.map(|action| project.execute(history(view), Box::new(action))).transpose()
}

/// Looks for the first ID behind `after` that none of these FMGs has and `is_claimed` doesn't know.
fn next_free(fmgs: &[&FmgDoc], after: i32, is_claimed: impl Fn(DocId, i32) -> bool) -> Option<i32> {
    let is_free = |id: &i32| !fmgs.iter().any(|fmg| fmg.has_id(*id) || is_claimed(fmg.id, *id));
    after.checked_add(1).and_then(|next| (next..=i32::MAX).find(is_free))
}
