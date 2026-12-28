//! Interleave a second writer at the hooks used by real VFS writes and renames.
use super::operations::fault::on_replace;
use super::*;

#[test]
fn new_files_do_not_switch_to_a_replacement_project_folder() {
    let folder = project();
    let (files, _) = open(&folder);
    let root = folder.path("project");
    fs::rename(&root, folder.path("former")).unwrap();
    fs::create_dir(&root).unwrap();
    let error = files.write_new(&path("map/new.bin"), b"data").unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert!(folder.names("project").is_empty());
}

#[cfg(unix)]
#[test]
fn a_stable_project_alias_is_valid_but_moving_the_root_with_its_temporary_is_not() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let root = folder.path("project");
    let real = folder.path("real");
    fs::rename(&root, &real).unwrap();
    symlink(&real, &root).unwrap();
    let (files, _) = open(&folder);
    files.write_new(&path("map/first.bin"), b"first").unwrap();
    let staged = files.stage_new(&path("map/second.bin"), b"second").unwrap();
    let moved = folder.path("moved");
    fs::rename(&real, &moved).unwrap();
    symlink(&moved, &real).unwrap();
    assert_eq!(staged.commit().unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(folder.text("moved/map/first.bin").as_deref(), Some("first"));
    assert!(!folder.path("moved/map/second.bin").exists());
}

#[test]
#[cfg(unix)]
fn stable_project_alias_removal_keeps_a_relative_link_in_backup() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let (files, _) = open(&folder);
    folder.put("game/model", "game");
    let link = folder.path("project/model");
    symlink("../game/model", &link).unwrap();
    let backup = files.remove(&path("model")).unwrap().unwrap();
    assert!(!link.is_symlink());
    assert_eq!(fs::read_link(&backup).unwrap(), std::path::Path::new("../game/model"));
    assert_eq!(folder.text("game/model").as_deref(), Some("game"));
}

#[test]
#[cfg(unix)]
fn stable_project_alias_is_restored_as_a_link_on_failed_group_save() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let (files, _) = open(&folder);
    folder.put("game/model", "game");
    let link = folder.path("project/model");
    symlink("../game/model", &link).unwrap();
    let last = folder.path("project/last");
    on_replace(move |target| {
        if target == last {
            fs::write(&last, b"other").unwrap();
        }
    });
    let result = files.write_all(&[(&path("model"), b"new"), (&path("last"), b"last")], &WriteOptions::NO_COPIES);
    set(Fault::None);
    assert!(result.is_err());
    assert_eq!(fs::read_link(&link).unwrap(), std::path::Path::new("../game/model"));
    assert_eq!(folder.text("game/model").as_deref(), Some("game"));
    assert_eq!(folder.text("project/last").as_deref(), Some("other"));
}

#[test]
fn writes_recheck_the_selected_file_and_parent_after_validation() {
    for existing in [true, false] {
        let folder = project();
        let (files, _) = open(&folder);
        let map = folder.path("project/map");
        let moved = folder.path("saved");
        files.before_write(move |_| {
            if existing {
                fs::write(map.join("a.bhd"), b"other edit")?;
            } else {
                fs::rename(&map, &moved)?;
                fs::create_dir(&map)?;
            }
            Ok(())
        });
        let target = if existing { "map/a.bhd" } else { "map/new.bin" };
        assert!(files.write(&path(target), b"stale", &EVERYTHING).is_err());
        if existing {
            assert_eq!(folder.text(HEADER).as_deref(), Some("other edit"));
        } else {
            assert_eq!(folder.text("saved/a.bhd").as_deref(), Some("old header"));
            assert!(!folder.path("project/map/new.bin").exists());
        }
        assert!(!folder.path("project/.backup").exists());
    }
}

#[cfg(unix)]
#[test]
fn a_validation_hook_cannot_redirect_a_save_to_the_game() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let (files, _) = open(&folder);
    folder.put("game/a.bhd", "game");
    let game = folder.path("game");
    let map = folder.path("project/map");
    let moved = folder.path("saved");
    files.before_write(move |_| {
        fs::rename(&map, &moved)?;
        symlink(&game, &map)?;
        Ok(())
    });
    assert!(write(&files, &EVERYTHING).is_err());
    assert_eq!(folder.text("saved/a.bhd").as_deref(), Some("old header"));
    assert_eq!(folder.text("game/a.bhd").as_deref(), Some("game"));
    assert_eq!(folder.names("game"), ["a.bhd"]);
}

#[cfg(unix)]
#[test]
fn ordinary_saves_accept_stable_links_without_writing_to_a_separate_game() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let (files, _) = open(&folder);
    folder.put("game/a.bhd", "game");
    fs::rename(folder.path("project/map"), folder.path("shared")).unwrap();
    symlink(folder.path("shared"), folder.path("project/map")).unwrap();
    write(&files, &EVERYTHING).unwrap();
    assert_eq!(folder.text("shared/a.bhd").as_deref(), Some("new header"));
    assert_eq!(folder.text("shared/a.bhd.prev").as_deref(), Some("old header"));

    // Replacing a leaf link creates a local copy, like C# File.Move.
    symlink(folder.path("game/a.bhd"), folder.path("project/leaf")).unwrap();
    files.write(&path("leaf"), b"local", &EVERYTHING).unwrap();
    assert_eq!(folder.text("project/leaf").as_deref(), Some("local"));
    assert_eq!(folder.text("project/leaf.prev").as_deref(), Some("game"));

    // A directory redirect would instead replace the game file itself.
    symlink(folder.path("game"), folder.path("project/external")).unwrap();
    let target = path("external/a.bhd");
    assert!(files.write(&target, b"local", &EVERYTHING).is_err());
    assert!(files.remove(&target).is_err());
    assert_eq!(folder.text("game/a.bhd").as_deref(), Some("game"));
}

#[test]
fn rollback_keeps_an_external_edit_but_restores_other_companions() {
    let folder = project();
    let (files, _) = open(&folder);
    let first = folder.path(HEADER);
    let last = folder.path("project/last");
    on_replace(move |target| {
        if target == last {
            fs::write(&first, b"external edit").unwrap();
            fs::write(&last, b"racing creator").unwrap();
        }
    });
    let result = files.write_all(
        &[(&path("map/a.bhd"), b"new header"), (&path("map/a.bdt"), b"new data"), (&path("last"), b"last")],
        &WriteOptions::NO_COPIES,
    );
    set(Fault::None);
    assert!(result.is_err());
    assert_eq!(folder.text(HEADER).as_deref(), Some("external edit"));
    assert_eq!(folder.text(DATA).as_deref(), Some("old data"));
    assert_eq!(folder.text("project/last").as_deref(), Some("racing creator"));
}

#[cfg(unix)]
#[test]
fn rollback_and_later_recovery_never_follow_a_moved_parent() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let (files, _) = open(&folder);
    let map = folder.path("project/map");
    let moved = folder.path("moved");
    let last = folder.path("project/last");
    on_replace(move |target| {
        if target == last {
            fs::rename(&map, &moved).unwrap();
            // Even both original files under the old spelling no longer authorize a rollback.
            symlink(&moved, &map).unwrap();
            fs::write(&last, b"external").unwrap();
        }
    });
    let result =
        files.write_all(&[(&path("map/a.bhd"), b"new header"), (&path("last"), b"new file")], &WriteOptions::NO_COPIES);
    set(Fault::None);
    assert!(result.is_err());
    assert_eq!(folder.text("moved/a.bhd").as_deref(), Some("new header"));
    assert_eq!(folder.text("project/last").as_deref(), Some("external"));
    let before = folder.tree("moved");
    assert_eq!(open(&folder).1.len(), 1);
    assert_eq!(folder.tree("moved"), before);
}

#[test]
fn a_substituted_temporary_is_not_published_or_removed() {
    let folder = project();
    let (files, _) = open(&folder);
    let header = folder.path(HEADER);
    on_replace(move |target| {
        if target == header {
            let tmp = fs::read_dir(header.parent().unwrap())
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path.extension().is_some_and(|ext| ext == "temp"))
                .unwrap();
            fs::rename(&tmp, tmp.with_extension("moved")).unwrap();
            fs::write(&tmp, b"external").unwrap();
        }
    });
    let result = files.write(&path("map/a.bhd"), b"new header", &WriteOptions::NO_COPIES);
    set(Fault::None);
    assert!(result.is_err());
    assert_eq!(folder.text(HEADER).as_deref(), Some("old header"));
    let files = leftovers(&folder);
    assert_eq!(files.len(), 1);
    assert_eq!(folder.text(&format!("project/{}", files[0])).as_deref(), Some("external"));
}

#[cfg(unix)]
#[test]
fn remove_checks_the_plain_twin_before_moving_the_compressed_file() {
    let folder = project();
    let (files, _) = open(&folder);
    folder.put("project/map/m.bin.dcx", "packed");
    std::os::unix::fs::symlink("m.bin", folder.path("project/map/m.bin")).unwrap();
    assert!(files.remove(&path("map/m.bin.dcx")).is_err());
    assert_eq!(folder.text("project/map/m.bin.dcx").as_deref(), Some("packed"));
    assert!(!folder.path("project/.backup").exists());
}

#[test]
fn a_failed_removal_keeps_a_new_file_at_the_original_name() {
    let folder = project();
    let (files, _) = open(&folder);
    folder.put("project/map/m.bin.dcx", "packed");
    folder.put("project/map/m.bin", "plain");
    let map = folder.path("project/map");
    on_replace(move |target| {
        if target.ends_with("m.bin") {
            fs::write(map.join("m.bin.dcx"), b"another writer").unwrap();
            fs::write(map.join("m.bin"), b"revised").unwrap();
        }
    });
    let result = files.remove(&path("map/m.bin.dcx"));
    set(Fault::None);
    assert!(result.is_err());
    assert_eq!(folder.text("project/map/m.bin.dcx").as_deref(), Some("another writer"));
    assert_eq!(folder.text("project/map/m.bin").as_deref(), Some("revised"));
    let backups = folder.tree("project/.backup");
    assert_eq!(backups.len(), 1);
    assert!(backups.values().any(|bytes| bytes.as_slice() == b"packed"));
}

#[test]
fn recovery_rejects_replaced_files_with_matching_length_and_modification_time() {
    for staged in [false, true] {
        let folder = project();
        cut_in_half(&folder);
        let file = if staged {
            let id = folder
                .names("project/.smithbox")
                .into_iter()
                .find_map(|name| name.strip_prefix("unfinished-save-")?.strip_suffix(".json").map(str::to_owned))
                .unwrap();
            journal::temporary(&folder.path(DATA), &id)
        } else {
            folder.path(DATA)
        };
        let time = file.metadata().unwrap().modified().unwrap();
        fs::rename(&file, folder.path("original")).unwrap();
        fs::write(&file, b"external").unwrap();
        fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
        assert_eq!(file.metadata().unwrap().len(), folder.path("original").metadata().unwrap().len());
        assert_eq!(open(&folder).1.len(), 1);
        assert_eq!(fs::read(&file).unwrap(), b"external");
        if staged {
            assert_eq!(folder.text(DATA).as_deref(), Some("old data"));
        }
    }
}

#[cfg(unix)]
#[test]
fn backups_and_recovery_journals_stay_in_the_project() {
    for (name, options) in [(".backup", EVERYTHING), (".smithbox", WriteOptions::NO_COPIES)] {
        let folder = project();
        let (files, _) = open(&folder);
        std::os::unix::fs::symlink(folder.path("game"), folder.path(&format!("project/{name}"))).unwrap();
        assert!(write(&files, &options).is_err());
        assert_eq!(state(&folder), ("old".to_owned(), "old".to_owned()));
        assert!(folder.names("game").is_empty());
    }
}
