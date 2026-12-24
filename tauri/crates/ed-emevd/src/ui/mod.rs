//! The views with their lists of files and events, the script of an event as blocks, and what its values refer to. Package
//! `script-emevd-ui` (tauri/docs/packages/script-emevd-ui.md).
//!
//! [`EmevdViews`] is a part of the project, there as long as the event files are loaded. Each view has its own history,
//! `HistoryId { editor: "emevd", view }`, as in C#.

mod details;
mod lists;
mod picker;
mod roles;
mod script_view;
mod selection;
mod views;

use std::sync::Arc;

use sb_contract::{HistoryId, Project, Registry};
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

pub use details::*;
pub use picker::*;
pub(crate) use roles::Roles;
pub use roles::{describe, link_of, map_of, RoleLink};
pub(crate) use script_view::event_label;
pub use script_view::*;
pub use selection::*;
pub use views::*;

const EDITOR: &str = "emevd";

pub fn register(r: &mut Registry) {
    views::register(r);
    lists::register(r);
    script_view::register(r);
    details::register(r);
    picker::register(r);
    selection::register(r);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEmevdView")]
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
