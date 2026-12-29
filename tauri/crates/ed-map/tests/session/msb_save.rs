use super::*;

const GAME: ProjectType = ProjectType::ER;

fn path(world: &World) -> PathBuf {
    world.folder.join("project").join(map_path(GAME, A))
}

/// A valid replacement, with the same number of bytes as the original.
fn other_map() -> Vec<u8> {
    let mut map = read_map(GAME, &small_map());
    sb_fields::set(map.regions_mut().entry_mut(0).unwrap(), "Name", Value::String("other".into())).unwrap();
    map.to_bytes().unwrap()
}

fn first_region(bytes: &[u8]) -> String {
    let map = read_map(GAME, bytes);
    let mut regions = sb_maps::read::entries(map.regions());
    regions.next().unwrap().name().to_owned()
}

#[test]
fn forced_save_cannot_overwrite_a_map_replaced_while_its_banks_were_loading() {
    let world = World::new(GAME, &[(A, &small_map())], &[FileKind::AIP]);
    let external = other_map();
    assert_eq!(external.len(), small_map().len());
    world.gate.hold(&[A]);
    world.request(0, A, false);
    world.gate.wait_for(A);
    let replaced = fs::write(path(&world), &external);
    world.gate.release(A);
    replaced.unwrap();
    world.finish_loads();
    world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
    let result = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(result.failed.len(), 1);
    assert!(world.save_error(A).unwrap().message.contains("changed outside Smithbox"));
    assert_eq!(fs::read(path(&world)).unwrap(), external);
}

#[test]
fn an_external_edit_blocks_the_save_and_preserves_a_retry() {
    let world = World::new(GAME, &[(A, &small_map())], &[]);
    let doc = world.open(A);
    let file = path(&world);
    let external = other_map();
    world.rename(A, "first", "mine");
    fs::write(&file, &external).unwrap();
    let save = || world.editor().save(&world.cx(), SaveScope::All).unwrap();
    let report = save();
    assert_eq!((report.saved.len(), report.failed.len(), world.is_unsaved(doc)), (0, 1, true));
    assert_eq!(fs::read(&file).unwrap(), external);
    fs::write(&file, small_map()).unwrap();
    assert_eq!(save().saved, [A]);
    assert_eq!(first_region(&world.written(GAME, A)), "mine");
    assert!(world.save_error(A).is_none());
    world.edit(|project| project.undo(history(0)));
    assert_eq!(save().saved, [A]);
    assert_eq!(first_region(&world.written(GAME, A)), "first");
}

#[test]
fn a_held_msb_must_be_saved_again_by_the_editor_after_approval() {
    use sb_project::vfs::{ProjectFiles, WriteCheck};
    let world = World::new(GAME, &[(A, &small_map())], &[]);
    let doc = world.open(A);
    world.rename(A, "first", "approved");
    let files = world.read(|p| p.parts.get::<ProjectFiles>().unwrap().clone());
    let held = Arc::new(Mutex::new(Vec::new()));
    let first = held.clone();
    files.before_checked_write(move |given, check| {
        assert!(matches!(check, WriteCheck::Edit));
        *first.lock() = given[0].1.to_vec();
        Err(AppError::new(ErrorCode::Held, "Review this map"))
    });
    let save = || world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(save().failed[0].error.code, ErrorCode::Held);
    assert!(world.is_unsaved(doc));
    assert!(!held.lock().is_empty());
    files.before_checked_write(move |given, check| {
        assert!(matches!(check, WriteCheck::Edit));
        assert_eq!(given[0].1, held.lock().as_slice());
        Ok(())
    });
    assert_eq!(fs::read(path(&world)).unwrap(), small_map());
    assert_eq!(save().saved, [A]);
    assert_eq!(first_region(&world.written(GAME, A)), "approved");
    assert!(!world.is_unsaved(doc));
}

#[test]
fn removing_a_project_file_is_an_edit_even_with_an_identical_game_copy() {
    let world = World::new(GAME, &[(A, &small_map())], &[]);
    let doc = world.open(A);
    world.rename(A, "first", "mine");
    let file = path(&world);
    let game = world.folder.join("game").join(map_path(GAME, A));
    fs::create_dir_all(game.parent().unwrap()).unwrap();
    fs::rename(&file, &game).unwrap();
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.failed.len(), 1);
    assert!(world.is_unsaved(doc));
    assert!(!file.exists());
    assert_eq!(fs::read(game).unwrap(), small_map());
}

#[test]
fn the_first_save_of_a_game_map_creates_a_separate_project_file() {
    let world = World::new(GAME, &[(A, &small_map())], &[]);
    let file = path(&world);
    let game = world.folder.join("game").join(map_path(GAME, A));
    fs::create_dir_all(game.parent().unwrap()).unwrap();
    fs::rename(&file, &game).unwrap();
    world.open(A);
    for (from, to) in [("first", "mine"), ("mine", "also mine")] {
        world.rename(A, from, to);
        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
        assert_eq!(report.saved, [A]);
        assert_eq!(first_region(&world.written(GAME, A)), to);
    }
    assert_eq!(fs::read(game).unwrap(), small_map());
}

#[test]
fn a_generator_failure_keeps_the_successfully_published_msb_as_the_baseline() {
    let world = World::new(GAME, &[(A, &small_map())], &[FileKind::MSB]);
    let doc = world.open(A);
    let file = path(&world);
    world.rename(A, "first", "renamed");
    world.gate.broken.lock().insert(A.to_owned(), Broken::WithMsb);
    let save = || world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(save().failed.len(), 1);
    assert!(world.is_unsaved(doc));
    let ours = fs::read(&file).unwrap();
    assert_eq!(first_region(&world.written(GAME, A)), "renamed");
    world.gate.broken.lock().clear();
    fs::write(&file, small_map()).unwrap();
    assert_eq!(save().failed.len(), 1);
    assert_eq!(fs::read(&file).unwrap(), small_map());
    fs::write(&file, ours).unwrap();
    assert_eq!(save().saved, [A]);
    assert!(!world.is_unsaved(doc));
}

#[test]
fn recovery_does_not_replace_a_previous_copy() {
    let world = World::new(GAME, &[(A, &small_map())], &[]);
    world.open(A);
    world.rename(A, "first", "recovered");
    let folder = world.folder.join("recovery");
    world.read(|project| {
        project.parts.get::<sb_project::vfs::ProjectFiles>().unwrap().redirect_writes(&folder).unwrap();
    });
    let copy = folder.join(map_path(GAME, A));
    fs::create_dir_all(copy.parent().unwrap()).unwrap();
    fs::write(&copy, small_map()).unwrap();
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(fs::read(copy).unwrap(), small_map());
    assert_eq!(fs::read(path(&world)).unwrap(), small_map());
}

#[test]
fn recovery_after_an_external_edit_preserves_both_maps() {
    let world = World::new(GAME, &[(A, &small_map())], &[]);
    world.open(A);
    world.rename(A, "first", "recovered");
    let external = other_map();
    fs::write(path(&world), &external).unwrap();
    let folder = world.folder.join("recovery");
    world.read(|project| {
        project.parts.get::<sb_project::vfs::ProjectFiles>().unwrap().redirect_writes(&folder).unwrap();
    });
    let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.saved, [A]);
    assert_eq!(fs::read(path(&world)).unwrap(), external);
    let bytes = fs::read(folder.join(map_path(GAME, A))).unwrap();
    let data = if dcx::is_dcx(&bytes) { dcx::decompress(&bytes).unwrap().0 } else { bytes };
    assert_eq!(first_region(&data), "recovered");
}
