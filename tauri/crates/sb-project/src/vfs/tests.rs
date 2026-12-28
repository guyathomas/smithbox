//! Saves that fail or are cut off at each of their steps.

use std::fs;

use sb_contract::{Descriptor, ProjectType};

use super::operations::fault::{is_ahead, set, Fault};
use super::*;

#[path = "../../tests/common/mod.rs"]
mod common;
use common::TempFolder;

fn open(folder: &TempFolder) -> (ProjectFiles, Vec<Warning>) {
    let descriptor = Descriptor {
        project_path: folder.path("project").display().to_string(),
        data_path: folder.path("game").display().to_string(),
        project_type: ProjectType::DES,
        ..Descriptor::default()
    };
    let options = OpenOptions { prefer_loose: false, dictionaries: folder.path("none"), text: english() };
    ProjectFiles::open(&descriptor, &options, |_, _| Ok(())).unwrap()
}

fn path(path: &str) -> VfsPath {
    VfsPath::new(path).unwrap()
}

const HEADER: &str = "project/map/a.bhd";
const DATA: &str = "project/map/a.bdt";
const EVERYTHING: WriteOptions = WriteOptions { prev: true, backup: true };

fn project() -> TempFolder {
    let folder = TempFolder::new();
    fs::create_dir_all(folder.path("game")).unwrap();
    folder.put(HEADER, "old header");
    folder.put(DATA, "old data");
    folder.put("project/map/a.bhd.prev", "older header");
    folder.put("project/map/a.bdt.prev", "older data");
    folder
}

fn write(files: &ProjectFiles, options: &WriteOptions) -> Result<()> {
    files.write_pair((&path("/map/a.bhd"), b"new header"), (&path("/map/a.bdt"), b"new data"), options)
}

/// The first word of both files, which has to be the same.
fn state(folder: &TempFolder) -> (String, String) {
    let first = |file| folder.text(file).unwrap().split(' ').next().unwrap().to_owned();
    (first(HEADER), first(DATA))
}

fn leftovers(folder: &TempFolder) -> Vec<String> {
    let is_leftover = |name: &String| name.ends_with(".temp") || name.ends_with(".old") || name.contains("unfinished");
    folder.names("project").into_iter().filter(is_leftover).collect()
}

#[test]
fn a_pair_that_fails_at_any_step_is_all_old_or_all_new() {
    for options in [EVERYTHING, WriteOptions::NO_COPIES] {
        let mut failed = 0;
        for step in 0.. {
            let folder = project();
            let (files, _) = open(&folder);
            set(Fault::Error(step));
            let result = write(&files, &options);
            let was_hit = !is_ahead();
            set(Fault::None);

            let expected = if result.is_ok() { "new" } else { "old" };
            assert_eq!(state(&folder), (expected.to_owned(), expected.to_owned()), "step {step}");
            if result.is_err() {
                failed += 1;
                assert_eq!(folder.text("project/map/a.bhd.prev").unwrap(), "older header", "step {step}");
            }
            // The step that failed may have been the removal of a file
            assert!(leftovers(&folder).len() <= 1, "step {step}: {:?}", leftovers(&folder));
            let (files, warnings) = open(&folder);
            assert_eq!(warnings, [], "step {step}");
            assert_eq!(state(&folder), (expected.to_owned(), expected.to_owned()), "step {step}, opened again");
            write(&files, &options).unwrap();
            assert_eq!(state(&folder).0, "new");
            if !was_hit {
                break;
            }
        }
        assert!(failed >= 6, "{failed}");
    }
}

#[test]
fn a_pair_that_is_cut_off_at_any_step_fits_after_the_next_start() {
    for options in [EVERYTHING, WriteOptions::NO_COPIES] {
        let mut finished = 0;
        for step in 0.. {
            let folder = project();
            let (files, _) = open(&folder);
            set(Fault::End(step));
            let _ = write(&files, &options);
            let was_hit = !is_ahead();
            set(Fault::None);
            // Even now each of them is whole
            let (header, data) = (folder.text(HEADER).unwrap(), folder.text(DATA).unwrap());
            assert!(["old header", "new header"].contains(&header.as_str()), "step {step}: {header}");
            assert!(["old data", "new data"].contains(&data.as_str()), "step {step}: {data}");

            let (_, warnings) = open(&folder);
            let (header_state, data_state) = state(&folder);
            assert_eq!(header_state, data_state, "step {step}");
            finished += warnings.len();
            assert!(
                warnings.iter().all(|w| w.message.contains("now complete: /map/a.bhd, /map/a.bdt")),
                "{warnings:?}"
            );
            assert_eq!(
                warnings.is_empty(),
                header == format!("{header_state} header") && data == format!("{data_state} data")
            );
            assert_eq!(open(&folder).1, [], "step {step}: only once");
            if !was_hit {
                break;
            }
        }
        // Before the first rename and before the second
        assert_eq!(finished, 2);
    }
}

#[test]
fn a_single_file_is_whole_at_any_step() {
    for is_end in [false, true] {
        for step in 0.. {
            let folder = project();
            let (files, _) = open(&folder);
            set(if is_end { Fault::End(step) } else { Fault::Error(step) });
            let result = files.write(&path("/map/a.bhd"), b"new header", &EVERYTHING);
            let was_hit = !is_ahead();
            set(Fault::None);
            let expected = if result.is_ok() { "new header" } else { "old header" };
            assert_eq!(folder.text(HEADER).unwrap(), expected, "step {step}");
            for (name, data) in folder.tree("project") {
                // Whatever has its final name is complete
                if !name.ends_with(".temp") && !name.ends_with(".old") {
                    assert!([10, 12, 8].contains(&data.len()), "step {step}: {name}");
                }
            }
            if !was_hit {
                break;
            }
        }
    }
}

#[test]
fn a_pair_that_cannot_be_put_back_is_finished_by_the_next_start() {
    let mut half = 0;
    for step in 0..40 {
        let folder = project();
        fs::remove_file(folder.path(DATA)).unwrap();
        let (files, _) = open(&folder);
        // The data can't be replaced, because a folder has its name
        fs::create_dir(folder.path(DATA)).unwrap();
        set(Fault::Error(step));
        let error = write(&files, &WriteOptions::NO_COPIES).unwrap_err();
        set(Fault::None);
        if !error.message.starts_with("Only some") {
            assert_eq!(folder.text(HEADER).unwrap(), "old header", "step {step}");
            continue;
        }
        half += 1;
        assert_eq!(folder.text(HEADER).unwrap(), "new header");
        let old = leftovers(&folder).into_iter().find(|name| name.ends_with(".old")).unwrap();
        assert_eq!(folder.text(&format!("project/{old}")).unwrap(), "old header");

        fs::remove_dir(folder.path(DATA)).unwrap();
        assert_eq!(open(&folder).1.len(), 1);
        assert_eq!(state(&folder), ("new".to_owned(), "new".to_owned()));
        assert_eq!(leftovers(&folder), [""; 0]);
    }
    assert_eq!(half, 1);
}

/// Cuts a pair off between its two renames.
fn cut_in_half(folder: &TempFolder) {
    for step in 0.. {
        let (files, _) = open(folder);
        set(Fault::End(step));
        let _ = write(&files, &WriteOptions::NO_COPIES);
        set(Fault::None);
        if state(folder) == ("new".to_owned(), "old".to_owned()) {
            return;
        }
        open(folder);
        for (file, data) in [(HEADER, "old header"), (DATA, "old data")] {
            folder.put(file, data);
        }
    }
}

#[test]
fn a_cut_off_save_does_not_replace_files_that_were_changed_since() {
    let folder = project();
    cut_in_half(&folder);
    folder.put(DATA, "made by another program");
    let (_, warnings) = open(&folder);
    assert_eq!(folder.text(DATA).unwrap(), "made by another program");
    assert!(warnings[0].message.contains("may not fit together: /map/a.bhd, /map/a.bdt"), "{warnings:?}");

    // Once both are saved again there is nothing to say
    let (files, _) = open(&folder);
    write(&files, &WriteOptions::NO_COPIES).unwrap();
    assert_eq!(open(&folder).1, []);
    assert_eq!(state(&folder), ("new".to_owned(), "new".to_owned()));
}

#[test]
fn a_save_that_another_program_is_making_is_left_alone() {
    let folder = project();
    cut_in_half(&folder);
    let name = folder.names("project").into_iter().find(|name| name.contains("unfinished")).unwrap();
    let running = fs::File::open(folder.path(&format!("project/{name}"))).unwrap();
    running.lock().unwrap();
    assert_eq!(open(&folder).1, []);
    assert_eq!(state(&folder), ("new".to_owned(), "old".to_owned()));
    drop(running);
    assert_eq!(open(&folder).1.len(), 1);
}

#[test]
fn a_damaged_or_foreign_list_of_a_save_changes_nothing() {
    let id = "0123abcd";
    let outside = r#"[{"path":"/../secret","before":null,"after":{"size":1,"time":1}}]"#;
    for list in ["", "[{", outside] {
        let folder = project();
        folder.put("secret", "x");
        folder.put(&format!("secret.{id}.temp"), "y");
        folder.put(&format!("project/.smithbox/unfinished-save-{id}.json"), list);
        assert_eq!(open(&folder).1, []);
        assert_eq!(folder.text("secret").unwrap(), "x");
        assert_eq!(state(&folder), ("old".to_owned(), "old".to_owned()));
    }
}

#[test]
fn both_files_of_demons_souls_are_written_or_neither() {
    let compressed = sb_containers::compress(b"new", sb_containers::DcxType::DcxDflt10000_24_9).unwrap();
    for step in 0.. {
        let folder = project();
        folder.put("project/map/m.bin", "old");
        folder.put("project/map/m.bin.dcx", "old");
        let (files, _) = open(&folder);
        set(Fault::Error(step));
        let result = files.write(&path("map/m.bin.dcx"), &compressed, &EVERYTHING);
        let was_hit = !is_ahead();
        set(Fault::None);
        assert_eq!(
            folder.text("project/map/m.bin").unwrap(),
            if result.is_ok() { "new" } else { "old" },
            "step {step}"
        );
        let expected = if result.is_ok() { compressed.as_slice() } else { b"old" };
        assert_eq!(fs::read(folder.path("project/map/m.bin.dcx")).unwrap(), expected, "step {step}");
        if !was_hit {
            break;
        }
    }
}

#[test]
fn removing_leftovers_takes_only_what_saves_left() {
    let folder = TempFolder::new();
    let names = [
        "a.bin",
        "a.bin.0123abcd.temp",
        "a.bin.0123abcd.old",
        "a.bin.prev",
        "a.bin.temp",
        "b.bin.0123abcd.temp",
        "a.bin.12.temp",
    ];
    names.iter().for_each(|name| folder.put(name, "x"));
    journal::remove_leftovers(&folder.path("a.bin"), std::time::Duration::from_secs(3600));
    assert_eq!(folder.names("").len(), names.len());
    journal::remove_leftovers(&folder.path("a.bin"), std::time::Duration::ZERO);
    assert_eq!(folder.names(""), ["a.bin", "a.bin.12.temp", "a.bin.prev", "a.bin.temp", "b.bin.0123abcd.temp"]);
}

#[test]
fn a_part_of_a_file_can_be_read() {
    let folder = project();
    folder.put("game/map/b.bin", "0123456789");
    let files = open(&folder).0;
    let read = |file: &str, offset, length| files.fs().try_read_part(&path(file), offset, length);
    assert_eq!(read("/map/a.bdt", 4, 4).unwrap().unwrap(), b"data");
    assert_eq!(read("/map/b.bin", 0, 10).unwrap().unwrap(), b"0123456789");
    assert_eq!(read("/map/c.bin", 0, 1).unwrap(), None);
    assert!(read("/map/b.bin", 5, 6).is_err());
}

#[test]
fn texts_get_their_arguments() {
    let text = english();
    assert_eq!(text("VFS_Read_Failed", &["{1}", "why"]), "Couldn't read {1}: why");
    assert_eq!(text("PROJECT_Setup_Archive_Skipped", &["x"]), "PROJECT_Setup_Archive_Skipped x");
}

#[test]
fn publish_new_never_waits_or_replaces_an_existing_file() {
    let folder = project();
    let (files, _) = open(&folder);
    let name = path("/Map/sub/new.bdt");
    assert!(files.stage_new(&path("/MAP/a.bhd"), b"x").is_err());
    let new = files.stage_new(&name, b"new").unwrap();
    let reservation = files.reserve(std::slice::from_ref(&name));
    assert!(new.commit().is_err());
    drop(reservation);
    let new = files.stage_new(&name, b"new").unwrap();
    folder.put("project/map/sub/New.bdt", "existing");
    assert!(new.commit().is_err());
    assert_eq!(&*files.fs().read(&name).unwrap(), b"existing");
    let other = path("/Map/sub/other.bdt");
    files.stage_new(&other, b"added").unwrap().commit().unwrap();
    assert_eq!(folder.text("project/map/sub/other.bdt").unwrap(), "added");
}
