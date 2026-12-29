use super::*;

fn case(name: &str) -> LightCase {
    light_cases().into_iter().find(|case| case.name == name).unwrap()
}

fn replace(world: &World, files: &[(String, Vec<u8>)]) {
    for (path, data) in files {
        fs::write(world.folder.join(format!("project{path}")), data).unwrap();
    }
}

fn check_disk(world: &World, files: &[(String, Vec<u8>)]) {
    for (path, data) in files {
        assert_eq!(&fs::read(world.folder.join(format!("project{path}"))).unwrap(), data, "{path}");
    }
}

fn save(world: &World) -> SaveReport {
    world.editor().save(&world.cx(), SaveScope::All).unwrap()
}

fn conflict(world: &World, doc: DocId, dirty: bool) {
    let report = save(world);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    assert_eq!(world.is_unsaved(doc), dirty);
}

#[test]
fn lights_external_edits_survive_forced_and_dirty_saves_then_retry_undo_and_reopen() {
    for name in ["ds3", "ds2s"] {
        let case = case(name);
        let world = world_with_lights(&case, |_| ());
        let doc = world.map(MAP, |map| map.files()[0].doc);
        let original = light_file(&case, &case.files[0], "original");
        let external = light_file(&case, &case.files[0], "edited");
        replace(&world, &external);

        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
        conflict(&world, doc, false);
        check_disk(&world, &external);

        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = false);
        let first = &case.nodes[0].lights[0];
        world.rename(MAP, first, "mine");
        conflict(&world, doc, true);
        check_disk(&world, &external);

        // Restoring the reviewed file permits a retry. Undo and redo must use each new disk version.
        replace(&world, &original);
        let publish = || {
            assert!(world.is_unsaved(doc));
            let report = save(&world);
            assert!(report.failed.is_empty() && report.saved.len() == 1, "{report:?}");
            assert!(!world.is_unsaved(doc));
        };
        publish();
        world.edit(|project| project.undo(history(0)));
        publish();
        world.edit(|project| project.redo(history(0)));
        publish();
        unload(&world, &[MAP], None).unwrap();
        world.open(MAP);
        world.rename(MAP, "mine", "again");
        assert!(save(&world).failed.is_empty());

        replace(&world, &external);
        world.rename(MAP, "again", "pending");
        conflict(&world, world.map(MAP, |map| map.files()[0].doc), true);
        unload(&world, &[MAP], Some("Discard")).unwrap();
        world.open(MAP);
        world.object(MAP, "copy");
        check_disk(&world, &external);
    }
}

#[test]
fn lights_missing_project_files_are_not_recreated_from_identical_game_copies() {
    for name in ["ds3", "ds2s"] {
        let case = case(name);
        let world = world_with_lights(&case, |_| ());
        let doc = edit_lights(&world);
        let original = light_file(&case, &case.files[0], "original");
        // For a split GI binder this leaves just the header in the project, then neither half.
        for (path, bytes) in original.iter().rev() {
            let project = world.folder.join(format!("project{path}"));
            let game = world.folder.join(format!("game{path}"));
            fs::create_dir_all(game.parent().unwrap()).unwrap();
            fs::rename(&project, &game).unwrap();
            conflict(&world, doc, true);
            assert!(!project.exists());
            assert_eq!(&fs::read(game).unwrap(), bytes);
        }
        replace(&world, &original);
        assert!(save(&world).failed.is_empty());
        assert!(!world.is_unsaved(doc));
    }
}

#[test]
fn lights_paired_save_preserves_a_racing_sibling_edit_and_rejects_ambiguous_members() {
    let case = case("ds2s");
    let world = world_with_lights(&case, |_| ());
    let doc = edit_lights(&world);
    let mut changed = light_file(&case, &case.files[0], "original");
    let mut binder = Bxf4::read(&changed[0].1, &changed[1].1).unwrap();
    binder.files[0].bytes = vec![5, 4, 3, 2, 1];
    binder.files[2].bytes = vec![7, 8, 9];
    (changed[0].1, changed[1].1) = binder.write().unwrap();

    // Someone else replaces the pair between the read and publication.
    let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
    let folder = world.folder.clone();
    let racing = changed.clone();
    files.before_write(move |_| {
        for (path, data) in &racing {
            fs::write(folder.join(format!("project{path}")), data).unwrap();
        }
        Ok(())
    });
    conflict(&world, doc, true);
    check_disk(&world, &changed);
    files.before_write(|_| Ok(()));
    assert!(save(&world).failed.is_empty());
    assert!(!world.is_unsaved(doc));

    let edited = light_file(&case, &case.files[0], "edited");
    binder.files[1].bytes = Bxf4::read(&edited[0].1, &edited[1].1).unwrap().files[1].bytes.clone();
    let mut on_disk = changed.clone();
    for (path, data) in &mut on_disk {
        *data = fs::read(world.folder.join(format!("project{path}"))).unwrap();
    }
    (changed[0].1, changed[1].1) = binder.write().unwrap();
    assert_eq!(light_contents(&on_disk), light_contents(&changed));

    world.rename(MAP, "copy", "pending");
    let mut binder = Bxf4::read(&on_disk[0].1, &on_disk[1].1).unwrap();
    binder.files.push(binder.files[1].clone());
    (changed[0].1, changed[1].1) = binder.write().unwrap();
    replace(&world, &changed);
    conflict(&world, doc, true);
    check_disk(&world, &changed);
}

#[test]
fn lights_recovery_keeps_dirty_edits_separate_from_external_changes() {
    for name in ["ds3", "ds2s"] {
        let case = case(name);
        let world = world_with_lights(&case, |_| ());
        let external = light_file(&case, &case.files[0], "edited");
        replace(&world, &external);
        let recovery = world.folder.join("recovery");
        let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
        files.redirect_writes(&recovery).unwrap();
        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
        let report = save(&world);
        assert!(report.failed.is_empty() && report.saved.is_empty());
        assert!(!recovery.join(case.files[0].trim_start_matches('/')).exists());

        world.rename(MAP, &case.nodes[0].lights[0], "recovered");
        let report = save(&world);
        assert!(report.failed.is_empty() && report.saved.len() == 1, "{report:?}");
        check_disk(&world, &external);
        let read = |index: usize| fs::read(recovery.join(external[index].0.trim_start_matches('/'))).unwrap();
        let bytes =
            if name == "ds2s" { Bxf4::read(&read(0), &read(1)).unwrap().files[1].bytes.clone() } else { read(0) };
        let (btl, _) = sb_containers::read_file::<sb_assets::Btl>(&bytes).unwrap();
        assert_eq!(btl.lights[0].name, "recovered");
    }
}

#[test]
fn lights_held_for_approval_require_another_map_save() {
    for name in ["ds3", "ds2s"] {
        let case = case(name);
        let world = world_with_lights(&case, |_| ());
        let original = light_file(&case, &case.files[0], "original");
        let doc = edit_lights(&world);
        let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
        let held = Arc::new(Mutex::new(Vec::new()));
        let capture = held.clone();
        files.before_checked_write(move |given, check| {
            assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
            *capture.lock() = given.iter().map(|(path, bytes)| (path.as_str().to_owned(), bytes.to_vec())).collect();
            Err(AppError::new(ErrorCode::Held, "Review these lights"))
        });
        let report = save(&world);
        assert!(report.saved.is_empty());
        assert_eq!(report.failed[0].error.code, ErrorCode::Held);
        assert_eq!(held.lock().len(), original.len());

        // Approval permits a retry by the editor. The checker never gets an independent write.
        files.before_checked_write(|_, check| {
            assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
            Ok(())
        });
        check_disk(&world, &original);
        assert!(world.is_unsaved(doc));
        let report = world.call("map/save", json!({ "maps": [MAP] })).unwrap();
        assert_eq!(report["failed"], json!([]), "{report}");
        assert!(!world.is_unsaved(doc));
        check_disk(&world, &held.lock());
    }
}

#[test]
fn lights_recovery_refuses_an_occupied_destination_even_if_only_one_half_exists() {
    for (name, occupied) in [("ds3", 1), ("ds2s", 1), ("ds2s", 2), ("ds2s", 3)] {
        let case = case(name);
        let world = world_with_lights(&case, |_| ());
        let original = light_file(&case, &case.files[0], "original");
        let doc = edit_lights(&world);
        let recovery = world.folder.join("recovery");
        let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
        files.redirect_writes(&recovery).unwrap();
        let destination = |path: &str| recovery.join(path.trim_start_matches('/'));
        for (index, (path, bytes)) in original.iter().enumerate() {
            if occupied & (1 << index) != 0 {
                fs::create_dir_all(destination(path).parent().unwrap()).unwrap();
                fs::write(destination(path), bytes).unwrap();
            }
        }
        conflict(&world, doc, true);
        check_disk(&world, &original);
        for (index, (path, bytes)) in original.iter().enumerate() {
            if occupied & (1 << index) != 0 {
                assert_eq!(&fs::read(destination(path)).unwrap(), bytes);
            } else {
                assert!(!destination(path).exists());
            }
        }
    }
}

#[test]
fn lights_recovery_after_project_removal_requires_a_complete_identical_game_copy() {
    for name in ["ds3", "ds2s"] {
        let case = case(name);
        let world = world_with_lights(&case, |_| ());
        let doc = edit_lights(&world);
        let original = light_file(&case, &case.files[0], "original");
        let edited = light_file(&case, &case.files[0], "edited");
        let recovery = world.folder.join("recovery");
        let files = world.read(|project| project.parts.get::<ProjectModel>().unwrap().files.clone());
        files.redirect_writes(&recovery).unwrap();
        let game = |path: &str| world.folder.join(format!("game{path}"));
        let project = |path: &str| world.folder.join(format!("project{path}"));
        for (index, (path, _)) in original.iter().enumerate() {
            fs::create_dir_all(game(path).parent().unwrap()).unwrap();
            fs::rename(project(path), game(path)).unwrap();
            if index + 1 < original.len() {
                conflict(&world, doc, true);
            }
        }

        // A different pair is unsafe even with an identical BTL member.
        if name == "ds2s" {
            let mut binder = Bxf4::read(&original[0].1, &original[1].1).unwrap();
            binder.files[0].bytes = vec![8, 9];
            let (header, data) = binder.write().unwrap();
            fs::write(game(&original[0].0), header).unwrap();
            fs::write(game(&original[1].0), data).unwrap();
        } else {
            fs::write(game(&original[0].0), &edited[0].1).unwrap();
        }
        conflict(&world, doc, true);
        for (path, bytes) in &original {
            assert!(!recovery.join(path.trim_start_matches('/')).exists());
            fs::write(game(path), bytes).unwrap();
        }
        let report = save(&world);
        assert!(report.failed.is_empty() && report.saved.len() == 1, "{report:?}");
        let mut recovered = original.clone();
        for (path, bytes) in &mut recovered {
            assert!(!project(path).exists());
            assert_eq!(fs::read(game(path)).unwrap(), *bytes);
            *bytes = fs::read(recovery.join(path.trim_start_matches('/'))).unwrap();
        }
        assert_eq!(light_contents(&recovered), light_contents(&edited));
    }
}
