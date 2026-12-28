//! Nothing that replaced a reviewed backup is approved for deletion.

use std::fs;

use sb_contract::ProjectType;
use sb_project::project_model::{delete_backup_files, delete_backup_folders, find_backup_files, find_backup_folders};

use super::{keys, project};

#[test]
fn another_save_can_replace_a_file_of_the_same_size_while_the_question_is_open() {
    let (folder, descriptor) = project(ProjectType::DS3);
    folder.put("project/a.bak", "old");
    folder.put("project/map/b.prev", "old");
    let found = find_backup_files(&descriptor, &keys()).unwrap();
    fs::rename(folder.path("project/a.bak"), folder.path("held")).unwrap();
    folder.put("project/a.bak", "new");
    folder.put("project/map/b.prev", "new");
    let warnings = delete_backup_files(&found.files, &keys());
    assert_eq!(folder.text("project/a.bak").as_deref(), Some("new"));
    assert_eq!(folder.text("project/map/b.prev").as_deref(), Some("new"));
    assert_eq!(warnings.len(), 2);
}

#[test]
fn changing_a_single_member_keeps_the_entire_save() {
    let (folder, descriptor) = project(ProjectType::DS3);
    for save in ["one", "two", "three", "four", "unchanged"] {
        folder.put(&format!("project/.backup/{save}/a"), "approved");
        folder.put(&format!("project/.backup/{save}/map/b"), "old");
    }
    let found = find_backup_folders(&descriptor, &keys()).unwrap();
    folder.put("project/.backup/one/new", "unreviewed");
    fs::rename(folder.path("project/.backup/two"), folder.path("held")).unwrap();
    folder.put("project/.backup/two/a", "approved");
    folder.put("project/.backup/two/map/b", "old");
    folder.put("project/.backup/three/map/b", "new");
    fs::create_dir(folder.path("project/.backup/four/new")).unwrap();
    let warnings = delete_backup_folders(&found, &keys());
    assert_eq!(folder.text("project/.backup/one/new").as_deref(), Some("unreviewed"));
    assert_eq!(folder.text("project/.backup/three/map/b").as_deref(), Some("new"));
    for save in ["one", "two", "three", "four"] {
        assert_eq!(folder.text(&format!("project/.backup/{save}/a")).as_deref(), Some("approved"));
    }
    assert!(!folder.path("project/.backup/unchanged").exists());
    assert_eq!(warnings.len(), 4);
}

#[test]
#[cfg(unix)]
fn a_linked_backup_root_is_never_a_folder_of_saves() {
    let (folder, descriptor) = project(ProjectType::DS3);
    folder.put("outside/other/file", "unrelated");
    std::os::unix::fs::symlink(folder.path("outside"), folder.path("project/.backup")).unwrap();
    assert!(find_backup_folders(&descriptor, &keys()).is_err());
    assert_eq!(folder.text("outside/other/file").as_deref(), Some("unrelated"));
}

#[test]
#[cfg(unix)]
fn links_created_during_confirmation_do_not_redirect_cleanup() {
    let (folder, descriptor) = project(ProjectType::DS3);
    folder.put("project/.backup/one/a", "old");
    folder.put("project/chr/b.prev", "old");
    let folders = find_backup_folders(&descriptor, &keys()).unwrap();
    let files = find_backup_files(&descriptor, &keys()).unwrap();
    fs::rename(folder.path("project/.backup"), folder.path("copies")).unwrap();
    fs::rename(folder.path("project/chr"), folder.path("character")).unwrap();
    // A check of the leaf alone would still see the very same file.
    std::os::unix::fs::symlink(folder.path("copies"), folder.path("project/.backup")).unwrap();
    std::os::unix::fs::symlink(folder.path("character"), folder.path("project/chr")).unwrap();
    let saved = delete_backup_folders(&folders, &keys());
    let loose = delete_backup_files(&files.files, &keys());
    assert_eq!(folder.text("copies/one/a").as_deref(), Some("old"));
    assert_eq!(folder.text("character/b.prev").as_deref(), Some("old"));
    assert_eq!((saved.len(), loose.len()), (1, 1));
}
