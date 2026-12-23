//! What is selected after clicks, links, edits, undo and redo, and which files a save by the user takes.

use ed_havok::bhv_backend::*;
use sb_contract::event::{FilesChanged, ViewChange};
use sb_contract::*;
use sb_edit::*;
use serde::Deserialize;

use crate::edits::parse;
use crate::world::{binder, file, fixture, from_base64, logged, Case, World};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Screen {
    saves: Vec<Saved>,
    steps: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Saved {
    step: String,
    log: Vec<String>,
    unsaved: Vec<String>,
}

/// With the files that the generator has in its editor.
fn world() -> World {
    let of = |name: &str| from_base64(&fixture::<Case>(name).bytes);
    let first = binder(&[("c0000\\w001.bhv", 1, &of("weapon_v12")), ("c0000\\W002.bhv", 2, &of("base_v12"))]);
    let second = binder(&[("c0200\\w001.bhv", 1, &of("weapon_v10"))]);
    let files = [("game/chr/c0000.behbnd.dcx", first), ("game/chr/c0200.behbnd.dcx", second)];
    let world = World::new(&files.map(|(path, data)| (path.to_owned(), data)).into());
    BhvEditor.load(&world.cx()).unwrap();
    world
}

/// The place in a line such as `Transition 2 0`.
pub fn place(line: &str) -> BhvPlace {
    let words: Vec<_> = line.split(' ').collect();
    let at = |n: usize| words[n].parse().unwrap();
    match words[0] {
        "File" => BhvPlace::File,
        "State" => BhvPlace::State { state: at(1) },
        "Transition" => BhvPlace::Transition { state: at(1), transition: at(2) },
        "Condition" => BhvPlace::Condition { state: at(1), transition: at(2), condition: at(3) },
        "Animation" => BhvPlace::Animation { animation: at(1) },
        "StructC" => BhvPlace::StructC { index: at(1) },
        "StructD" => BhvPlace::StructD { index: at(1) },
        _ => panic!("{line}"),
    }
}

/// As the generator gives it: the index of the state, and what the Properties window shows.
pub fn selected(project: &Project) -> String {
    let selection = project.parts.get::<BhvSelection>().unwrap();
    let state = selection.state().map_or(-1, |state| state as i32);
    let target = match selection.target() {
        None => "None".to_owned(),
        Some(BhvPlace::File) => "File".to_owned(),
        Some(BhvPlace::State { state }) => format!("State {state}"),
        Some(BhvPlace::Transition { state, transition }) => format!("Transition {state} {transition}"),
        Some(BhvPlace::Condition { state, transition, condition }) => {
            format!("Condition {state} {transition} {condition}")
        }
        Some(BhvPlace::Animation { animation }) => format!("Animation {animation}"),
        Some(BhvPlace::StructC { index }) => format!("StructC {index}"),
        Some(BhvPlace::StructD { index }) => format!("StructD {index}"),
        Some(place @ BhvPlace::StructDA { .. }) => panic!("{place:?}"),
    };
    format!("{state} {target}")
}

fn views(project: &mut Project) -> Vec<ViewChange> {
    let id = project.id;
    let of_view = |event| match event {
        Event::ViewChanged(changed) => {
            assert_eq!((changed.project, &changed.editor[..], changed.view), (id, EDITOR, 0));
            Some(changed.change)
        }
        _ => None,
    };
    let events = project.take_events();
    events.into_iter().filter_map(of_view).collect()
}

fn step(project: &mut Project, line: &str) {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let named = |project: &Project| {
        let mut words = rest.splitn(3, ' ');
        let (binder, name, rest) = (words.next().unwrap(), words.next().unwrap(), words.next().unwrap_or_default());
        (file(project.parts.get().unwrap(), &format!("{binder} {name}")).id, rest)
    };
    match word {
        "Link" => {
            let command = format!("select/{rest}");
            let result = BhvEditor.navigate(project, &command.split('/').collect::<Vec<_>>());
            let expected = match rest {
                "c0001/w001.bhv" | "c0000/w009.bhv/1" => Some(ErrorCode::NotFound),
                "c0000" => Some(ErrorCode::Unsupported),
                _ => None,
            };
            assert_eq!(result.err().map(|error| error.code), expected, "{line}");
        }
        "Open" => BhvSelection::open(project, named(project).0).unwrap(),
        "Jump" => {
            let (doc, at) = named(project);
            BhvSelection::jump(project, doc, place(at)).unwrap();
        }
        "Select" => {
            let doc = project.parts.get::<BhvSelection>().unwrap().file().unwrap();
            BhvSelection::jump(project, doc, place(rest)).unwrap();
        }
        "Undo" => assert!(project.undo(HISTORY).unwrap().is_some()),
        "Redo" => assert!(project.redo(HISTORY).unwrap().is_some()),
        _ => {
            let (doc, edit) = named(project);
            let edit = parse(project.parts.get::<BhvBank>().unwrap().file(doc).unwrap(), edit);
            if let Some(change) = BhvChange::new(project, edit).unwrap() {
                project.execute(HISTORY, Box::new(change)).unwrap();
            }
        }
    }
}

#[test]
fn the_selection_is_that_of_csharp() {
    let world = world();
    world.edit(|project| {
        let mut before = "-".to_owned();
        for (n, line) in fixture::<Screen>("screen").steps.iter().enumerate() {
            let (line, expected) = line.split_once('|').unwrap();
            project.take_events();
            step(project, line);
            let shown = project.parts.get::<BhvSelection>()?.file().map(|doc| {
                let bank = project.parts.get::<BhvBank>().unwrap();
                let (binder, file) = (bank.binder_of(doc).unwrap(), bank.file(doc).unwrap());
                format!("{} {} {}", binder.name, file.name(), selected(project))
            });
            let shown = shown.unwrap_or_else(|| "-".to_owned());
            assert_eq!(shown, expected, "step {n}: {line}");

            let views = views(project);
            let file_of = |shown: &str| shown.split(' ').take(2).map(str::to_owned).collect::<Vec<_>>();
            let is_other = file_of(&before) != file_of(&shown);
            assert_eq!(views.contains(&ViewChange::Active), is_other, "step {n}: {line}");
            if shown != before && !is_other {
                assert!(views.contains(&ViewChange::Selection), "step {n}: {line}");
            }
            if shown == before && !["Edit", "Redo"].iter().any(|word| line.starts_with(word)) {
                assert_eq!(views, [], "step {n}: {line}");
            }
            before = shown;
        }
        Ok(())
    });
}

/// An edit that a server or a tool makes leaves the selection where the user has it, unless that is gone.
#[test]
fn an_edit_from_elsewhere_selects_nothing() {
    let world = world();
    let doc = world.doc("c0000 w001.bhv");
    world.edit(|project| {
        BhvSelection::jump(project, doc, place("State 4"))?;
        let run = |project: &mut Project, edit: &str| {
            let edit = parse(project.parts.get::<BhvBank>()?.file(doc)?, edit);
            let change = BhvChange::new(project, edit)?.unwrap().without_selecting();
            project.execute(HISTORY, Box::new(change)).map(|changes| assert_eq!(changes.reveal, None))
        };
        run(project, "DuplicateState 1")?;
        assert_eq!(selected(project), "4 State 4");
        run(project, "DeleteState 0")?;
        assert_eq!(selected(project), "4 State 4");
        run(project, "DeleteState 0")?;
        assert_eq!(selected(project), "-1 File");
        project.undo(HISTORY)?;
        project.redo(HISTORY)?;
        assert_eq!(selected(project), "-1 File");
        Ok(())
    });
}

/// Each edit of a step selects something.
#[test]
fn the_last_edit_of_a_group_is_selected() {
    let world = world();
    let doc = world.doc("c0000 w001.bhv");
    world.edit(|project| {
        BhvSelection::open(project, doc)?;
        project.group(HISTORY, Description::new("Both"), |project| {
            for edit in ["DuplicateState 1", "MoveTransition 0 0 1"] {
                let edit = parse(project.parts.get::<BhvBank>()?.file(doc)?, edit);
                project.execute(HISTORY, Box::new(BhvChange::new(project, edit)?.unwrap()))?;
            }
            Ok(())
        })?;
        assert_eq!(selected(project), "0 Transition 0 1");
        project.undo(HISTORY)?;
        BhvSelection::jump(project, doc, BhvPlace::File)?;
        project.redo(HISTORY)?;
        assert_eq!(selected(project), "0 Transition 0 1");
        Ok(())
    });
}

#[test]
fn objects_are_selected_by_their_ids() {
    let world = world();
    let doc = world.doc("c0000 W002.bhv");
    world.edit(|project| {
        let file = project.parts.get::<BhvBank>()?.file(doc)?;
        let condition = file.places().into_values().find(|place| matches!(place, BhvPlace::Condition { .. })).unwrap();
        let (da, d) = (BhvPlace::StructDA { index: 1, da: 0 }, BhvPlace::StructD { index: 1 });
        let ids = [(condition, condition), (da, d), (BhvPlace::File, BhvPlace::File)];
        let ids = ids.map(|(selected, shown)| (file.object(selected).unwrap(), shown, file.object(shown)));
        for (selected, shown, shown_object) in ids {
            BhvSelection::select(project, selected)?;
            let selection = *project.parts.get::<BhvSelection>()?;
            assert_eq!((selection.file(), selection.target()), (Some(doc), Some(shown)));
            assert_eq!(selection.object(project.parts.get()?), shown_object);
        }
        let before = *project.parts.get::<BhvSelection>()?;
        assert_eq!(BhvSelection::select(project, 4_000_000).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(BhvSelection::open(project, DocId(4_000_000)).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(*project.parts.get::<BhvSelection>()?, before);
        Ok(())
    });
    // As it is after an opening
    BhvEditor.load(&world.cx()).unwrap();
    assert_eq!(world.read(|project, _| *project.parts.get::<BhvSelection>().unwrap()), BhvSelection::default());
    assert_eq!(BhvSelection::default().object(&BhvBank::default()), None);
}

/// `BehaviorEditor_Allow_Unmodified_Save` is for the file that is shown, and only when the user saves it.
#[test]
fn a_save_of_the_user_is_that_of_csharp() {
    let world = world();
    let path = world.folder.join("game/chr/c0000.behbnd.dcx");
    let data = std::fs::read(&path).unwrap();
    let doc = world.doc("c0000 w001.bhv");
    for saved in fixture::<Screen>("screen").saves {
        let step = &saved.step[..];
        match step {
            "shown" => world.edit(|project| BhvSelection::open(project, doc)),
            "allowed but automatic" => world.set(|settings| settings.BehaviorEditor_Allow_Unmodified_Save = true),
            "allowed but failed" => std::fs::remove_file(&path).unwrap(),
            "failed again" => world.set(|settings| settings.BehaviorEditor_Allow_Unmodified_Save = false),
            "saved" => std::fs::write(&path, &data).unwrap(),
            _ => {}
        }
        let mut report = SaveReport::default();
        let save = || world.save(SaveScope::Current { view: 0 });
        let log = logged(|| report = if step.contains("automatic") { automatic_save(save) } else { save() });
        let of_kind = |log: &[String], kind| log.iter().filter(|line| line.contains(kind)).cloned().collect::<Vec<_>>();
        assert_eq!(of_kind(&log, "Skipped"), of_kind(&saved.log, "Skipped"), "{step}");
        let files: Vec<_> = report.saved.iter().map(|name| format!("Information: Saved file: {name}")).collect();
        assert_eq!(files, of_kind(&saved.log, "Saved file"), "{step}");
        assert_eq!(report.failed.len(), of_kind(&saved.log, "Error").len(), "{step}");
        assert_eq!(world.unsaved(), saved.unsaved, "{step}");
    }
    // Everything is what is unsaved, and nobody asked for the file that is shown
    world.set(|settings| settings.BehaviorEditor_Allow_Unmodified_Save = true);
    assert_eq!(logged(|| assert_eq!(world.save(SaveScope::All), SaveReport::default())), [""; 0]);
    let saved = world.save(SaveScope::Current { view: 0 }).saved;
    assert_eq!((saved, world.unsaved()), (vec!["/chr/c0000.behbnd.dcx".to_owned()], Vec::new()));
}

fn unsaved_lists(project: &mut Project) -> Vec<usize> {
    let of_files = |event| match event {
        Event::FilesChanged(FilesChanged { unsaved, .. }) => Some(unsaved.len()),
        _ => None,
    };
    project.take_events().into_iter().filter_map(of_files).collect()
}

/// The game has about 2000 files, so the page must not be told about each of them.
#[test]
fn the_page_is_told_once_about_all_files() {
    let world = world();
    world.edit(|project| {
        BhvEditor.mark_unsaved(project);
        assert_eq!(unsaved_lists(project), [3]);
        assert_eq!(BhvEditor.unsaved(project).len(), 3);
        BhvEditor.mark_unsaved(project);
        assert_eq!(unsaved_lists(project).last(), Some(&3));
        BhvEditor.unload(project);
        assert_eq!(unsaved_lists(project), [0]);
        assert_eq!(project.documents().ids().count(), 0);
        Ok(())
    });
}

/// What the files hold must outlive whatever else goes wrong after a panic.
#[test]
fn a_panic_of_another_editor_costs_no_files() {
    use crate::world::OTHER_PANICS;
    let world = world();
    world.edit(|project| {
        OTHER_PANICS.set(true);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| BhvEditor.mark_unsaved(project)));
        OTHER_PANICS.set(false);
        assert!(result.is_err());
        assert_eq!(project.parts.get::<BhvBank>()?.files().count(), 3);
        BhvEditor.mark_unsaved(project);
        assert_eq!(BhvEditor.unsaved(project).len(), 3);
        Ok(())
    });
}

#[test]
fn a_link_to_nothing_says_so() {
    let world = world();
    world.edit(|project| {
        let error = BhvEditor.navigate(project, &["select", "c0001", "w001.bhv"]).unwrap_err();
        assert_eq!(error.message, "Behavior Editor: could not find c0001/w001.bhv.");
        BhvEditor.unload(project);
        let error = BhvEditor.navigate(project, &["select", "c0000", "w001.bhv"]).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotLoaded);
        Ok(())
    });
}
