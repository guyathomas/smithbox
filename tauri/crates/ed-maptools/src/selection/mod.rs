//! Ways to select objects, the groups that the user makes of them, and small things to do with a selection. Package
//! `maptools-actions-selection` (tauri/docs/packages/maptools-actions-selection.md).

mod contents;
mod grid;
mod groups;
mod names;
mod select;

pub use grid::{snap_position, snap_rotation};
pub use groups::{GroupInfo, GroupsState};
pub use select::{About, Like, Partner};

use sb_contract::{AppError, Project, Registry};
use sb_settings::Localization;

pub fn register(r: &mut Registry) {
    contents::register(r);
    select::register(r);
    groups::register(r);
    grid::register(r);
    names::register(r);
}

fn refused(project: &Project, key: &str) -> AppError {
    AppError::refused(project.shared.get::<Localization>().get(key).to_owned())
}
