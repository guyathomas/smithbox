//! The tools of the Behavior Editor (`Havok Editor/Tools` in C#): search and check many files, the bookmarks, what a file changes
//! against the game's, templates, and edits of many objects at once. Package `havok-behavior-tools`.
//!
//! What a tool found last is in the view, in [`ToolState`]. The tools for the `.bhv` files of Armored Core VI are in `bhv_ui`.

mod assign;
mod bookmarks;
mod changes;
mod fields;
mod find;
mod mass_edit;
mod scans;
mod show;
mod templates;

use sb_contract::{HistoryId, Registry};

pub(crate) use show::{show_object, show_target};

use crate::bank::BEHAVIOR;
use crate::behavior_core::KeptTarget;
use crate::behavior_ops::BehaviorTemplate;
use crate::editor_ui::ShowHavok;

pub fn register(r: &mut Registry) {
    scans::register(r);
    bookmarks::register(r);
    changes::register(r);
    templates::register(r);
    find::register(r);
    assign::register(r);
    mass_edit::register(r);
}

/// What the tools keep for a view. It stays when the view shows another file.
#[derive(Debug, Default)]
pub(crate) struct ToolState {
    pub merge: crate::behavior_ops::merge::Work,
    /// What to show once the file that is asked for is read.
    pub target: Option<(ShowHavok, KeptTarget)>,
    scans: scans::Scans,
    templates: std::sync::Arc<[BehaviorTemplate]>,
    assign: find::Work<assign::Plan>,
    mass_edit: find::Work<mass_edit::Plan>,
}

fn history(view: u32) -> HistoryId {
    HistoryId { editor: BEHAVIOR, view }
}
