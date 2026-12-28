//! The lists of the Time Act Editor and what their menus do. Package `script-tae-ui-lists`.
//!
//! The selection is in [`TimeActViews`](crate::tae_edit::TimeActViews). What a list is filtered by is in its arguments.

pub(crate) mod animations;
pub(crate) mod files;
mod graph;
mod lists;
mod panels;
mod props;

use sb_contract::{Project, Registry};

use crate::tae_edit::{info, words};

pub use animations::Clipboard;
pub use files::{AskedImport, AskedTimeActImport, Exported};
pub use graph::{CopiedEvents, TimeActGraph, TrackChange};
pub use panels::TimeActPanels;
pub use props::{PropertyLinks, TimeActProperties, VanillaMark, ANIMATION, EVENT, TIME_ACT};

pub fn register(r: &mut Registry) {
    animations::register(r);
    files::register(r);
    graph::register(r);
    lists::register(r);
    panels::register(r);
    props::register(r);
}

/// What was copied doesn't outlive the time acts.
pub(crate) fn forget(project: &mut Project) {
    project.parts.remove::<Clipboard>();
    project.parts.remove::<CopiedEvents>();
}
