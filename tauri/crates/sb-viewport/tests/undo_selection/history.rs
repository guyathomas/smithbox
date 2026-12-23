//! Every rule of the undo history of the editors with a viewport, and the test that shows it for `sb-edit`. Those without
//! a file name are in this folder; `save_undo.rs` is that of `sb-edit`.
//!
//! | C# | Test |
//! |---|---|
//! | `ExecuteAction`, `UndoAction`, `RedoAction`, `GetUndoActions`, `GetRedoActions`, `CanUndo`, `CanRedo` | `undo::the_same_history_after_every_step` |
//! | `PeekUndoAction`, `PeekRedoAction`: the first of `steps` | the same |
//! | `UndoAllAction`, `UndoTo`, `RedoTo`, `Clear` | the same |
//! | `ExecuteAppliedAction`, also while edits are refused | the same, and `save_undo.rs: push_done_records_without_running` |
//! | `EditLockReason`, `IsEditLocked` | the same, and `save_undo.rs: a_refused_edit_leaves_the_history_as_it_was` |
//! | `RecordScope`, `RemoveActionsTouching`, `CountActionsTouching`, `KeepOnlyActionsTouching` | the same |
//! | `TakeHistory`, `RestoreHistory` | the same |
//! | `ViewportActionHistory.Count` | `save_undo.rs: take_and_restore` |
//! | `Version` | `every_change_of_the_history_is_announced` |
//! | `ActionPerformed`, `AddEventHandler`, `SetPostExecutionAction` | `a_compound_is_one_event_with_all_its_objects` |
//! | `LastPerformed` | `only_the_named_documents_are_unsaved` |
//! | `ViewportCompoundAction`: missing actions, scopes, `Children`, `Label` | `undo::the_same_history_after_every_step` |
//! | the order of undo, which C# has the wrong way round | `quirks::an_action_that_changes_what_an_earlier_one_did` |
//! | one without actions, and one that fails | `quirks::a_compound_without_actions`, `quirks::a_compound_that_fails` |
//!
//! | `UndoStackTests.cs` | Test |
//! |---|---|
//! | `ExecuteUndoRedo_RunTheGivenDelegates` | `save_undo.rs: execute_undo_and_redo` |
//! | `Execute_ClearsRedo` | `save_undo.rs: an_edit_clears_redo` |
//! | `ActionPerformed_IsRaisedBeforeTheActionMovesStack`, `AfterChange_RunsOnceTheActionHasMoved` | `sb-contract` sends events when the command is over, so there is no order to keep |
//! | `EventHandlers_AreOnlyToldOfRealEvents` | `Changes` say what changed: `save_undo.rs: an_event_of_every_change_with_the_version_of_its_documents` |
//! | `Refused_LeavesTheHistoryAsItWas` | `save_undo.rs: a_refused_edit_leaves_the_history_as_it_was` |
//! | `UndoAll_StopsAtTheFirstRefusedStep`, `UndoTo_StopsAtARefusedStep` | `save_undo.rs: undo_to_stops_at_a_step_that_fails` |
//! | `UndoTo_UndoesTheTargetAndEverythingAfter`, `RedoTo_RedoesUpToAndIncludingTheTarget` | `save_undo.rs: undo_to_and_redo_to_include_the_target` |
//! | `UndoTo_IgnoresAStepNotInTheHistory` | `save_undo.rs: undo_to_ignores_a_step_that_isnt_there` |
//! | `PushDone_RecordsWithoutRunning_AndClearsRedo` | `save_undo.rs: push_done_records_without_running` |
//! | `Retain_KeepsOrderInBothStacks`, `KeepOnlyActionsTouching_KeepsJustThatScope` | `save_undo.rs: keep_only_keeps_the_order_in_both_stacks` |
//! | `TakeAndRestore_RoundTrip` | `save_undo.rs: take_and_restore` |
//! | `Version_GoesUpOnEveryChange` | `every_change_of_the_history_is_announced` |
//! | `Execute_RecordsTheScopesTheActionReports`, `RemoveActionsTouching_DropsThatScopeAndUnscopedSteps` | `save_undo.rs: dropping_a_document_takes_its_steps_and_those_that_name_none` |

use sb_contract::event::ViewChange;
use sb_contract::*;
use sb_edit::*;
use sb_viewport::viewport_compound;

use crate::maps::*;

fn set(name: &str, sets: &[(usize, i32)]) -> Option<Box<dyn Action>> {
    Some(Box::new(SetValues { selects: true, ..SetValues::new(name, sets) }))
}

/// The documents and objects that the events name, and how often the selection moved.
fn read_events(project: &mut Project) -> (Vec<(Vec<DocId>, ChangedIds)>, usize) {
    let events = project.take_events();
    let selections = events.iter().filter(|e| matches!(e, Event::ViewChanged(v) if v.change == ViewChange::Selection));
    let selections = selections.count();
    let changed = events.into_iter().filter_map(|event| match event {
        Event::DocChanged(changed) => Some((changed.docs, changed.ids)),
        _ => None,
    });
    (changed.collect(), selections)
}

fn selected(project: &mut Project) -> Vec<u32> {
    maps(project).selection.iter().collect()
}

/// C# has two ways to say what to draw anew: an event for the lists, and a function that a compound runs after it. Here
/// the renderer, the lists and the property view all read the ids of one event.
#[test]
fn a_compound_is_one_event_with_all_its_objects() {
    with_maps(|project| {
        let docs = maps(project).docs.clone();
        let _ = maps(project).selection.set([8, 3]);
        let move_two = [set("a", &[(0, 1), (4, 1)]), None, set("b", &[(1, 1), (0, 2)])];
        let action = viewport_compound(project, None, move_two).unwrap();
        project.execute(HISTORY, action).unwrap();
        let all = vec![(docs[..2].to_vec(), ChangedIds::These(vec![0, 4, 1]))];
        assert_eq!(read_events(project), (all.clone(), 1));
        assert_eq!(selected(project), [0, 4, 1], "what all of them changed");

        project.undo(HISTORY).unwrap();
        let all_undone = vec![(docs[..2].to_vec(), ChangedIds::These(vec![1, 0, 4]))];
        assert_eq!(read_events(project), (all_undone, 1), "the last action first");
        assert_eq!(selected(project), [8, 3], "in the order it was selected");
        project.redo(HISTORY).unwrap();
        assert_eq!(read_events(project), (all, 1));
        assert_eq!(selected(project), [0, 4, 1]);
    });
}

#[test]
fn a_label_names_the_step_with_its_details() {
    with_maps(|project| {
        let label = Description { name: "Mass edit".to_owned(), details: Some("id 1: hp = 2".to_owned()) };
        let action = viewport_compound(project, Some(label.clone()), [set("a", &[(0, 1)])]).unwrap();
        project.execute(HISTORY, action).unwrap();
        let step = project.steps(HISTORY).undo.remove(0);
        assert_eq!((step.name, step.details), (label.name, label.details));
    });
}

/// C# asks `LastPerformed` whether an edit was of a variant file, and doesn't mark the model unsaved then.
#[test]
fn only_the_named_documents_are_unsaved() {
    with_maps(|project| {
        let docs = maps(project).docs.clone();
        let actions = [set("a", &[(4, 1)]), set("b", &[(5, 1)])];
        let action = viewport_compound(project, None, actions).unwrap();
        project.execute(HISTORY, action).unwrap();
        let unsaved =
            |project: &Project| docs.iter().map(|doc| project.documents().is_unsaved(*doc)).collect::<Vec<_>>();
        assert_eq!(unsaved(project), [false, true, false]);
        project.undo(HISTORY).unwrap();
        assert_eq!(unsaved(project), [false; 3]);
    });
}

#[test]
fn every_change_of_the_history_is_announced() {
    with_maps(|project| {
        let doc = maps(project).docs[0];
        let mut version = project.steps(HISTORY).version;
        let mut tells = |project: &mut Project, what: &str| {
            assert!(is_announced(project, version), "{what}");
            version = project.steps(HISTORY).version;
        };
        for object in [0, 4] {
            project.execute(HISTORY, set("a", &[(object, 1)]).unwrap()).unwrap();
            tells(project, "execute");
        }
        project.undo(HISTORY).unwrap();
        tells(project, "undo");
        project.redo(HISTORY).unwrap();
        tells(project, "redo");
        project.keep_only(HISTORY, &[doc]).unwrap();
        tells(project, "keep_only");
        let taken = project.take(HISTORY).unwrap();
        tells(project, "take");
        project.restore(HISTORY, taken).unwrap();
        tells(project, "restore");
        assert_eq!(project.drop_touching(doc), Ok(1));
        tells(project, "drop_touching");
        project.execute(HISTORY, set("a", &[(1, 5)]).unwrap()).unwrap();
        tells(project, "execute");
        project.forget(HISTORY).unwrap();
        tells(project, "forget");
    });
}

/// An action between two that doesn't know its object any more: nothing of the undo stays done.
#[test]
fn an_undo_that_fails_stays_a_step() {
    struct Lost;
    impl Action for Lost {
        fn apply(&mut self, _: &mut Project, _: bool) -> Result<Changes> {
            Ok(Changes::default())
        }
        fn undo(&mut self, _: &mut Project) -> Result<Changes> {
            Err(AppError::not_found("gone"))
        }
        fn describe(&self) -> Description {
            Description::new("lost")
        }
    }
    with_maps(|project| {
        let actions = [set("a", &[(0, 1)]), Some(Box::new(Lost) as Box<dyn Action>), set("b", &[(1, 2)])];
        let action = viewport_compound(project, None, actions).unwrap();
        project.execute(HISTORY, action).unwrap();
        assert_eq!(project.undo(HISTORY).unwrap_err().message, "gone");
        assert_eq!(
            (maps(project).values[..2].to_vec(), names(project)),
            (vec![1, 2], [vec!["a (done) (+2 more)".to_owned()], vec![]])
        );
    });
}
