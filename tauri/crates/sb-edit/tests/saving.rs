//! The rules of tauri/docs/architecture/backend.md §6.

mod common;
#[path = "saving/independent.rs"]
mod independent;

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
fn a_group_can_finish_one_document_while_reporting_its_other_failures() {
    let world = World::new();
    let [a, b, c, unrelated] = ["a", "b", "c", "other"].map(|name| world.open(name, &[1]));
    for doc in [a, b, c, unrelated] {
        edit(&world, doc, 5);
    }
    let noted = Arc::new(Mutex::new(Vec::new()));
    let copy = noted.clone();
    let report = save(&world.cx(), |_| {
        let binder = PendingFile::group("models", vec![a, b, c], vec![path("models")], move |files, completed| {
            files.write(&path("models"), b"new a; old b; new c")?;
            completed.extend([c, a, unrelated]);
            Err(AppError::invalid("b could not be serialized"))
        })
        .on_saved_documents(move |_, docs| copy.lock().extend_from_slice(docs));
        let layer = PendingFile::failed("collision", vec![c], AppError::invalid("c has another file"));
        Ok(vec![binder, layer])
    })
    .unwrap();
    assert!(report.saved.is_empty());
    assert_eq!(report.failed.len(), 2);
    assert_eq!(*noted.lock(), [a, c]);
    assert_eq!([a, b, c, unrelated].map(|doc| world.is_unsaved(doc)), [false, true, true, true]);
    assert_eq!(world.text("models").as_deref(), Some("new a; old b; new c"));
}

#[test]
fn partial_acknowledgments_require_a_write_and_a_normal_return() {
    let world = World::new();
    let a = world.open("a", &[1]);
    edit(&world, a, 5);
    for panic in [false, true] {
        let report = save(&world.cx(), |_| {
            Ok(vec![PendingFile::group("group", vec![a], vec![path("group")], move |files, completed| {
                completed.insert(a);
                if panic {
                    files.write(&path("group"), b"unknown")?;
                    panic!("unable to finish the group");
                }
                Err(AppError::invalid("no write"))
            })
            .on_saved_documents(|_, _| panic!("nothing can be acknowledged"))])
        })
        .unwrap();
        assert_eq!(report.failed.len(), 1);
        assert!(world.is_unsaved(a));
    }
    let report = save(&world.cx(), |_| {
        Ok(vec![PendingFile::group("group", vec![a], vec![path("group")], move |files, completed| {
            files.write(&path("group"), b"new a")?;
            completed.insert(a);
            Err(AppError::invalid("another file failed"))
        })
        .on_saved(|_| panic!("on_saved is only for a fully successful group"))])
    })
    .unwrap();
    assert_eq!(report.failed.len(), 1);
    assert!(!world.is_unsaved(a));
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
fn undo_after_a_backup_removal_and_a_later_failure_needs_a_save_to_restore_the_file() {
    let world = World::new();
    let doc = world.open("a", &[1]);
    edit(&world, doc, 5);
    assert!(world.save().failed.is_empty());
    edit(&world, doc, 9);
    let report = save(&world.cx(), |_| {
        Ok(vec![PendingFile::new("a", vec![doc], vec![path("a.txt")], |files| {
            let path = path("a.txt");
            let review = files.files().review_write(std::slice::from_ref(&path))?;
            let backup = files.remove_reviewed(review, &path)?.unwrap();
            assert_eq!(std::fs::read(backup).unwrap(), b"[5]");
            Err(AppError::conflict("The next file changed"))
        })])
    })
    .unwrap();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.text("a.txt"), None);
    world.edit(|project| project.undo(MAIN));
    assert!(world.is_unsaved(doc));
    assert!(world.save().failed.is_empty());
    assert_eq!(world.text("a.txt").as_deref(), Some("[5]"));
    assert!(!world.is_unsaved(doc));
}

/// One of its files has the new state then, so the state of the last save is in none of them.
#[test]
fn undoing_after_half_a_save_isnt_clean() {
    let half: [fn(&SaveFiles) -> Result<()>; 2] = [
        |_| Err(AppError::invalid("the second file")),
        |files| {
            files.write(&path("second"), b"2")?;
            Err(AppError::invalid("the third file"))
        },
    ];
    for (is_first_written, write) in half.into_iter().enumerate().map(|(i, write)| (i == 0, write)) {
        let world = World::new();
        let a = world.open("a", &[1]);
        edit(&world, a, 5);
        let run = |write: fn(&SaveFiles) -> Result<()>| {
            save(&world.cx(), |_| {
                let mut files = vec![PendingFile::new("second", vec![a], vec![path("second")], write)];
                if is_first_written {
                    files.insert(0, PendingFile::bytes("first", vec![a], path("first"), b"1".to_vec()));
                }
                Ok(files)
            })
            .unwrap()
        };
        assert_eq!(run(write).failed.len(), 1);
        world.edit(|project| project.undo(MAIN));
        assert!(world.is_unsaved(a));
        assert_eq!(run(|_| Ok(())).failed, []);
        assert!(!world.is_unsaved(a));
    }
}

/// The user may have it written after all, so the file may no longer hold the state of the last save.
#[test]
fn undoing_after_a_file_was_held_back_isnt_clean() {
    let world = World::new();
    let a = world.open("a", &[1]);
    edit(&world, a, 5);
    world.while_writing(|_| Err(AppError::new(ErrorCode::Held, "the game can't load it")));
    assert_eq!(world.save().failed.len(), 1);
    world.edit(|project| project.undo(MAIN));
    assert!(world.is_unsaved(a));
    world.while_writing(|_| Ok(()));
    assert_eq!(world.save().failed, []);
    assert!(!world.is_unsaved(a));
}

#[test]
fn undoing_after_a_save_that_wrote_nothing_is_clean() {
    let world = World::new();
    let a = world.open("a", &[1]);
    edit(&world, a, 5);
    world.while_writing(|_| Err(AppError::invalid("too large")));
    assert_eq!(world.save().failed.len(), 1);
    assert!(world.is_unsaved(a));
    world.edit(|project| project.undo(MAIN));
    assert!(!world.is_unsaved(a));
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

#[test]
fn a_complete_save_during_a_read_cannot_install_old_contents() {
    let world = World::new();
    let a = world.open("a", &[1]);
    let path = world.folder.join("project/a.txt");
    std::fs::write(&path, "[1]").unwrap();
    let mut reads = 0;
    let got = load_current(
        &world.cx(),
        || {
            reads += 1;
            let contents = std::fs::read_to_string(&path)?;
            if reads < 3 {
                edit(&world, a, reads + 1);
                assert_eq!(world.save().saved, ["a"]);
            }
            if reads == 2 {
                return Err(AppError::invalid("two halves of a file from different saves"));
            }
            Ok(contents)
        },
        |project, value| {
            assert!(!project.is_saving());
            Ok(value)
        },
    )
    .unwrap();
    assert_eq!(got, "[3]");
    assert_eq!(reads, 3);
}

#[test]
fn waiting_for_saves_and_a_clean_save_do_not_force_a_second_read() {
    let world = World::new();
    let _ = world.open("a", &[1]);
    let mut reads = 0;
    load_current(
        &world.cx(),
        || {
            reads += 1;
            assert_eq!(reads, 1);
            wait_for_saves(&world.cx())?;
            assert!(world.save().saved.is_empty());
            Ok(())
        },
        |_, ()| Ok(()),
    )
    .unwrap();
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
fn an_edit_that_is_saved_with_its_turn_counts_as_saving() {
    let world = World::new();
    let a = world.open("a", &[1]);
    world.take_events();
    let file = path("a.txt");
    let edit_and_look = |project: &mut Project| {
        assert!(project.is_saving(), "a reload now would put the old value back");
        project.execute(MAIN, set("edit", &[a], 5)).map(drop)
    };
    let report = edit_and_save(&world.cx(), edit_and_look, |project| {
        assert!(world.take_events().is_empty(), "the edit must stay locked until its save snapshot is complete");
        Ok(vec![PendingFile::bytes("a", vec![a], file, format!("{:?}", values(project, a)).into_bytes())])
    });
    assert_eq!(report.unwrap().saved, ["a"]);
    assert!(!world.take_events().is_empty(), "the edit should now be visible to other clients");
    assert_eq!(world.text("a.txt").as_deref(), Some("[5]"));
    assert!(!world.is_unsaved(a) && !world.read(|project| project.is_saving()));

    let refused = edit_and_save(&world.cx(), |_| Err(AppError::refused("no")), |_| panic!("nothing to save"));
    assert_eq!(refused.unwrap_err().code, ErrorCode::Refused);
    assert!(!world.read(|project| project.is_saving()), "the turn is given back");
}

/// Whatever happens in whatever order, a document without a mark is as in its file.
#[test]
fn no_mark_means_the_file_is_the_same() {
    fn act(world: &World, docs: &[DocId; 3], dice: &Mutex<u32>, may_save: bool) {
        let roll = |sides: u32| {
            let mut state = dice.lock();
            *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (*state >> 16) % sides
        };
        let history = [MAIN, OTHER][roll(2) as usize];
        let some = |count: u32| {
            let first = roll(3) as usize;
            (0..=roll(count) as usize).map(|n| docs[(first + n) % 3]).collect::<Vec<_>>()
        };
        let any_set = || set("any", &some(3), roll(4) as i32);
        let kind = roll(if may_save { 14 } else { 13 });
        if kind == 13 {
            world.save();
            return;
        }
        let _ = world.host.edit_project(world.id, |project| {
            let step = |steps: Vec<StepInfo>| steps.last().map_or(StepId(0), |step| step.id);
            match kind {
                0..=2 => drop(project.execute(history, any_set())),
                3 | 4 => drop(project.undo(history)),
                5 | 6 => drop(project.redo(history)),
                7 => drop(project.live(history, any_set())),
                8 => drop(project.undo_to(history, step(project.steps(history).undo))),
                9 => drop(project.redo_to(history, step(project.steps(history).redo))),
                10 => {
                    let fails = [Fails::Never, Fails::Error][roll(2) as usize];
                    drop(project.group(history, Description::new("group"), |project| {
                        project.execute(history, any_set())?;
                        let _ = project.trial(|project| project.execute(history, any_set()));
                        project.execute(history, failing(any_set(), fails, Fails::Never))
                    }));
                }
                11 => match roll(3) {
                    0 => drop(project.drop_touching(docs[roll(3) as usize])),
                    1 => drop(project.keep_only(history, &some(2))),
                    _ => {
                        let taken = project.take(history)?;
                        project.execute(history, any_set())?;
                        project.restore(history, taken)?;
                    }
                },
                _ => {
                    let _ = project.trial(|project| project.execute(history, any_set()));
                }
            }
            Ok(())
        });
    }

    for seed in 0..60 {
        let world = Arc::new(World::new());
        let docs = ["a", "b", "c"].map(|name| {
            std::fs::write(world.folder.join("project").join(format!("{name}.txt")), "[1]").unwrap();
            world.open(name, &[1])
        });
        let dice = Arc::new(Mutex::new(seed));
        // The save has no lock then, so edits can come. Some files fail
        let (weak, during) = (Arc::downgrade(&world), dice.clone());
        world.while_writing(move |_| {
            let world = weak.upgrade().unwrap();
            act(&world, &docs, &during, false);
            let fails = *during.lock() >> 29 == 0;
            if fails {
                Err(AppError::invalid("no"))
            } else {
                Ok(())
            }
        });
        for _ in 0..80 {
            act(&world, &docs, &dice, true);
            let is_live = world.host.edit_project(world.id, |project| project.take_back()).is_err();
            assert!(!is_live);
            for (doc, name) in docs.iter().zip(["a", "b", "c"]) {
                let is_same =
                    world.text(&format!("{name}.txt")) == Some(format!("{:?}", world.read(|p| values(p, *doc))));
                assert!(is_same || world.is_unsaved(*doc), "{name}, seed {seed}");
            }
        }
        world.host.shared.update::<WhileWriting, _>(|hook| hook.0 = None);
        world.save();
        assert!(docs.iter().all(|doc| !world.is_unsaved(*doc)));
    }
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
