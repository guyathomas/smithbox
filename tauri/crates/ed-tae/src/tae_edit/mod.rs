//! The edits of time acts, the views with their selection, and the search. Package `script-tae-edit`.
//!
//! [`TimeActViews`] is a part of the project, there as long as its time acts are loaded. Every edit is one of the
//! [`actions`] and goes into the history of the view it was made in. Actions name what they change by id, and show it in
//! that view or in the one that has the source open.
//!
//! What the page asks for by itself, such as a new event in the graph, a pasted animation or an imported file, comes with
//! the packages for its windows. They have their actions here.

pub mod actions;
mod commands;
mod filter;
mod finds;
mod links;
pub mod mass_edit;
mod names;
mod navigate;
pub mod numbers;
mod place;
mod query;
mod save_fixes;
mod time_map;
mod tracks;
mod views;

use std::sync::Arc;

use sb_contract::{HistoryId, Project, Registry};
use sb_core::reference_helpers::Resolver;
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub(crate) use commands::run;
pub use commands::{TimeActViewInfo, TimeActViewState};
pub use filter::EventFilter;
pub use finds::{search, show, Find, FindScope, Finder, FoundMatch, Located, Shown, TimeActFinds, MOST_RESULTS};
pub use names::{event_label, event_name, same_value, value_text};
pub(crate) use navigate::navigate;
pub use navigate::read;
pub use query::{Comparison, SearchQuery};
pub use save_fixes::{OfSave, SaveProblems};
pub use time_map::TimeMap;
pub use tracks::Tracks;
pub(crate) use views::reveal;
pub use views::{PropertyFilter, TimeActView, TimeActViews};

use crate::tae_data::EDITOR;

pub fn register(r: &mut Registry) {
    commands::register(r);
    r.service::<dyn Resolver>(Arc::new(links::AnimationResolver));
}

/// Each view has its own history, which stays when it shows another source.
pub fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

pub(crate) fn words(project: &Project, key: &str, arguments: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, arguments)
}

pub(crate) fn info(project: &Project, key: &str, arguments: &[&dyn Argument]) {
    tracing::info!("{}", words(project, key, arguments));
}
