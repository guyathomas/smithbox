//! The rules of tauri/docs/architecture/backend.md §6.

mod common;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use common::*;
use parking_lot::Mutex;
use sb_contract::*;
use sb_edit::*;
use sb_project::vfs::ProjectFiles;
use sb_settings::settings::Settings;

/// Holds the save when it is about to write, until it gets a message.
fn hold(world: &World) -> (Receiver<String>, Sender<()>) {
    let ((writing, is_writing), (go_on, wait)) = (channel(), channel());
    let (writing, wait) = (Mutex::new(writing), Mutex::new(wait));
    world.while_writing(move |path| {
        writing.lock().send(path.to_owned()).unwrap();
        wait.lock().recv_timeout(Duration::from_secs(20)).unwrap();
        Ok(())
    });
    (is_writing, go_on)
}

fn edit(world: &World, doc: DocId, value: i32) {
    world.edit(|project| project.execute(MAIN, set("edit", &[doc], value)));
}

#[test]
fn saves_and_clears_the_mark() {
    let world = World::new();
    let (a, b) = (world.open("a", &[1]), world.open("b", &[1]));
    edit(&world, a, 5);
    assert_eq!(world.save(), SaveReport { saved: vec!["a".to_owned()], ..SaveReport::default() });
    assert_eq!((world.text("a.txt").as_deref(), world.text("b.txt")), (Some("[5]"), None));
    assert!(!world.is_unsaved(a) && !world.is_unsaved(b));
    assert!(matches!(world.take_events().last(), Some(Event::FilesChanged(files)) if files.unsaved.is_empty()));

    world.edit(|project| project.undo(MAIN));
    assert!(world.is_unsaved(a), "the file has the 5");
    world.edit(|project| project.redo(MAIN));
    world.save();
    assert_eq!(world.text("a.txt.prev").as_deref(), Some("[5]"));
    assert_eq!(world.save(), SaveReport::default(), "nothing is unsaved");
}

#[test]
fn copies_follow_the_settings() {
    let world = World::new();
    let a = world.open("a", &[1]);
    world.host.shared.update::<Settings, _>(|settings| {
        settings.project.Project_Enable_Backup_Saves = false;
        settings.project.Project_Enable_Comprehensive_Backups = true;
    });
    for value in [5, 6] {
        edit(&world, a, value);
        world.save();
    }
    assert_eq!(world.text("a.txt.prev"), None);
    assert!(world.folder.join("project/.backup").is_dir());
}

#[test]
fn an_edit_during_a_save_stays_unsaved() {
    let world = World::new();
    let a = world.open("a", &[1]);
    let (is_writing, go_on) = hold(&world);
    edit(&world, a, 5);
    thread::scope(|scope| {
        let save = scope.spawn(|| world.save());
        is_writing.recv().unwrap();
        assert!(world.read(|project| project.is_saving()));
        edit(&world, a, 6);
        go_on.send(()).unwrap();
        save.join().unwrap();
    });
    assert_eq!(world.text("a.txt").as_deref(), Some("[5]"));
    assert!(world.is_unsaved(a) && !world.read(|project| project.is_saving()));
    world.edit(|project| project.undo(MAIN));
    assert!(!world.is_unsaved(a), "that is what was written");
}

#[test]
fn a_live_value_is_never_saved() {
    let world = World::new();
    let a = world.open("a", &[1]);
    edit(&world, a, 5);
    world.edit(|project| project.live(MAIN, set("live", &[a], 99)));
    let (is_writing, go_on) = hold(&world);
    thread::scope(|scope| {
        let save = scope.spawn(|| world.save());
        is_writing.recv().unwrap();
        // The drag goes on
        world.edit(|project| project.live(MAIN, set("live", &[a], 100)));
        go_on.send(()).unwrap();
        save.join().unwrap();
    });
    assert_eq!(world.text("a.txt").as_deref(), Some("[5]"));
    assert!(!world.is_unsaved(a));
    assert_eq!(world.read(|project| values(project, a)), [100]);
    world.edit(|project| project.take_back());
    assert!(!world.is_unsaved(a));
}

/// While values are dragged all the time, one may come between any two locks of a save.
#[test]
fn a_live_value_that_comes_all_the_time_is_never_saved() {
    let world = World::new();
    let a = world.open("a", &[1]);
    let done = AtomicBool::new(false);
    /// Also when the test fails, or it would never end.
    struct Stop<'a>(&'a AtomicBool);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, SeqCst);
        }
    }
    thread::scope(|scope| {
        let _stop = Stop(&done);
        scope.spawn(|| {
            while !done.load(SeqCst) {
                world.edit(|project| project.live(OTHER, set("live", &[a], 99)));
            }
        });
        for value in 2..60 {
            edit(&world, a, value);
            assert_eq!(world.save().saved, ["a"]);
            assert_eq!(world.text("a.txt"), Some(format!("[{value}]")));
        }
    });
}

/// The lock of the project must not be needed while files are reserved.
#[test]
fn a_query_that_waits_for_the_file_doesnt_stop_the_save() {
    let world = World::new();
    let a = world.open("a", &[1]);
    let (is_writing, go_on) = hold(&world);
    edit(&world, a, 5);
    thread::scope(|scope| {
        let save = scope.spawn(|| world.save());
        is_writing.recv().unwrap();
        let query = scope.spawn(|| {
            world.read(|project| {
                let files = project.parts.get::<ProjectFiles>().unwrap();
                String::from_utf8(files.project().read(&path("a.txt")).unwrap().to_vec()).unwrap()
            })
        });
        thread::sleep(Duration::from_millis(100));
        assert!(!query.is_finished());
        go_on.send(()).unwrap();
        assert_eq!(query.join().unwrap(), "[5]");
        save.join().unwrap();
    });
    assert!(!world.is_unsaved(a));
}

/// A document closed and opened again during a save must come from the new file.
#[test]
fn a_file_opened_again_during_a_save_is_the_new_one() {
    let world = World::new();
    std::fs::write(world.folder.join("project/a.txt"), "old").unwrap();
    let a = world.open("a", &[1]);
    let (is_writing, go_on) = hold(&world);
    edit(&world, a, 5);
    thread::scope(|scope| {
        let save = scope.spawn(|| world.save());
        is_writing.recv().unwrap();
        world.edit(|project| project.close_doc(a));
        let files = world.read(|project| project.parts.get::<ProjectFiles>().unwrap().clone());
        let read = scope.spawn(move || files.fs().read(&path("a.txt")).unwrap());
        thread::sleep(Duration::from_millis(50));
        go_on.send(()).unwrap();
        assert_eq!(&*read.join().unwrap(), b"[5]");
        assert_eq!(save.join().unwrap().saved, ["a"]);
    });
}

#[test]
fn a_file_that_fails_doesnt_hold_the_others() {
    let world = World::new();
    let docs = ["a", "b", "c", "d"].map(|name| world.open(name, &[1]));
    docs.iter().for_each(|doc| edit(&world, *doc, 5));
    world.while_writing(|path| match path {
        "/b.txt" => Err(AppError::invalid("too large")),
        "/c.txt" => panic!("in the compression"),
        _ => Ok(()),
    });
    let report = world.save();
    assert_eq!(report.saved, ["a", "d"]);
    let failed: Vec<_> = report.failed.iter().map(|file| (file.name.as_str(), file.error.code)).collect();
    assert_eq!(failed, [("b", ErrorCode::Invalid), ("c", ErrorCode::Internal)]);
    assert_eq!(docs.map(|doc| world.is_unsaved(doc)), [false, true, true, false]);
}

#[test]
fn a_document_in_two_files_is_saved_when_both_are() {
    let world = World::new();
    let a = world.open("a", &[1]);
    edit(&world, a, 5);
    let is_noted = Arc::new(AtomicBool::new(false));
    let save_both = |fails: bool| {
        let noted = is_noted.clone();
        save(&world.cx(), |_| {
            let first = PendingFile::bytes("first", vec![a], path("first"), b"1".to_vec());
            let first = first.on_saved(move |_| noted.store(true, SeqCst));
            let second = match fails {
                true => PendingFile::failed("second", vec![a], AppError::invalid("can't be serialised")),
                false => PendingFile::new("second", vec![a], vec![path("h"), path("d")], |files| {
                    files.warn("look at it");
                    files.write_pair((&path("h"), b"h"), (&path("d"), b"d"))
                }),
            };
            Ok(vec![first, second])
        })
        .unwrap()
    };
    let report = save_both(true);
    assert_eq!((report.saved, report.failed.len()), (vec!["first".to_owned()], 1));
    assert!(world.is_unsaved(a) && is_noted.load(SeqCst));
    assert_eq!(save_both(false).warnings, ["look at it"]);
    assert!(!world.is_unsaved(a));
    assert_eq!((world.text("h").as_deref(), world.text("d").as_deref()), (Some("h"), Some("d")));
}

#[test]
fn an_error_while_preparing_changes_nothing() {
    let world = World::new();
    let a = world.open("a", &[1]);
    edit(&world, a, 5);
    let error = save(&world.cx(), |_| Err(AppError::invalid("no"))).unwrap_err();
    assert_eq!(error.code, ErrorCode::Invalid);
    assert!(world.is_unsaved(a) && !world.read(|project| project.is_saving()));
    assert_eq!(world.save().saved, ["a"]);
}

/// Two editors can save one document. The later content must be what the file has when it counts as saved.
#[test]
fn saves_of_one_document_take_turns() {
    let world = World::new();
    let a = world.open("a", &[1]);
    let (is_writing, go_on) = hold(&world);
    edit(&world, a, 5);
    thread::scope(|scope| {
        let first = scope.spawn(|| world.save());
        is_writing.recv().unwrap();
        edit(&world, a, 6);
        let second = scope.spawn(|| world.save());
        let waiting = scope.spawn(|| wait_for_saves(&world.cx()));
        assert!(is_writing.recv_timeout(Duration::from_millis(150)).is_err(), "the second one waits");
        assert!(!waiting.is_finished());
        go_on.send(()).unwrap();
        first.join().unwrap();
        is_writing.recv().unwrap();
        go_on.send(()).unwrap();
        second.join().unwrap();
        waiting.join().unwrap().unwrap();
    });
    assert_eq!(world.text("a.txt").as_deref(), Some("[6]"));
    assert!(!world.is_unsaved(a));
}

#[test]
fn a_project_closed_during_a_save_still_gets_its_files() {
    let world = World::new();
    let a = world.open("a", &[1]);
    let (is_writing, go_on) = hold(&world);
    edit(&world, a, 5);
    thread::scope(|scope| {
        let save = scope.spawn(|| world.save());
        is_writing.recv().unwrap();
        world.host.close_project(world.id, |_| Ok(())).unwrap();
        go_on.send(()).unwrap();
        assert_eq!(save.join().unwrap().saved, ["a"]);
    });
    assert_eq!(world.text("a.txt").as_deref(), Some("[5]"));
}
