//! The rules of tauri/docs/architecture/backend.md §5. Saving is in `saving.rs`.

mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use common::*;
use parking_lot::Mutex;
use sb_contract::event::{Cause, ViewChange};
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::*;

#[test]
fn bindings_are_up_to_date() {
    assert_bindings("sb-edit/save_undo", sb_edit::save_undo::register);
}

fn project() -> (Project, DocId, DocId) {
    let mut project = Project::new(ProjectId(1), Shared::default());
    let a = open(&mut project, "a", &[1, 2]);
    let b = open(&mut project, "b", &[10]);
    (project, a, b)
}

fn run(project: &mut Project, name: &str, docs: &[DocId]) {
    let value = values(project, docs[0])[0] + 1;
    project.execute(MAIN, set(name, docs, value)).unwrap();
}

fn unsaved(project: &Project, doc: DocId) -> bool {
    project.documents().is_unsaved(doc)
}

fn step_id(project: &Project, name: &str) -> StepId {
    let steps = project.steps(MAIN);
    steps.undo.into_iter().chain(steps.redo).find(|step| step.name == name).unwrap().id
}

fn stacks(undo: &[&str], redo: &[&str]) -> (Vec<String>, Vec<String>) {
    let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    (owned(undo), owned(redo))
}

fn doc_events(events: &[Event]) -> Vec<(Cause, u32, Vec<DocId>)> {
    let changed = events.iter().filter_map(|event| match event {
        Event::DocChanged(changed) => Some((changed.cause, changed.version, changed.docs.clone())),
        _ => None,
    });
    changed.collect()
}

// UndoStackTests.cs

#[test]
fn execute_undo_and_redo() {
    let (mut project, a, _) = project();
    project.execute(MAIN, set("a", &[a], 5)).unwrap();
    assert_eq!(values(&project, a), [5, 2]);
    project.undo(MAIN).unwrap().unwrap();
    assert_eq!(values(&project, a), [1, 2]);
    project.redo(MAIN).unwrap().unwrap();
    assert_eq!(values(&project, a), [5, 2]);
    assert_eq!(names(&project, MAIN), stacks(&["a"], &[]));
}

#[test]
fn nothing_to_undo_or_redo() {
    let (mut project, _, _) = project();
    assert_eq!(project.undo(MAIN), Ok(None));
    assert_eq!(project.redo(MAIN), Ok(None));
    assert_eq!(project.take_events(), []);
}

#[test]
fn an_edit_clears_redo() {
    let (mut project, a, _) = project();
    run(&mut project, "a", &[a]);
    project.undo(MAIN).unwrap();
    run(&mut project, "b", &[a]);
    assert_eq!(names(&project, MAIN), stacks(&["b"], &[]));
}

#[test]
fn a_refused_edit_leaves_the_history_as_it_was() {
    let world = World::new();
    let a = world.open("a", &[1]);
    world.edit(|project| {
        run(project, "a", &[a]);
        let version = project.version();
        data(project).paused = Some("loading".to_owned());
        for refused in [
            project.execute(MAIN, set("b", &[a], 9)).unwrap_err(),
            project.undo(MAIN).unwrap_err(),
            project.live(MAIN, set("b", &[a], 9)).unwrap_err(),
            project.group(MAIN, Description::new("b"), |_| Ok(())).unwrap_err(),
        ] {
            assert_eq!(refused, AppError::refused("loading"));
        }
        assert_eq!((project.version(), values(project, a)), (version, vec![2]));
        assert_eq!(names(project, MAIN), stacks(&["a"], &[]));
        assert_eq!(project.steps(MAIN).refused.as_deref(), Some("loading"));
        Ok(())
    });
}

#[test]
fn undo_to_and_redo_to_include_the_target() {
    let (mut project, a, b) = project();
    for (name, doc) in [("a", a), ("b", b), ("c", a)] {
        run(&mut project, name, &[doc]);
    }
    project.take_events();
    let target = step_id(&project, "b");
    project.undo_to(MAIN, target).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&["a"], &["b", "c"]));
    let events = doc_events(&project.take_events());
    assert_eq!(events, [(Cause::Undo { history: MAIN }, project.version(), vec![a, b])], "one event for all");
    let version = project.version();
    assert_eq!((project.documents().version(a), project.documents().version(b)), (Some(version), Some(version)));

    let target = step_id(&project, "a");
    project.undo_to(MAIN, target).unwrap();
    let target = step_id(&project, "b");
    project.redo_to(MAIN, target).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&["b", "a"], &["c"]));
}

#[test]
fn undo_to_ignores_a_step_that_isnt_there() {
    let (mut project, a, _) = project();
    run(&mut project, "a", &[a]);
    let step = step_id(&project, "a");
    assert_eq!(project.undo_to(MAIN, StepId(9999)), Ok(Changes::default()));
    assert_eq!(project.undo_to(OTHER, step), Ok(Changes::default()));
    assert_eq!(project.redo_to(MAIN, step), Ok(Changes::default()));
    assert_eq!(names(&project, MAIN), stacks(&["a"], &[]));
}

#[test]
fn undo_to_stops_at_a_step_that_fails() {
    let (mut project, a, _) = project();
    run(&mut project, "a", &[a]);
    project.execute(MAIN, failing(set("b", &[a], 5), Fails::Never, Fails::Error)).unwrap();
    run(&mut project, "c", &[a]);
    project.take_events();
    let target = step_id(&project, "a");
    assert_eq!(project.undo_to(MAIN, target).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(names(&project, MAIN), stacks(&["b", "a"], &["c"]));
    assert_eq!(doc_events(&project.take_events()).len(), 1, "of the step that was undone");
}

#[test]
fn push_done_records_without_running() {
    let world = World::new();
    let a = world.open("a", &[1]);
    world.edit(|project| {
        run(project, "a", &[a]);
        project.undo(MAIN)?;
        data(project).docs.get_mut(&a).unwrap()[0].1 = 7;
        // Even when edits are paused, because the change is there
        data(project).paused = Some("loading".to_owned());
        let changes = Changes { docs: vec![a], ..Changes::default() };
        project.push_done(MAIN, set("painted", &[a], 7), changes)?;
        assert_eq!(names(project, MAIN), stacks(&["painted"], &[]));
        assert!(unsaved(project, a));
        assert_eq!(values(project, a), [7]);
        Ok(())
    });
}

#[test]
fn keep_only_keeps_the_order_in_both_stacks() {
    let (mut project, a, b) = project();
    for (name, doc) in [("a1", a), ("b1", b), ("a2", a), ("b2", b), ("a3", a)] {
        run(&mut project, name, &[doc]);
    }
    project.undo(MAIN).unwrap();
    project.keep_only(MAIN, &[a]).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&["a2", "a1"], &["a3"]));
    assert!(unsaved(&project, b), "what a dropped step did stays");
}

#[test]
fn take_and_restore() {
    let (mut project, a, _) = project();
    for name in ["a", "b", "c"] {
        run(&mut project, name, &[a]);
    }
    project.undo(MAIN).unwrap();
    let taken = project.take(MAIN).unwrap();
    assert_eq!((taken.len(), taken.docs().into_iter().collect::<Vec<_>>()), (3, vec![a]));
    assert_eq!(names(&project, MAIN), stacks(&[], &[]));
    project.restore(MAIN, taken).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&["b", "a"], &["c"]));
    project.undo(MAIN).unwrap();
    project.undo(MAIN).unwrap();
    assert_eq!((values(&project, a), unsaved(&project, a)), (vec![1, 2], false));
}

#[test]
fn restore_leaves_out_steps_of_documents_that_were_closed_or_replaced() {
    let (mut project, a, b) = project();
    let c = open(&mut project, "c", &[0]);
    for (name, docs) in [("c", &[c][..]), ("b", &[b]), ("bc", &[b, c]), ("a", &[a]), ("c2", &[c])] {
        run(&mut project, name, docs);
    }
    let taken = project.take(MAIN).unwrap();
    project.close_doc(a).unwrap();
    project.replace(&[b], |_| Ok(Replaced::AsSaved)).unwrap();
    project.restore(MAIN, taken).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&["c2", "c"], &[]));
    project.undo(MAIN).unwrap();
    project.undo(MAIN).unwrap();
    assert!(unsaved(&project, c), "what \"bc\" did is still in it");
}

#[test]
fn dropping_a_document_takes_its_steps_and_those_that_name_none() {
    struct Vague;
    impl Action for Vague {
        fn apply(&mut self, _: &mut Project, _: bool) -> Result<Changes> {
            Ok(Changes::default())
        }
        fn undo(&mut self, _: &mut Project) -> Result<Changes> {
            Ok(Changes::default())
        }
        fn describe(&self) -> Description {
            Description::new("vague")
        }
    }
    let (mut project, a, b) = project();
    run(&mut project, "a", &[a]);
    run(&mut project, "b", &[b]);
    project.execute(OTHER, Box::new(Vague)).unwrap();
    project.execute(OTHER, set("a2", &[a], 5)).unwrap();
    project.undo(OTHER).unwrap();
    assert_eq!(project.docs_in_history().into_iter().collect::<Vec<_>>(), [a, b]);
    assert_eq!(project.count_touching(a), 3);
    project.take_events();
    assert_eq!(project.drop_touching(a), Ok(3));
    assert_eq!(names(&project, MAIN), stacks(&["b"], &[]));
    assert_eq!(names(&project, OTHER), stacks(&[], &[]));
    let events = project.take_events();
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|e| matches!(e, Event::ViewChanged(v) if v.change == ViewChange::History)), "{events:?}");
}

#[test]
fn an_event_of_every_change_with_the_version_of_its_documents() {
    let world = World::new();
    let a = world.open("a", &[1]);
    world.take_events();
    world.edit(|project| project.execute(MAIN, add(a, 2)));
    let events = world.take_events();
    let version = world.read(|project| project.documents().version(a)).unwrap();
    assert_eq!(doc_events(&events), [(Cause::Edit { history: MAIN }, version, vec![a])]);
    let kinds: Vec<_> = events.iter().map(|event| serde_json::to_value(event).unwrap()["kind"].clone()).collect();
    assert_eq!(kinds, ["doc-changed", "view-changed", "files-changed"]);

    world.edit(|project| project.undo(MAIN));
    let events = world.take_events();
    assert!(matches!(&events[2], Event::FilesChanged(files) if files.unsaved.is_empty()), "{events:?}");
    world.edit(|project| project.redo(MAIN));
    world.take_events();
    world.edit(|project| project.execute(MAIN, set("again", &[a], 9)));
    assert_eq!(world.take_events().len(), 1, "it was unsaved before");
}

// Selection

#[test]
fn undo_and_redo_move_the_selection() {
    let world = World::new();
    let a = world.open("a", &[1]);
    world.edit(|project| {
        data(project).selected = vec![77];
        let reports = assert_undo(project, MAIN, add(a, 2), snapshot);
        assert_eq!(reports.undone.reveal.unwrap().objects, [77]);
        Ok(())
    });
}

#[test]
fn an_undone_step_is_shown_in_its_view() {
    let world = World::new();
    let (a, b) = (world.open("a", &[1]), world.open("b", &[1]));
    world.edit(|project| {
        project.execute(MAIN, set("one", &[a], 2))?;
        project.execute(OTHER, set("other", &[b], 2))?;
        assert!(data(project).shown.is_empty(), "the view of an edit shows it already");
        project.undo(OTHER)?;
        project.undo(MAIN)?;
        project.redo(MAIN)?;
        assert_eq!(data(project).shown, [(1, vec![b]), (0, vec![a]), (0, vec![a])]);
        assert!(project.undo(MAIN)?.is_some() && project.undo(MAIN)?.is_none());
        assert_eq!(data(project).shown.len(), 4, "nothing was undone the last time");
        Ok(())
    });
}

#[test]
#[should_panic(expected = "after the first undo")]
fn assert_undo_finds_an_undo_that_does_nothing() {
    struct NoUndo(Box<dyn Action>);
    impl Action for NoUndo {
        fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
            self.0.apply(project, redo)
        }
        fn undo(&mut self, _: &mut Project) -> Result<Changes> {
            Ok(Changes::default())
        }
        fn describe(&self) -> Description {
            self.0.describe()
        }
    }
    let (mut project, a, _) = project();
    assert_undo(&mut project, MAIN, Box::new(NoUndo(set("a", &[a], 5))), snapshot);
}

// Failures

#[test]
fn an_action_that_fails_is_no_step() {
    let (mut project, a, _) = project();
    run(&mut project, "a", &[a]);
    project.undo(MAIN).unwrap();
    project.take_events();
    let error = project.execute(MAIN, failing(set("b", &[a], 5), Fails::Error, Fails::Never)).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
    assert_eq!(names(&project, MAIN), stacks(&[], &["a"]), "redo stays");
    assert_eq!((unsaved(&project, a), project.take_events()), (false, vec![]));
}

#[test]
fn an_undo_that_fails_stays_a_step() {
    let (mut project, a, _) = project();
    let how = Arc::new(Mutex::new(Fails::Error));
    let action = Failing { inner: set("a", &[a], 5), apply: Fails::Never, undo: how.clone() };
    project.execute(MAIN, Box::new(action)).unwrap();
    assert!(project.undo(MAIN).is_err());
    assert_eq!(names(&project, MAIN), stacks(&["a"], &[]));
    *how.lock() = Fails::Never;
    project.undo(MAIN).unwrap();
    assert_eq!((values(&project, a), unsaved(&project, a)), (vec![1, 2], false));
}

#[test]
fn a_panic_leaves_the_histories_usable_and_the_document_unsaved() {
    let (mut project, a, b) = project();
    project.execute(MAIN, failing(set("a", &[a], 5), Fails::Never, Fails::Panic)).unwrap();
    project.take_events();
    assert!(catch_unwind(AssertUnwindSafe(|| project.undo(MAIN))).is_err());
    assert_eq!(names(&project, MAIN), stacks(&["a"], &[]));
    assert!(unsaved(&project, a) && !unsaved(&project, b));
    assert_eq!(doc_events(&project.take_events()).len(), 1);

    let panics = failing(set("b", &[b], 5), Fails::Panic, Fails::Never);
    assert!(catch_unwind(AssertUnwindSafe(|| project.execute(MAIN, panics))).is_err());
    assert!(unsaved(&project, b), "nobody knows what it did to the editor's documents");
    run(&mut project, "c", &[b]);
    assert_eq!(names(&project, MAIN), stacks(&["c", "a"], &[]));
}

#[test]
fn a_panic_in_a_command() {
    let world = World::new();
    let a = world.open("a", &[1]);
    let call = Call { name: "test/panic".to_owned(), project: Some(world.id), args: serde_json::json!(a) };
    assert_eq!(world.host.call(call).unwrap_err().code, ErrorCode::Internal);
    assert!(world.is_unsaved(a));
    assert!(matches!(world.take_events().last(), Some(Event::FilesChanged(files)) if files.unsaved.len() == 1));
}

#[test]
fn an_action_cant_run_edits() {
    struct Nested(DocId);
    impl Action for Nested {
        fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
            project.execute(MAIN, set("inner", &[self.0], 1))
        }
        fn undo(&mut self, _: &mut Project) -> Result<Changes> {
            Ok(Changes::default())
        }
        fn describe(&self) -> Description {
            Description::default()
        }
    }
    let (mut project, a, _) = project();
    assert_eq!(project.execute(MAIN, Box::new(Nested(a))).unwrap_err().code, ErrorCode::Internal);
    assert_eq!(values(&project, a), [1, 2]);
    run(&mut project, "after", &[a]);
}

// Compounds, groups and trials

fn compound(actions: Vec<Box<dyn Action>>) -> Compound {
    Compound::new(Description::new("compound"), actions)
}

#[test]
fn a_compound_undoes_the_last_action_first() {
    let (mut project, a, b) = project();
    let actions = vec![set("1", &[a], 5), set("2", &[a, b], 6), add(b, 3), add(b, 4)];
    let reports = assert_undo(&mut project, MAIN, Box::new(compound(actions)), snapshot);
    assert_eq!(reports.applied.docs, [a, b]);
    assert_eq!(reports.applied.reveal.unwrap().objects.len(), 2, "both that were added are selected");
}

#[test]
fn a_compound_that_fails_puts_everything_back() {
    let (mut project, a, b) = project();
    let before = snapshot(&project);
    let actions = vec![set("1", &[a], 5), add(b, 3), failing(set("2", &[a], 6), Fails::Error, Fails::Never)];
    assert!(project.execute(MAIN, Box::new(compound(actions))).is_err());
    assert_eq!((snapshot(&project), unsaved(&project, a), unsaved(&project, b)), (before, false, false));

    let actions = vec![failing(set("1", &[a], 5), Fails::Never, Fails::Error), set("2", &[a], 6), add(b, 3)];
    project.execute(MAIN, Box::new(compound(actions))).unwrap();
    let after = snapshot(&project);
    assert!(project.undo(MAIN).is_err());
    assert_eq!(snapshot(&project), after, "those that were undone are done again");
}

#[test]
fn a_compound_that_panics_puts_everything_back() {
    let (mut project, a, b) = project();
    let before = snapshot(&project);
    let actions = vec![set("1", &[a], 5), add(b, 3), failing(set("2", &[a], 6), Fails::Panic, Fails::Never)];
    let run = AssertUnwindSafe(|| project.execute(MAIN, Box::new(compound(actions))));
    assert!(catch_unwind(run).is_err());
    assert_eq!(snapshot(&project), before);
    assert_eq!(names(&project, MAIN), stacks(&[], &[]));
}

#[test]
fn a_compound_that_cant_put_something_back_says_so() {
    let (mut project, a, b) = project();
    let actions = vec![
        failing(set("1", &[a], 5), Fails::Never, Fails::Error),
        set("2", &[b], 6),
        failing(set("3", &[a], 6), Fails::Error, Fails::Never),
    ];
    let error = project.execute(MAIN, Box::new(compound(actions))).unwrap_err();
    assert!(error.details.unwrap().contains("put it back"));
    assert_eq!((values(&project, a), values(&project, b)), (vec![5, 2], vec![10]));
    assert!(unsaved(&project, a));
    assert_eq!(doc_events(&project.take_events()).len(), 1);
}

#[test]
fn a_group_is_one_step_and_one_event() {
    let (mut project, a, b) = project();
    let before = snapshot(&project);
    let run_all = |project: &mut Project| {
        project.execute(MAIN, set("1", &[a], 5))?;
        // An action can build on the last one
        let next = values(project, a)[0] + 1;
        project.execute(OTHER, set("2", &[a, b], next))?;
        project.group(MAIN, Description::new("inner"), |project| project.execute(MAIN, add(b, 1)))?;
        Ok("result")
    };
    let details = Description { name: "mass edit".to_owned(), details: Some("script".to_owned()) };
    let (result, changes) = project.group(MAIN, details, run_all).unwrap();
    assert_eq!((result, changes.docs), ("result", vec![a, b]));
    let events = doc_events(&project.take_events());
    assert_eq!(events, [(Cause::Edit { history: MAIN }, project.version(), vec![a, b])]);
    assert_eq!(names(&project, MAIN), stacks(&["mass edit"], &[]));
    assert_eq!(names(&project, OTHER), stacks(&[], &[]));
    assert_eq!(project.steps(MAIN).undo[0].details.as_deref(), Some("script"));

    let after = snapshot(&project);
    project.undo(MAIN).unwrap();
    assert_eq!((snapshot(&project), unsaved(&project, a), unsaved(&project, b)), (before, false, false));
    project.redo(MAIN).unwrap();
    assert_eq!(snapshot(&project), after);
}

#[test]
fn a_group_without_actions_is_no_step() {
    let (mut project, a, _) = project();
    run(&mut project, "a", &[a]);
    project.undo(MAIN).unwrap();
    project.take_events();
    project.group(MAIN, Description::new("nothing"), |_| Ok(())).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&[], &["a"]));
    assert_eq!(project.take_events(), []);
}

#[test]
fn a_group_that_fails_leaves_nothing() {
    let (mut project, a, b) = project();
    run(&mut project, "a", &[a]);
    let (before, versions) = (snapshot(&project), project.documents().version(a));
    project.take_events();
    let failing_group = |project: &mut Project| {
        project.execute(MAIN, set("1", &[a, b], 5))?;
        project.execute(MAIN, failing(set("2", &[b], 6), Fails::Error, Fails::Never))
    };
    assert_eq!(project.group(MAIN, Description::new("g"), failing_group).unwrap_err().code, ErrorCode::Refused);
    assert_eq!((snapshot(&project), project.documents().version(a)), (before.clone(), versions));
    assert_eq!((unsaved(&project, b), project.take_events()), (false, vec![]));

    let panics = |project: &mut Project| -> Result<()> {
        project.execute(MAIN, set("1", &[a, b], 5))?;
        panic!("in the closure")
    };
    assert!(catch_unwind(AssertUnwindSafe(|| project.group(MAIN, Description::new("g"), panics))).is_err());
    assert_eq!((snapshot(&project), unsaved(&project, b)), (before, false));
    assert_eq!(names(&project, MAIN), stacks(&["a"], &[]));
    project.undo(MAIN).unwrap();
    assert!(!unsaved(&project, a));
}

#[test]
fn what_needs_the_whole_project_isnt_possible_in_a_group() {
    let (mut project, a, _) = project();
    let inside = |project: &mut Project| {
        assert_eq!(project.undo(MAIN).unwrap_err().code, ErrorCode::Internal);
        assert_eq!(project.live(MAIN, set("l", &[a], 1)).unwrap_err().code, ErrorCode::Internal);
        assert_eq!(project.close_doc(a).unwrap_err().code, ErrorCode::Internal);
        assert_eq!(project.replace(&[a], |_| Ok(Replaced::AsSaved)).unwrap_err().code, ErrorCode::Internal);
        Ok(())
    };
    project.group(MAIN, Description::new("g"), inside).unwrap();
    assert!(project.documents().is_open(a));
}

#[test]
fn a_trial_leaves_nothing_behind() {
    let (mut project, a, b) = project();
    run(&mut project, "a", &[a]);
    project.undo(MAIN).unwrap();
    let before = (snapshot(&project), project.documents().version(a), names(&project, MAIN));
    let sent = project.take_events();
    sent.iter().for_each(|event| project.emit(event.clone()));

    let seen = project.trial(|project| {
        project.execute(MAIN, set("1", &[a, b], 5))?;
        project.group(MAIN, Description::new("g"), |project| project.execute(MAIN, add(b, 1)))?;
        project.trial(|project| project.execute(MAIN, set("2", &[a], 6)))?;
        Ok((values(project, a), values(project, b)))
    });
    assert_eq!(seen.unwrap(), (vec![5, 2], vec![5, 1]));
    assert_eq!((snapshot(&project), project.documents().version(a), names(&project, MAIN)), before);
    assert!(!unsaved(&project, a) && !unsaved(&project, b));
    assert_eq!(project.take_events(), sent, "those from before are still sent");

    let failed: Result<()> = project.trial(|project| {
        project.execute(MAIN, set("1", &[a, b], 5))?;
        Err(AppError::invalid("wrong script"))
    });
    assert_eq!(failed, Err(AppError::invalid("wrong script")));
    assert_eq!(snapshot(&project), before.0);
}

#[test]
fn a_trial_that_cant_be_undone_marks_its_documents() {
    let (mut project, a, b) = project();
    let result = project.trial(|project| {
        project.execute(MAIN, set("1", &[b], 5))?;
        project.execute(MAIN, failing(set("2", &[a], 5), Fails::Never, Fails::Error))
    });
    assert!(result.is_err());
    assert_eq!((values(&project, a), values(&project, b)), (vec![5, 2], vec![10]));
    assert!(unsaved(&project, a));
    assert_eq!(doc_events(&project.take_events()).len(), 1);
}

// Live values

#[test]
fn a_live_value_is_taken_back_by_whatever_comes_next() {
    let (mut project, a, b) = project();
    run(&mut project, "a", &[a]);
    project.undo(MAIN).unwrap();
    project.take_events();

    project.live(MAIN, set("l", &[a], 50)).unwrap();
    project.live(MAIN, set("l", &[a], 51)).unwrap();
    assert_eq!((values(&project, a), unsaved(&project, a)), (vec![51, 2], false));
    assert_eq!(names(&project, MAIN), stacks(&[], &["a"]), "redo stays");
    let causes: Vec<_> = doc_events(&project.take_events()).into_iter().map(|(cause, ..)| cause).collect();
    assert_eq!(causes, [Cause::Live { history: MAIN }; 3]);

    project.redo(MAIN).unwrap();
    assert_eq!(values(&project, a), [2, 2]);
    project.live(MAIN, set("l", &[a], 52)).unwrap();
    project.undo(MAIN).unwrap();
    assert_eq!((values(&project, a), unsaved(&project, a)), (vec![1, 2], false));

    project.live(MAIN, set("l", &[a], 53)).unwrap();
    project.execute(OTHER, set("b", &[b], 1)).unwrap();
    assert_eq!(values(&project, a), [1, 2]);

    project.live(MAIN, set("l", &[a], 54)).unwrap();
    assert_eq!(project.trial(|project| Ok(values(project, a))).unwrap(), [1, 2]);
    project.live(MAIN, set("l", &[a], 54)).unwrap();
    let seen = project.group(MAIN, Description::new("g"), |project| Ok(values(project, a)));
    assert_eq!(seen.unwrap().0, [1, 2]);
    project.live(MAIN, set("l", &[a], 54)).unwrap();
    project.close_doc(b).unwrap();
    assert_eq!(values(&project, a), [54, 2], "it isn't in that document");
    project.close_doc(a).unwrap();
    assert_eq!(values(&project, a), [1, 2]);
}

#[test]
fn only_its_own_history_cancels_a_live_value() {
    let (mut project, a, _) = project();
    project.live(MAIN, set("l", &[a], 5)).unwrap();
    project.cancel_live(OTHER).unwrap();
    assert_eq!(values(&project, a), [5, 2]);
    project.cancel_live(MAIN).unwrap();
    assert_eq!(values(&project, a), [1, 2]);
    project.cancel_live(MAIN).unwrap();
}

#[test]
fn a_live_value_that_stays_counts_as_an_edit() {
    let (mut project, a, _) = project();
    run(&mut project, "a", &[a]);
    project.live(MAIN, failing(set("l", &[a], 5), Fails::Never, Fails::Error)).unwrap();
    assert!(project.execute(MAIN, set("b", &[a], 6)).is_err());
    assert_eq!((values(&project, a), unsaved(&project, a)), (vec![5, 2], true));
    project.execute(MAIN, set("b", &[a], 6)).unwrap();
    project.undo(MAIN).unwrap();
    project.undo(MAIN).unwrap();
    assert!(unsaved(&project, a));
}

// Unsaved documents

/// Section 5.2: a step over A and B goes when A is unloaded. B keeps what it did.
#[test]
fn a_step_over_two_maps_with_one_unloaded() {
    let (mut project, a, b) = project();
    run(&mut project, "b", &[b]);
    run(&mut project, "both", &[a, b]);
    run(&mut project, "b2", &[b]);
    project.undo(MAIN).unwrap();
    let kept = values(&project, b);
    assert_eq!(project.count_touching(a), 1);
    assert_eq!(project.close_doc(a), Ok(1));
    data(&mut project).docs.remove(&a);

    assert_eq!(names(&project, MAIN), stacks(&["b"], &["b2"]));
    assert_eq!(values(&project, b), kept, "the data of B stays as it is");
    assert!(unsaved(&project, b));
    project.redo(MAIN).unwrap();
    project.undo(MAIN).unwrap();
    project.undo(MAIN).unwrap();
    assert!(unsaved(&project, b), "B never was in this state, so it isn't what the file has");
}

#[test]
fn a_step_over_two_maps_with_one_unloaded_after_a_save() {
    let world = World::new();
    let (a, b) = (world.open("a", &[1]), world.open("b", &[10]));
    world.edit(|project| {
        run(project, "b", &[b]);
        run(project, "both", &[a, b]);
        Ok(())
    });
    world.save();
    world.edit(|project| project.execute(MAIN, set("b2", &[b], 30)));
    world.edit(|project| project.close_doc(a));
    assert!(world.is_unsaved(b));
    world.edit(|project| project.undo(MAIN));
    assert!(!world.is_unsaved(b), "back to what was saved");
    world.edit(|project| project.undo(MAIN));
    assert!(world.is_unsaved(b), "\"both\" is in B but no step any more");
    world.save();
    assert!(!world.is_unsaved(b));
    world.edit(|project| project.redo(MAIN));
    world.edit(|project| project.undo(MAIN));
    assert!(!world.is_unsaved(b));
}

/// The dangerous one: the state before "both" is the saved one, and undoing "b" must not be taken for that.
#[test]
fn a_step_over_two_maps_after_the_saved_state_with_one_unloaded() {
    let world = World::new();
    let (a, b) = (world.open("a", &[1]), world.open("b", &[10]));
    world.edit(|project| project.execute(MAIN, add(b, 11)));
    world.save();
    world.edit(|project| project.execute(MAIN, set("both", &[a, b], 5)));
    world.edit(|project| project.close_doc(a));
    world.edit(|project| project.undo(MAIN));
    assert_eq!(world.read(|project| values(project, b)), [5]);
    assert_eq!(world.text("b.txt").as_deref(), Some("[10, 11]"));
    assert!(world.is_unsaved(b));
}

#[test]
fn two_histories_over_one_document() {
    let (mut project, a, _) = project();
    project.execute(MAIN, set("main", &[a], 5)).unwrap();
    project.execute(OTHER, add(a, 6)).unwrap();
    project.undo(MAIN).unwrap();
    assert!(unsaved(&project, a));
    project.undo(OTHER).unwrap();
    assert_eq!(values(&project, a), [1, 2]);
    assert!(unsaved(&project, a), "can't be told, so it stays unsaved");
}

#[test]
fn documents_are_opened_once() {
    let (mut project, a, _) = project();
    let key = DocKey::new("test", "A");
    assert_eq!(project.documents().find(&key), Some(a), "case doesn't count");
    assert_eq!(project.open_doc(key.clone(), UnsavedRule::Differs).unwrap_err().code, ErrorCode::Conflict);
    project.close_doc(a).unwrap();
    let again = project.open_doc(key, UnsavedRule::AnyEdit).unwrap();
    assert_ne!(a, again);
    assert_eq!((project.documents().version(a), project.documents().is_unsaved(a)), (None, false));
}

#[test]
fn replacing_drops_the_steps_and_sets_the_mark() {
    let (mut project, a, b) = project();
    run(&mut project, "a", &[a]);
    run(&mut project, "b", &[b]);
    project.take_events();

    let failed = project.replace(&[a], |_| Err(AppError::invalid("can't be read")));
    assert_eq!(failed, Err(AppError::invalid("can't be read")));
    assert_eq!(names(&project, MAIN), stacks(&["b", "a"], &[]), "the steps stay");

    let reload = |project: &mut Project| {
        data(project).docs.get_mut(&a).unwrap()[0].1 = 1;
        Ok(Replaced::AsSaved)
    };
    project.replace(&[a], reload).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&["b"], &[]));
    assert!(!unsaved(&project, a) && unsaved(&project, b));
    let events = doc_events(&project.take_events());
    assert_eq!(events, [(Cause::Replace, project.version(), vec![a])]);

    project.replace(&[a, b], |_| Ok(Replaced::Unsaved)).unwrap();
    assert!(unsaved(&project, a) && unsaved(&project, b));
    assert_eq!(names(&project, MAIN), stacks(&[], &[]));
}

#[test]
fn a_task_notices_that_its_document_was_changed() {
    let (mut project, a, b) = project();
    let version = project.version();
    run(&mut project, "b", &[b]);
    project.check_version(a, version).unwrap();
    assert_eq!(project.check_version(b, version).unwrap_err().code, ErrorCode::Conflict);
    project.check_version(b, project.version()).unwrap();

    project.live(MAIN, set("l", &[a], 5)).unwrap();
    let read_live = project.version();
    assert_eq!(project.check_version(a, read_live).unwrap_err().code, ErrorCode::Conflict);
    project.take_back().unwrap();
    assert_eq!(project.check_version(a, read_live).unwrap_err().code, ErrorCode::Conflict);
    project.close_doc(a).unwrap();
    assert_eq!(project.check_version(a, project.version()).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_closed_view_forgets_its_history() {
    let (mut project, a, _) = project();
    run(&mut project, "a", &[a]);
    project.forget(MAIN).unwrap();
    assert_eq!(names(&project, MAIN), stacks(&[], &[]));
    assert!(unsaved(&project, a));
    assert!(project.docs_in_history().is_empty());
}

#[test]
fn commands() {
    let world = World::new();
    let a = world.open("a", &[1]);
    world.edit(|project| project.execute(MAIN, set("a", &[a], 5)));
    let history = serde_json::json!({ "editor": "test", "view": 0 });
    let call = |name: &str, args: &serde_json::Value| -> serde_json::Value {
        let call = Call { name: name.to_owned(), project: Some(world.id), args: args.clone() };
        serde_json::from_str(&world.host.call(call).unwrap().into_json().unwrap()).unwrap()
    };
    let steps = call("edit/steps", &history);
    assert_eq!((&steps["undo"][0]["name"], &steps["refused"]), (&serde_json::json!("a"), &serde_json::Value::Null));
    let step = serde_json::json!({ "editor": "test", "view": 0, "step": steps["undo"][0]["id"] });
    assert_eq!(call("edit/undo", &history)["docs"], serde_json::json!([a]));
    assert_eq!(call("edit/undo", &history), serde_json::Value::Null);
    call("edit/redo", &history);
    call("edit/undo-to", &step);
    assert_eq!(world.read(|project| values(project, a)), [1]);
    call("edit/redo-to", &step);
    assert_eq!(world.read(|project| values(project, a)), [5]);
    world.edit(|project| project.live(MAIN, set("l", &[a], 6)));
    call("live/cancel", &history);
    assert_eq!(world.read(|project| values(project, a)), [5]);
}
