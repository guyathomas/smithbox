//! Interleave a second writer at the hooks used by real VFS writes and renames.
use super::operations::fault::on_replace;
use super::*;

#[test]
fn a_reused_name_accepts_its_publication_but_rejects_an_identical_replacement() {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let folder = project();
    let destination = folder.path(HEADER);
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        let times = fs::FileTimes::new().set_created(std::time::SystemTime::UNIX_EPOCH);
        fs::File::options().write(true).open(&destination).unwrap().set_times(times).unwrap();
    }
    fs::remove_file(&destination).unwrap();
    let target = guard::Watched::at(&destination).unwrap();
    let staged = folder.path("project/map/staged");
    let bytes = b"new header";
    fs::write(&staged, bytes).unwrap();
    let source = guard::Watched::at(&staged).unwrap();
    let publication = journal::Publication::new(&source, bytes).unwrap();
    // A journal written before this change stored the entire identity.
    let mut hash = DefaultHasher::new();
    source.regular_identity().unwrap().hash(&mut hash);
    let mut old = serde_json::to_value(&publication).unwrap();
    old["identity"] = hash.finish().into();
    let old: journal::Publication = serde_json::from_value(old).unwrap();
    assert!(old.matches(&source, bytes.len() as u64).unwrap());

    source.install(&target).unwrap();
    let published = source.moved_to(&target).unwrap();
    assert!(publication.matches(&published, bytes.len() as u64).unwrap());

    fs::write(&staged, bytes).unwrap();
    fs::rename(&staged, &destination).unwrap();
    assert!(published.check().is_err());
    assert!(source.moved_to(&target).is_err());
    let other = guard::Watched::at(&destination).unwrap();
    assert!(!publication.matches(&other, bytes.len() as u64).unwrap());
    assert!(!old.matches(&other, bytes.len() as u64).unwrap());
}

#[test]
fn a_save_captures_the_destination_and_plain_twin_before_reading() {
    let folder = project();
    let files = open(&folder).0;
    let target = path("map/a.bhd");
    let review = files.review_save(&target).unwrap();
    folder.put(HEADER, "changed after the initial read");
    let before = folder.tree("project");
    files.before_checked_write(|_, _| panic!("a stale save must not reach the checker"));
    let result = files.write_reviewed(review, &[(&target, b"stale")], &EVERYTHING);
    assert_eq!(result.unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(folder.tree("project"), before);

    let packed = path("map/m.bin.dcx");
    let data = sb_containers::compress(b"new", sb_containers::DcxType::DcxDflt10000_24_9).unwrap();
    let review = files.review_save(&packed).unwrap();
    folder.put("project/map/m.bin", "external");
    let result = files.write_reviewed(review, &[(&packed, &data)], &EVERYTHING);
    assert_eq!(result.unwrap_err().code, ErrorCode::Conflict);
    assert!(!folder.path("project/map/m.bin.dcx").exists());
    assert_eq!(folder.text("project/map/m.bin").as_deref(), Some("external"));
}

#[test]
fn only_the_held_save_can_retry_after_an_obstruction_is_removed() {
    for early in [false, true] {
        let folder = project();
        let files = open(&folder).0;
        let target = path("map/blocked");
        let blocked = folder.path("project/map/blocked");
        fs::create_dir(&blocked).unwrap();
        let original = files.review_save(&target).unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        files.before_checked_write(move |_, check| {
            let WriteCheck::Save(review) = check else { panic!("expected an independent save") };
            send.send(review.clone()).unwrap();
            Err(AppError::new(ErrorCode::Held, "awaiting approval"))
        });
        let publish = |review| files.write_reviewed(review, &[(&target, b"approved")], &EVERYTHING);
        let held = if early { publish(original.clone()) } else { files.write(&target, b"approved", &EVERYTHING) };
        assert_eq!(held.unwrap_err().code, ErrorCode::Held);
        let retry = receive.try_recv().unwrap();
        fs::remove_dir(&blocked).unwrap();
        files.before_checked_write(|_, check| {
            assert!(matches!(check, WriteCheck::Save(_)));
            Ok(())
        });
        assert_eq!(publish(original).unwrap_err().code, ErrorCode::Conflict);
        assert!(!blocked.exists());
        publish(retry.clone()).unwrap();
        assert_eq!(fs::read(&blocked).unwrap(), b"approved");
        assert_eq!(publish(retry).unwrap_err().code, ErrorCode::Conflict);
    }
}

#[test]
fn an_early_save_preserves_backups_and_redirects_without_making_edits_replayable() {
    let folder = project();
    let files = open(&folder).0;
    let target = path("map/a.bhd");
    let review = || files.review_save(&target).unwrap();
    let write = |review| files.write_reviewed(review, &[(&target, b"saved")], &EVERYTHING);
    files.before_checked_write(|_, check| {
        assert!(matches!(check, WriteCheck::Edit));
        Ok(())
    });
    write(files.review_write(std::slice::from_ref(&target)).unwrap()).unwrap();
    assert_eq!(folder.text("project/map/a.bhd.prev").as_deref(), Some("old header"));
    let live = review();
    files.redirect_writes(&folder.path("recovery")).unwrap();
    assert_eq!(write(live).unwrap_err().code, ErrorCode::Conflict);
    let before = folder.tree("project");
    write(review()).unwrap();
    assert_eq!(folder.text("recovery/map/a.bhd").as_deref(), Some("saved"));
    assert_eq!(folder.tree("project"), before);
    assert!(!folder.path("recovery/map/a.bhd.prev").exists());
}

#[test]
fn restoring_a_set_requires_every_reviewed_file_and_keeps_the_originals() {
    let folder = project();
    let (files, _) = open(&folder);
    let paths = [path("map/a.bhd"), path("map/a.bdt")];
    let review = files.review_write(&paths).unwrap();
    folder.put(DATA, "outside");
    let before = folder.tree("project");
    assert_eq!(files.remove_all_reviewed(review, &paths).unwrap_err().code, ErrorCode::Conflict);
    let absent = [paths[0].clone(), path("missing.json")];
    assert!(files.remove_all_reviewed(files.review_write(&absent).unwrap(), &absent).is_err());
    assert_eq!(folder.tree("project"), before);
    let moved = files.remove_all_reviewed(files.review_write(&paths).unwrap(), &paths).unwrap();
    assert_eq!(moved.len(), 2);
    assert_eq!(fs::read(&moved[0]).unwrap(), b"old header");
    assert_eq!(fs::read(&moved[1]).unwrap(), b"outside");
    assert!(folder.text(HEADER).is_none() && folder.text(DATA).is_none());
}

#[test]
fn restoring_a_set_cannot_be_redirected() {
    let folder = project();
    let (files, _) = open(&folder);
    let paths = [path("map/a.bhd"), path("map/a.bdt")];
    let review = files.review_write(&paths).unwrap();
    files.redirect_writes(&folder.path("recovery")).unwrap();
    assert_eq!(files.remove_all_reviewed(review, &paths).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(folder.text(DATA).as_deref(), Some("old data"));
    assert_eq!(folder.text(HEADER).as_deref(), Some("old header"));
}

#[test]
fn a_reviewed_write_keeps_the_whole_group_if_a_file_changed_since_the_read() {
    let folder = project();
    let files = open(&folder).0;
    let paths = [path("map/a.bhd"), path("map/a.bdt")];
    let review = files.review_write(&paths).unwrap();
    folder.put(DATA, "someone else's data");
    let before = folder.tree("project");
    let given: [(&VfsPath, &[u8]); 2] = [(&paths[0], b"new header"), (&paths[1], b"new data")];
    let error = files.write_reviewed(review, &given, &EVERYTHING).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(folder.tree("project"), before);

    let review = files.review_write(&paths).unwrap();
    files.clone().write_reviewed(review, &given, &EVERYTHING).unwrap();
    assert_eq!(state(&folder), ("new".into(), "new".into()));
    assert_eq!(folder.text("project/map/a.bdt.prev").as_deref(), Some("someone else's data"));
}

#[test]
fn a_reviewed_write_stays_with_its_project_path_and_redirect() {
    let folder = project();
    let files = open(&folder).0;
    let reopened = open(&folder).0;
    let file = path("map/a.bhd");
    let review = || files.review_write(std::slice::from_ref(&file)).unwrap();
    let install = |files: &ProjectFiles, review, at: &VfsPath| {
        files.write_reviewed(review, &[(at, b"new")], &WriteOptions::NO_COPIES)
    };
    assert_eq!(install(&reopened, review(), &file).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(install(&files, review(), &path("map/a.bdt")).unwrap_err().code, ErrorCode::Conflict);
    let original = review();
    files.redirect_writes(&folder.path("recovery")).unwrap();
    assert_eq!(install(&files, original, &file).unwrap_err().code, ErrorCode::Conflict);
    assert!(folder.names("recovery").is_empty());
    install(&files, review(), &file).unwrap();
    assert_eq!(folder.text("recovery/map/a.bhd").as_deref(), Some("new"));
    assert_eq!(state(&folder), ("old".into(), "old".into()));
}

#[test]
fn a_reviewed_write_requires_the_recovery_copy_at_publication() {
    let folder = project();
    let files = open(&folder).0;
    let file = path("map/a.bhd");
    let copy = path("map/a.bhd.bak");
    let backup = folder.path("project/map/a.bhd.bak");
    let review = || files.review_write(std::slice::from_ref(&file)).unwrap();
    let mut pending = review();
    assert!(files.protect_copy(&mut pending, &file, b"old header").is_err());
    assert!(files.protect_copy(&mut pending, &copy, b"old header").is_err());
    fs::write(&backup, b"old header").unwrap();
    assert!(files.protect_copy(&mut pending, &copy, b"wrong header").is_err());
    files.protect_copy(&mut pending, &copy, b"old header").unwrap();
    let header = folder.path(HEADER);
    on_replace(move |target| {
        if target == header {
            fs::write(&backup, b"unrelated").unwrap();
        }
    });
    let publish = |pending| files.write_reviewed(pending, &[(&file, b"new header")], &WriteOptions::NO_COPIES);
    let result = publish(pending);
    set(Fault::None);
    assert!(result.is_err());
    assert_eq!(folder.text(HEADER).as_deref(), Some("old header"));
    assert_eq!(folder.text("project/map/a.bhd.bak").as_deref(), Some("unrelated"));
    let mut retry = review();
    folder.put("project/map/a.bhd.bak", "old header");
    files.protect_copy(&mut retry, &copy, b"old header").unwrap();
    publish(retry).unwrap();
    assert_eq!(folder.text(HEADER).as_deref(), Some("new header"));
}

#[cfg(unix)]
#[test]
fn a_recovery_write_never_follows_an_alias_back_to_the_live_project() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let files = open(&folder).0;
    let original = folder.tree("project");
    assert!(files.redirect_writes(&folder.path("project")).is_err());
    symlink("project", folder.path("alias")).unwrap();
    assert!(files.redirect_writes(&folder.path("alias")).is_err());
    assert!(files.redirect_writes(&folder.path("alias/map")).is_err());
    assert!(files.redirect_writes(&folder.path("alias/new")).is_err());
    assert!(!folder.path("project/new").exists());
    files.redirect_writes(&folder.path("recovery")).unwrap();
    symlink("../project/map", folder.path("recovery/map")).unwrap();
    let file = path("map/a.bhd");
    let review = files.review_write(std::slice::from_ref(&file)).unwrap();
    let result = files.write_reviewed(review, &[(&file, b"new header")], &WriteOptions::NO_COPIES);
    assert_eq!(result.unwrap_err().code, ErrorCode::Conflict);
    assert!(files.write(&file, b"new header", &EVERYTHING).is_err());
    assert_eq!(folder.tree("project"), original);
}

#[test]
fn a_reviewed_write_rejects_a_new_or_changed_plain_companion() {
    let dcx = sb_containers::compress(b"new", sb_containers::DcxType::DcxDflt10000_24_9).unwrap();
    for exists in [true, false] {
        let folder = project();
        let files = open(&folder).0;
        let file = path("map/m.bin.dcx");
        folder.put("project/map/m.bin.dcx", "old");
        if exists {
            folder.put("project/map/m.bin", "old");
        }
        let review = || files.review_write(std::slice::from_ref(&file)).unwrap();
        let install = |review| files.write_reviewed(review, &[(&file, &dcx)], &EVERYTHING);
        let earlier = review();
        folder.put("project/map/m.bin", "another writer");
        let before = folder.tree("project");
        assert_eq!(install(earlier).unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(folder.tree("project"), before);
        install(review()).unwrap();
        assert_eq!(folder.text("project/map/m.bin").as_deref(), Some("new"));
        assert_eq!(fs::read(folder.path("project/map/m.bin.dcx")).unwrap(), dcx);
    }
}

#[test]
fn a_reviewed_missing_file_never_follows_a_replacement_parent() {
    let folder = project();
    let files = open(&folder).0;
    let file = path("map/new.bin");
    let review = files.review_write(std::slice::from_ref(&file)).unwrap();
    fs::rename(folder.path("project/map"), folder.path("moved")).unwrap();
    fs::create_dir(folder.path("project/map")).unwrap();
    let error = files.write_reviewed(review, &[(&file, b"new")], &EVERYTHING).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert!(folder.names("project/map").is_empty());
    assert!(!folder.path("moved/new.bin").exists());
}

#[cfg(unix)]
#[test]
fn a_reviewed_write_through_a_stable_alias_rejects_a_retarget() {
    use std::os::unix::fs::symlink;

    let folder = project();
    let files = open(&folder).0;
    let alias = folder.path("project/shared");
    symlink("map", &alias).unwrap();
    let file = path("shared/new.bin");
    let review = || files.review_write(std::slice::from_ref(&file)).unwrap();
    let install = |review| files.write_reviewed(review, &[(&file, b"new")], &WriteOptions::NO_COPIES);
    install(review()).unwrap();
    let earlier = review();
    fs::rename(&alias, folder.path("project/first")).unwrap();
    folder.put("project/other/new.bin", "original");
    symlink("other", &alias).unwrap();
    assert_eq!(install(earlier).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(folder.text("project/other/new.bin").as_deref(), Some("original"));
    assert_eq!(folder.text("project/map/new.bin").as_deref(), Some("new"));
}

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
fn reviewed_removal_rejects_replaced_members_and_wrong_paths_and_keeps_the_backup_layout() {
    let folder = project();
    let files = open(&folder).0;
    let compressed = path("map/m.bin.dcx");
    let review = || files.review_write(std::slice::from_ref(&compressed)).unwrap();
    folder.put("project/map/m.bin.dcx", "packed");
    let missing_plain = review();
    folder.put("project/map/m.bin", "plain");
    assert_eq!(files.remove_reviewed(missing_plain, &compressed).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(files.remove_reviewed(review(), &path("map/a.bhd")).unwrap_err().code, ErrorCode::Conflict);
    let stale = review();
    folder.put("project/map/m.bin.dcx", "a new packed file");
    assert_eq!(files.remove_reviewed(stale, &compressed).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(folder.text("project/map/m.bin").as_deref(), Some("plain"));
    assert_eq!(folder.text("project/map/m.bin.dcx").as_deref(), Some("a new packed file"));
    assert!(!folder.path("project/.backup").exists());

    let backup = files.remove_reviewed(review(), &compressed).unwrap().unwrap();
    assert!(backup.ends_with("map/m.bin.dcx"));
    assert_eq!(fs::read(backup).unwrap(), b"a new packed file");
    let contents = folder.tree("project/.backup");
    assert_eq!(contents.len(), 2);
    assert!(contents.values().any(|bytes| bytes.as_slice() == b"plain"));
    assert!(!folder.path("project/map/m.bin").exists());
    assert!(!folder.path("project/map/m.bin.dcx").exists());
}

#[test]
fn a_new_twin_during_reviewed_removal_keeps_both_files_in_place() {
    let folder = project();
    let files = open(&folder).0;
    let packed = path("map/m.bin.dcx");
    folder.put("project/map/m.bin.dcx", "packed");
    let review = files.review_write(std::slice::from_ref(&packed)).unwrap();
    let plain = folder.path("project/map/m.bin");
    on_replace(move |target| {
        if target.ends_with("m.bin.dcx") {
            fs::write(&plain, b"another writer").unwrap();
        }
    });
    let result = files.remove_reviewed(review, &packed);
    set(Fault::None);
    assert!(result.is_err());
    assert_eq!(folder.text("project/map/m.bin.dcx").as_deref(), Some("packed"));
    assert_eq!(folder.text("project/map/m.bin").as_deref(), Some("another writer"));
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
fn recovery_keeps_both_versions_if_a_published_header_cannot_be_verified() {
    for (replace, bytes, reset_time) in [
        (true, "new header", true),
        (true, "ext header", true),
        (false, "ext header", true),
        (false, "changed after the crash", false),
    ] {
        let folder = project();
        cut_in_half(&folder);
        let header = folder.path(HEADER);
        let time = header.metadata().unwrap().modified().unwrap();
        if replace {
            fs::rename(&header, folder.path("original")).unwrap();
        }
        fs::write(&header, bytes).unwrap();
        if reset_time {
            fs::File::options().write(true).open(&header).unwrap().set_modified(time).unwrap();
        }
        let before = folder.tree("project");
        let (_, warnings) = open(&folder);
        assert_eq!(folder.tree("project"), before, "{replace} {bytes}");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.contains("may not fit together"), "{warnings:?}");
    }
}

#[test]
fn recovery_checks_the_published_header_again_when_installing_the_data() {
    let folder = project();
    cut_in_half(&folder);
    let header = folder.path(HEADER);
    let data = folder.path(DATA);
    let waiting = leftovers(&folder);
    on_replace(move |target| {
        if target == data {
            fs::write(&header, b"edited during recovery").unwrap();
        }
    });
    let (_, warnings) = open(&folder);
    set(Fault::None);
    assert_eq!(folder.text(HEADER).as_deref(), Some("edited during recovery"));
    assert_eq!(folder.text(DATA).as_deref(), Some("old data"));
    assert_eq!(leftovers(&folder), waiting);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("may not fit together"), "{warnings:?}");
}

#[test]
fn earlier_journals_need_every_temporary_to_finish() {
    let id = "0123abcd";
    for (partial, identities) in [(false, false), (false, true), (true, false), (true, true)] {
        let folder = project();
        let mut list = Vec::new();
        for (path, bytes) in [(HEADER, "new header"), (DATA, "new data")] {
            let file = folder.path(path);
            let temp = journal::temporary(&file, id);
            fs::write(&temp, bytes).unwrap();
            let stamp = |path: &std::path::Path| journal::Stamp::new(&path.metadata().unwrap()).unwrap();
            let mut entry = serde_json::json!({
                "path": path.strip_prefix("project").unwrap(),
                "before": stamp(&file),
                "after": stamp(&temp)
            });
            if identities {
                let target = guard::Watched::at(&file).unwrap();
                entry["folder"] = target.folder.version().into();
                entry["original"] = target.version().unwrap().into();
                entry["pending"] = guard::Watched::at(&temp).unwrap().version().unwrap().into();
            }
            list.push(entry);
            if partial && path == HEADER {
                fs::rename(&temp, &file).unwrap();
            }
        }
        folder.put(&format!("project/.smithbox/unfinished-save-{id}.json"), serde_json::to_vec(&list).unwrap());
        let before = folder.tree("project");
        let (_, warnings) = open(&folder);
        assert_eq!(warnings.len(), 1, "{partial} {identities}");
        if partial {
            assert!(warnings[0].message.contains("may not fit together"), "{warnings:?}");
            assert_eq!(folder.tree("project"), before);
        } else {
            assert_eq!(state(&folder), ("new".into(), "new".into()));
            assert!(leftovers(&folder).is_empty());
        }
    }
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
