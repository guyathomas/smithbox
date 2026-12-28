use super::*;
use sb_contract::ErrorCode;
use std::io::Write;

#[test]
fn cancellation_during_final_verification_still_prevents_publication() {
    for cancel_at in [1, 2] {
        let temp = tempfile::tempdir().unwrap();
        let mut stage = Stage::new(temp.path()).unwrap();
        stage.write("Assets/item", |_| Ok(())).unwrap();
        let mut calls = 0;
        let result = stage.publish(&temp.path().join("release"), || {
            calls += 1;
            if calls == cancel_at {
                return Err(AppError::cancelled());
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);
        assert_eq!(calls, cancel_at);
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}

#[test]
fn a_same_file_edit_during_extraction_never_becomes_our_receipt() {
    for interrupted in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let mut stage = Stage::new(temp.path()).unwrap();
        let path = stage.root.join("Smithbox");
        let destination = temp.path().join("release");
        let result = stage.write("Smithbox", |dest| {
            dest.write_all(b"ours")?;
            fs::write(&path, b"mine")?;
            if interrupted {
                return Err(AppError::cancelled());
            }
            Ok(())
        });
        let result = result.and_then(|()| stage.publish(&destination, || Ok(())));
        assert_eq!(result.unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(fs::read(path).unwrap(), b"mine");
        assert!(!destination.exists());
    }
}

#[test]
fn a_partial_write_without_an_external_edit_can_still_be_removed() {
    let temp = tempfile::tempdir().unwrap();
    let mut stage = Stage::new(temp.path()).unwrap();
    let result = stage.write("Assets/unfinished", |dest| {
        dest.write_all(b"partial")?;
        Err(AppError::cancelled())
    });
    assert_eq!(result.unwrap_err().code, ErrorCode::Cancelled);
    drop(stage);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn a_last_minute_edit_or_new_child_is_neither_installed_nor_removed() {
    for name in ["Smithbox", "Assets/nested/extra.dll"] {
        let temp = tempfile::tempdir().unwrap();
        let mut stage = Stage::new(temp.path()).unwrap();
        stage.write("Smithbox", |dest| Ok(dest.write_all(b"original")?)).unwrap();
        stage.write("Assets/nested/item", |_| Ok(())).unwrap();
        stage.verify().unwrap();
        let path = stage.root.join(name);
        let destination = temp.path().join("release");
        let result = stage.publish(&destination, || Ok(fs::write(&path, b"mine")?));
        assert_eq!(result.unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(fs::read(path).unwrap(), b"mine");
        assert!(!destination.exists());
    }
}

#[test]
fn the_final_stamp_pass_detects_edits_during_the_directory_scan() {
    let temp = tempfile::tempdir().unwrap();
    let mut stage = Stage::new(temp.path()).unwrap();
    stage.write("Assets/early", |_| Ok(())).unwrap();
    let directories = stage.inventory().unwrap();
    let path = stage.root.join("Assets/early");
    fs::write(&path, b"mine").unwrap();
    assert_eq!(stage.confirm(directories).unwrap_err().code, ErrorCode::Conflict);
    drop(stage);
    assert_eq!(fs::read(path).unwrap(), b"mine");
}

#[cfg(unix)]
#[test]
fn a_new_child_in_a_directory_already_scanned_blocks_publication() {
    let temp = tempfile::tempdir().unwrap();
    let mut stage = Stage::new(temp.path()).unwrap();
    stage.write("Assets/item", |_| Ok(())).unwrap();
    let directories = stage.inventory().unwrap();
    let assets = stage.root.join("Assets");
    let path = assets.join("mine");
    fs::write(&path, b"unrelated").unwrap();
    // Make the folder's new timestamp distinct even on a coarse filesystem.
    File::open(assets).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
    assert_eq!(stage.confirm(directories).unwrap_err().code, ErrorCode::Conflict);
    drop(stage);
    assert_eq!(fs::read(path).unwrap(), b"unrelated");
}

#[test]
fn a_substituted_ancestor_cannot_reuse_the_original_member_stamps() {
    let temp = tempfile::tempdir().unwrap();
    let mut stage = Stage::new(temp.path()).unwrap();
    stage.write("Assets/nested/item", |_| Ok(())).unwrap();
    let directories = stage.inventory().unwrap();
    let assets = stage.root.join("Assets");
    let moved = temp.path().join("original");
    fs::rename(&assets, &moved).unwrap();
    fs::create_dir(&assets).unwrap();
    fs::rename(moved.join("nested"), assets.join("nested")).unwrap();
    assert_eq!(stage.confirm(directories).unwrap_err().code, ErrorCode::Conflict);
    drop(stage);
    assert!(assets.join("nested/item").is_file());
}
