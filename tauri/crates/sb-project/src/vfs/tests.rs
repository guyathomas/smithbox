//! Saves that fail or are cut off at each of their steps.

use std::fs;

use sb_contract::{Descriptor, ProjectType};

use super::operations::fault::{is_ahead, set, Fault};
use super::*;

#[path = "../../tests/common/mod.rs"]
mod common;
mod guarded;
use common::TempFolder;

fn open(folder: &TempFolder) -> (ProjectFiles, Vec<Warning>) {
    open_with_game(folder, "game")
}

fn open_with_game(folder: &TempFolder, game: &str) -> (ProjectFiles, Vec<Warning>) {
    let descriptor = Descriptor {
        project_path: folder.path("project").display().to_string(),
        data_path: folder.path(game).display().to_string(),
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

#[cfg(unix)]
#[test]
fn project_libraries_reject_links_even_with_different_case_or_a_missing_leaf() {
    let folder = project();
    let (files, _) = open(&folder);
    use std::os::unix::fs::symlink;
    symlink(folder.path("game"), folder.path("project/map/External")).unwrap();
    symlink(folder.path(HEADER), folder.path("project/map/link.json")).unwrap();
    symlink(folder.path("project/map"), folder.path("project/map/Self")).unwrap();
    for name in ["MAP/external", "map/EXTERNAL/foo.json", "map/link.json", "map/self"] {
        assert!(files.check_unlinked(&path(name)).is_err(), "{name}");
    }
    files.check_unlinked(&path("map")).unwrap();
    files.check_unlinked(&path("MAP/A.BHD")).unwrap();
    files.check_unlinked(&path("MAP/New/Sub/Name.json")).unwrap();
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
fn copying_an_older_file_keeps_its_time_and_contents_in_every_backup() {
    use std::time::{Duration, UNIX_EPOCH};

    let folder = project();
    let time = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options().write(true).open(folder.path(HEADER)).unwrap().set_modified(time).unwrap();
    let (files, _) = open_with_game(&folder, "project");
    files.write(&path("map/a.bhd"), b"new header", &EVERYTHING).unwrap();

    assert_eq!(folder.text(HEADER).as_deref(), Some("new header"));
    let dated = folder.names("project/.backup");
    assert_eq!(dated.len(), 1);
    for backup in [
        folder.path("project/.backup").join(&dated[0]),
        folder.path("project/map/a.bhd.bak"),
        folder.path("project/map/a.bhd.prev"),
    ] {
        assert_eq!(fs::read(&backup).unwrap(), b"old header");
        assert_eq!(backup.metadata().unwrap().modified().unwrap(), time);
    }
    assert!(leftovers(&folder).is_empty());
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
fn raw_des_fx_binders_mirror_only_valid_reviewed_fx_files() {
    use sb_containers::{write_file, Bnd3, Bnd4, DcxType};
    let bnd3 = write_file(&Bnd3::default(), DcxType::None).unwrap();
    let bnd4 = write_file(&Bnd4::default(), DcxType::None).unwrap();
    for (name, data, reviewed, mirrored) in [
        ("sfx/a.ffxbnd", bnd3.as_slice(), true, true),
        ("SFX/B.FFXBND", &bnd4, true, true),
        ("sfx/c.ffxbnd", &bnd3, false, false),
        ("sfx/d.ffxbnd", b"BND3bad", true, false),
        ("sfx/e.ffxbnd", b"BND4bad", true, false),
        ("sfx/f.bin", &bnd4, true, false),
        ("map/g.ffxbnd", &bnd3, true, false),
    ] {
        let folder = project();
        let packed = format!("{name}.dcx");
        folder.put(&format!("project/{packed}"), "old");
        folder.put(&format!("project/{name}"), "old");
        let (files, _) = open(&folder);
        let target = path(&packed);
        if reviewed {
            let review = files.review_write(std::slice::from_ref(&target)).unwrap();
            files.write_reviewed(review, &[(&target, data)], &EVERYTHING).unwrap();
        } else {
            files.write(&target, data, &EVERYTHING).unwrap();
        }
        assert_eq!(fs::read(folder.path(&format!("project/{packed}"))).unwrap(), data);
        let other = fs::read(folder.path(&format!("project/{name}"))).unwrap();
        assert_eq!(other, if mirrored { data } else { b"old" }, "{name}");
    }
}

#[test]
fn raw_des_fx_binders_preserve_an_independent_plain_copy_and_recover_both_elsewhere() {
    let folder = project();
    let plain = "sfx/a.ffxbnd";
    let packed = "sfx/a.ffxbnd.dcx";
    folder.put(&format!("project/{packed}"), "old");
    folder.put(&format!("project/{plain}"), "external");
    let (files, _) = open(&folder);
    let data = sb_containers::write_file(&sb_containers::Bnd3::default(), sb_containers::DcxType::None).unwrap();
    let target = path(packed);
    let write = || {
        let review = files.review_write(std::slice::from_ref(&target)).unwrap();
        files.write_reviewed(review, &[(&target, &data)], &EVERYTHING)
    };
    assert_eq!(write().unwrap_err().code, ErrorCode::Conflict);
    files.redirect_writes(&folder.path("recovery")).unwrap();
    write().unwrap();
    for name in [plain, packed] {
        assert_eq!(fs::read(folder.path(&format!("recovery/{name}"))).unwrap(), data);
    }
    assert_eq!(folder.text(&format!("project/{packed}")).unwrap(), "old");
    assert_eq!(folder.text(&format!("project/{plain}")).unwrap(), "external");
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

#[test]
fn new_map_pieces_reserve_both_forms_without_changing_ordinary_ds3_saves() {
    let folder = project();
    folder.put("none/DarkSouls3Dictionary.txt", "");
    let descriptor = Descriptor {
        project_path: folder.path("project").display().to_string(),
        data_path: folder.path("game").display().to_string(),
        project_type: ProjectType::DS3,
        ..Descriptor::default()
    };
    let options = OpenOptions { prefer_loose: true, dictionaries: folder.path("none"), text: english() };
    let (files, _) = ProjectFiles::open(&descriptor, &options, |_, _| Ok(())).unwrap();
    let plain = path("/map/m10_00_00_00/m10_00_00_00_000001.mapbnd");
    let packed = plain.with_suffix(".dcx").unwrap();
    let staged = files.stage_new(&packed, b"packed").unwrap();
    let other = files.reserve(std::slice::from_ref(&plain));
    assert!(staged.commit().is_err());
    drop(other);
    let staged = files.stage_new(&packed, b"packed").unwrap();
    files.write_new(&plain, b"plain").unwrap();
    assert!(staged.commit().is_err());
    assert!(files.write_new(&packed, b"packed").is_err());
    assert!(!files.fs().exists(&packed));
    assert_eq!(&*files.fs().read(&plain).unwrap(), b"plain");
    let model = path("/MAP/sub/M00001.FLVER");
    let compressed = model.with_suffix(".DCX").unwrap();
    files.write(&compressed, b"model", &EVERYTHING).unwrap();
    assert!(!files.fs().exists(&model));
    assert!(files.stage_new(&model, b"other").is_err());
}

#[test]
fn new_companions_revalidate_the_whole_set_and_back_out_if_lineage_fails() {
    let folder = project();
    let (files, _) = open(&folder);
    let a = path("/map/model.objbnd.dcx");
    let b = path("/map/other.tpf.dcx");
    let stage = || vec![files.stage_new(&a, b"model").unwrap(), files.stage_new(&b, b"texture").unwrap()];
    let set = stage();
    let reservation = files.reserve(std::slice::from_ref(&b));
    assert!(NewProjectFile::commit_group(set, || panic!()).is_err());
    assert!(!files.fs().exists(&a));
    drop(reservation);
    let lost = NewProjectFile::commit_group(stage(), || {
        assert!(files.fs().exists(&a) && files.fs().exists(&b));
        Err(sb_contract::AppError::conflict("Simulated metadata write failure"))
    });
    assert!(lost.is_err());
    assert!(!files.fs().exists(&a) && !files.fs().exists(&b));
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = NewProjectFile::commit_group(stage(), || panic!("metadata step panicked"));
    }));
    assert_eq!(panic.unwrap_err().downcast_ref::<&str>(), Some(&"metadata step panicked"));
    assert!(!files.fs().exists(&a) && !files.fs().exists(&b));
    let set = stage();
    folder.put("project/map/Other.tpf.dcx", "existing");
    assert!(NewProjectFile::commit_group(set, || panic!()).is_err());
    assert!(!files.fs().exists(&a));
    assert_eq!(&*files.fs().read(&b).unwrap(), b"existing");
}

#[cfg(unix)]
#[test]
fn grouped_publication_rejects_a_moved_folder_even_with_the_original_temporary() {
    use std::os::unix::fs::symlink;
    let folder = project();
    let (files, _) = open(&folder);
    let first = path("/map/first.bin");
    let later = path("/map/nested/later.bin");
    let group = vec![files.stage_new(&first, b"one").unwrap(), files.stage_new(&later, b"two").unwrap()];
    let nested = folder.path("project/map/nested");
    let outside = folder.path("outside");
    let result = NewProjectFile::commit_group_with(
        group,
        |name| {
            if *name == later {
                assert_eq!(folder.text("project/map/first.bin").as_deref(), Some("one"));
                fs::rename(&nested, &outside)?;
                symlink(&outside, &nested)?;
            }
            Ok(())
        },
        || panic!("metadata must not be committed"),
    );
    assert!(result.is_err());
    assert_eq!(fs::read_link(&nested).unwrap(), outside);
    assert!(!outside.join("later.bin").exists());
    assert!(!files.project().exists(&first));
    assert!(folder.names("project/.backup").iter().any(|name| name.ends_with("map/first.bin")));
    assert!(files.try_reserve(&[first, later]).is_some());
}

#[test]
fn grouped_publication_rejects_a_plain_twin_added_after_the_first_publish() {
    let folder = project();
    let (files, _) = open(&folder);
    let first = path("/map/first.bin");
    let later = path("/map/later.flver.dcx");
    let group = vec![files.stage_new(&first, b"one").unwrap(), files.stage_new(&later, b"two").unwrap()];
    let result = NewProjectFile::commit_group_with(
        group,
        |name| {
            if *name == later {
                assert_eq!(folder.text("project/map/first.bin").as_deref(), Some("one"));
                folder.put("project/map/Later.flver", "external");
            }
            Ok(())
        },
        || panic!("metadata must not be committed"),
    );
    assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Conflict);
    assert_eq!(folder.text("project/map/Later.flver").as_deref(), Some("external"));
    assert!(!files.project().exists(&first) && !files.project().exists(&later));
}

#[test]
fn grouped_rollback_keeps_another_writers_file_but_backs_up_our_companion() {
    for panics in [false, true] {
        let folder = project();
        let (files, _) = open(&folder);
        let new = path("/map/thing.bin");
        let companion = path("/map/other.bin");
        let group = vec![files.stage_new(&companion, b"own").unwrap(), files.stage_new(&new, b"one").unwrap()];
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            NewProjectFile::commit_group(group, || {
                // Same length and name, different file. Leave the original alongside it.
                fs::rename(folder.path("project/map/thing.bin"), folder.path("project/map/previous.bin"))?;
                folder.put("project/map/thing.bin", "two");
                assert!(!panics, "metadata failed");
                Err(sb_contract::AppError::conflict("metadata failed"))
            })
        }));
        assert_eq!(result.is_err(), panics);
        if let Ok(error) = result {
            assert_eq!(error.unwrap_err().code, sb_contract::ErrorCode::Conflict);
        }
        assert_eq!(folder.text("project/map/thing.bin").as_deref(), Some("two"));
        assert_eq!(folder.text("project/map/previous.bin").as_deref(), Some("one"));
        assert!(!files.fs().exists(&companion));
        assert!(files.try_reserve(&[new, companion]).is_some());
    }
}

#[cfg(unix)]
#[test]
fn grouped_rollback_leaves_a_replaced_folder_or_backup_link_alone() {
    use std::os::unix::fs::symlink;
    for entry in ["project/map/nested", "project/.backup"] {
        let folder = project();
        let (files, _) = open(&folder);
        let file = path("/map/nested/thing.bin");
        let staged = files.stage_new(&file, b"model").unwrap();
        folder.put("outside/thing.bin", "other");
        let result = NewProjectFile::commit_group(vec![staged], || {
            let original = folder.path(entry);
            if original.exists() {
                fs::rename(&original, folder.path("previous"))?;
            }
            symlink(folder.path("outside"), &original)?;
            Err(sb_contract::AppError::conflict("metadata failed"))
        });
        assert!(result.is_err());
        assert_eq!(folder.text("outside/thing.bin").as_deref(), Some("other"));
        assert_eq!(fs::read_dir(folder.path("outside")).unwrap().count(), 1);
        let model = if entry == "project/.backup" { "project/map/nested/thing.bin" } else { "previous/thing.bin" };
        assert_eq!(folder.text(model).as_deref(), Some("model"));
    }
}

#[test]
fn grouped_writes_reject_duplicate_names_before_touching_the_project() {
    let folder = project();
    let (files, _) = open(&folder);
    files.write_all(&[], &EVERYTHING).unwrap();
    let first = path("/map/a.bhd");
    let extra = path("/map/extra");
    for other in [r"MAP\A.BHD", "/map/a.bhd.prev", "/map/A.Bhd.dcx", "/map/a.bhd/sub"] {
        let other = path(other);
        let result = files.write_all(&[(&first, b"new header"), (&extra, b"extra"), (&other, b"other")], &EVERYTHING);
        assert!(result.is_err(), "{other}");
        assert_eq!(folder.text(HEADER).as_deref(), Some("old header"));
        assert_eq!(folder.text("project/map/a.bhd.prev").as_deref(), Some("older header"));
        assert!(!files.project().exists(&extra));
    }
    assert!(leftovers(&folder).is_empty());
}

#[test]
fn grouped_writes_cannot_use_a_backup_as_a_folder() {
    for (game, suffix) in [("game", "prev"), ("project", "bak")] {
        let folder = project();
        folder.put("project/map/existing", "original");
        let (files, _) = open_with_game(&folder, game);
        let file = path("/map/existing");
        for name in ["existing", "EXISTING"] {
            let other = path(&format!("/map/{name}.{suffix}/child"));
            let result = files.write_all(&[(&file, b"new"), (&other, b"child")], &EVERYTHING);
            assert_eq!(result.unwrap_err().code, ErrorCode::Conflict, "{other}");
            assert_eq!(folder.text("project/map/existing").as_deref(), Some("original"));
            assert!(!folder.path(&format!("project/map/{name}.{suffix}")).exists());
            assert!(leftovers(&folder).is_empty());
        }
        let other = path(&format!("/map/existing.{suffix}/child"));
        files.write_all(&[(&file, b"new"), (&other, b"child")], &WriteOptions::NO_COPIES).unwrap();
        assert_eq!(folder.text("project/map/existing").as_deref(), Some("new"));
        assert_eq!(folder.text(&format!("project/map/existing.{suffix}/child")).as_deref(), Some("child"));
    }
}

#[test]
fn a_group_of_new_and_existing_files_shares_a_recovery_journal() {
    for step in 0.. {
        let folder = project();
        let (files, _) = open(&folder);
        let header = path("/map/a.bhd");
        let data = path("/map/a.bdt");
        let extra = path("/mesh/b");
        let manifest = path("/.smithbox/port/DS3_ER.json");
        let values: &[(&VfsPath, &[u8])] =
            &[(&header, b"new header"), (&extra, b"model"), (&data, b"new data"), (&manifest, b"{}")];
        set(Fault::Error(step));
        let result = files.write_all(values, &EVERYTHING);
        let was_hit = !is_ahead();
        set(Fault::None);
        let (files, warnings) = open(&folder);
        assert_eq!(warnings, [], "step {step}");
        let expected = if result.is_ok() { "new" } else { "old" };
        assert_eq!(state(&folder), (expected.into(), expected.into()), "step {step}");
        assert_eq!(files.project().exists(&extra), result.is_ok(), "step {step}");
        assert_eq!(files.project().exists(&manifest), result.is_ok(), "step {step}");
        if !was_hit {
            assert!(result.is_ok());
            break;
        }
    }
}

#[test]
fn split_reads_hold_both_files_and_reuse_a_saves_reservation() {
    let folder = project();
    let (files, _) = open(&folder);
    let header = path("/map/a.bhd");
    let data = path("/map/a.bdt");
    let read = || {
        files.read_pair(&header, &data, |file| {
            assert!(files.try_reserve(std::slice::from_ref(&header)).is_none());
            assert!(files.try_reserve(std::slice::from_ref(&data)).is_none());
            files.fs().read(file)
        })
    };
    let [first, second] = read().unwrap();
    assert_eq!(&*first, b"old header");
    assert_eq!(&*second, b"old data");
    let save = files.reserve(std::slice::from_ref(&header));
    let other = files.reserve(std::slice::from_ref(&data));
    // A nested reader can't wait for another save that may need the header.
    assert!(save.run(read).is_err());
    drop(other);
    assert_eq!(save.run(read).unwrap(), [first, second]);
    drop(save);
    assert!(files.try_reserve(&[header, data]).is_some());
}

#[test]
fn reserving_a_group_under_a_project_lock_never_waits_or_partially_acquires() {
    let folder = project();
    let (files, _) = open(&folder);
    let paths = [path("/map/b"), path("/map/A.BHD.dcx")];
    let header = files.reserve(&[path("/map/a.bhd")]);
    assert!(files.try_reserve(&paths).is_none());
    assert!(files.try_reserve(&paths[..1]).is_some());
    drop(header);
    let group = files.try_reserve(&paths).unwrap();
    assert!(files.try_reserve(&[path("/map/a.bhd")]).is_none());
    let values: &[(&VfsPath, &[u8])] = &[(&paths[0], b"x"), (&paths[1], b"new")];
    group.run(|| files.write_all(values, &EVERYTHING)).unwrap();
    drop(group);
    assert_eq!(&*files.fs().read(&paths[1]).unwrap(), b"new");
}
