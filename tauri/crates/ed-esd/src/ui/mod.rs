//! The views with their lists of files and machines, the states of a machine as blocks, what is selected in them, and all
//! edits of the page. Package `script-esd-ui` (tauri/docs/packages/script-esd-ui.md).
//!
//! [`EsdViews`] is a part of the project, there as long as the ESD files are loaded. Each view has its own history,
//! `HistoryId { editor: "esd", view }`, as in C#.

mod chips;
mod details;
mod edits;
mod files;
mod lists;
mod place;
mod roles;
mod states;
mod views;

use std::sync::Arc;

use sb_contract::{Project, Registry};
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

pub use chips::*;
pub use details::*;
pub use edits::*;
pub use files::*;
pub(crate) use place::locate;
pub use roles::*;
pub use states::*;
pub use views::*;

const EDITOR: &str = "esd";

pub fn register(r: &mut Registry) {
    views::register(r);
    lists::register(r);
    states::register(r);
    details::register(r);
    edits::register(r);
    files::register(r);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEsdView")]
pub struct OfView {
    pub view: u32,
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}
