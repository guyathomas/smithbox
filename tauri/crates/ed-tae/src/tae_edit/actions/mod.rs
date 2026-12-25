//! The edits of time acts. An action is made from what is there, and gives `None` or an error when there is nothing to do.
//!
//! They hold ids. What an action takes out stays with its source ([`TimeActBanks`]), where another view's history can still
//! change it, as in C#, where the actions hold the objects.
//!
//! An undo or a redo goes to what it changed when that is of one time act, so that it is in view. The first time, an edit
//! leaves the view where it is, and something new is only selected when the view shows what it belongs to
//! (`TimeActHistory.GoTo`).

mod animations;
mod entries;
mod events;
mod lists;
mod properties;
mod revert;

use std::collections::BTreeSet;

use sb_contract::{ChangedIds, Changes, Description, DocId, Project, Result, Reveal};

pub use animations::{AddAnimations, AnimationPlace, DeleteAnimations};
pub use entries::{AddTimeAct, DeleteTimeAct, ImportAnimationFile, RenameTimeAct, ReplaceTimeAct};
pub use events::{EditEvents, EventChange, EventEdit, EventValues};
pub use lists::{AddEvents, DeleteEvents, GroupEvents, NewEvent};
pub(super) use properties::parse_bool;
pub use properties::{
    AnimationChange, AnimationField, AnimationValue, EditAnimations, EditTimeAct, TimeActField, TimeActValue,
};
pub use revert::{
    removed_animations, restore_removed, revert_events, revertible_events, ReorderAnimations, RevertAnimation,
    RevertTimeAct,
};

use super::place::Common;
use super::views::shows;
use super::words;
use crate::tae_data::{TimeActBanks, EDITOR};

/// What an action changed: `ids`, in the time acts and animations of `places`.
fn changed(project: &Project, places: impl IntoIterator<Item = u32>, ids: Vec<u32>) -> Result<Changes> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let docs: BTreeSet<DocId> = places.into_iter().filter_map(|uid| banks.doc_of(uid)).collect();
    Ok(Changes { docs: docs.into_iter().collect(), ids: ChangedIds::These(ids), reveal: None })
}

/// Goes to what was changed. For an undo.
fn revealing(changes: Changes, view: u32, objects: Vec<u32>) -> Changes {
    Changes { reveal: Some(Reveal { editor: EDITOR, view, objects }), ..changes }
}

/// Goes to what was changed when it is a redo. The first time it says so only when the view shows it already.
fn revealing_again(project: &Project, changes: Changes, view: u32, objects: Vec<u32>, redo: bool) -> Changes {
    match redo || shows(project, view, &objects) {
        true => revealing(changes, view, objects),
        false => changes,
    }
}

/// Selects what is new. The first time only when the view shows what it belongs to.
fn revealing_new(
    project: &Project,
    changes: Changes,
    view: u32,
    parent: u32,
    objects: Vec<u32>,
    redo: bool,
) -> Changes {
    match redo || shows(project, view, &[parent]) {
        true => revealing(changes, view, objects),
        false => changes,
    }
}

/// What the history calls a change, with the place that these objects share in the details.
pub(crate) fn described(project: &Project, name: String, objects: impl IntoIterator<Item = u32>) -> Description {
    let banks = project.parts.get::<TimeActBanks>().ok();
    let place = banks.and_then(|banks| Some((banks, Common::of(banks, objects)?)));
    let several = || words(project, "TAE_HistoryTool_Several", &[]);
    Description { name, details: place.map(|(banks, place)| place.text(banks).unwrap_or_else(several)) }
}

/// What the history calls several edits that make one step: by the first, and how many more there are.
fn compound(project: &Project, first: String, count: usize) -> String {
    match count {
        0 | 1 => first,
        _ => words(project, "TAE_History_Compound", &[&first, &(count - 1)]),
    }
}
