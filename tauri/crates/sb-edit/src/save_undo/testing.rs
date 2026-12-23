//! For the tests of actions, in every crate that has some.

use std::collections::{BTreeSet, HashSet};
use std::fmt::Debug;

use sb_contract::{Action, ChangedIds, Changes, DocId, HistoryId, Project};

use super::history::Edit;

/// What an action said each time it ran, to check the ids and selections in it.
#[derive(Debug)]
pub struct Reports {
    pub applied: Changes,
    pub undone: Changes,
    pub redone: Changes,
}

/// Does an action, undoes it and redoes it, twice, and checks what every action must do:
///
/// - undo gives back exactly what was there, redo exactly what the action made. `snapshot` says what counts: the bytes of
///   the documents as they would be saved, their ids in order, and the selection if the action moves it;
/// - the documents that it names are open, and are unsaved after it and as before after the undo;
/// - redo changes the same objects and selects the same.
///
/// The project is left with the action done, as the last step of the history.
///
/// # Panics
/// When one of these isn't so.
pub fn assert_undo<S: PartialEq + Debug>(
    project: &mut Project,
    history: HistoryId,
    action: Box<dyn Action>,
    snapshot: impl Fn(&Project) -> S,
) -> Reports {
    project.take_back().expect("a live value can be taken back");
    let before = snapshot(project);
    let unsaved_before = all_unsaved(project);

    let applied = project.execute(history, action).expect("the action works");
    let after = snapshot(project);
    assert!(before != after, "the action changed nothing that the snapshot has: {before:?}");
    assert!(!applied.docs.is_empty(), "the action doesn't name the documents it touched");
    for doc in &applied.docs {
        assert!(project.documents().is_open(*doc), "the action names {doc:?}, which isn't open");
        assert!(project.documents().is_unsaved(*doc), "{doc:?} isn't unsaved after the action");
    }

    let mut last = None;
    for round in ["first", "second"] {
        let undone = project.undo(history).expect("undo works").expect("the action is a step");
        assert_eq!(snapshot(project), before, "after the {round} undo");
        assert_eq!(all_unsaved(project), unsaved_before, "unsaved documents after the {round} undo");
        let redone = project.redo(history).expect("redo works").expect("the action is a step");
        assert_eq!(snapshot(project), after, "after the {round} redo");
        assert_eq!(ids(&redone), ids(&applied), "redo must bring the same objects");
        assert_eq!(redone.reveal, applied.reveal, "redo must select the same objects");
        last = Some((undone, redone));
    }
    let (undone, redone) = last.expect("two rounds");
    Reports { applied, undone, redone }
}

fn all_unsaved(project: &Project) -> BTreeSet<DocId> {
    let documents = project.documents();
    documents.ids().filter(|doc| documents.is_unsaved(*doc)).collect()
}

fn ids(changes: &Changes) -> Option<HashSet<u32>> {
    match &changes.ids {
        ChangedIds::All => None,
        ChangedIds::These(ids) => Some(ids.iter().copied().collect()),
    }
}
