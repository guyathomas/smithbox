//! Same-name binder entries that parse but cannot be loaded with the game's paramdefs.
use super::*;
use sb_containers::{decrypt_regulation, encrypt_regulation, BinderFile};

const ER: &str = "project/regulation.bin";
const EDIT: &str = "SeActivationRangeParam";
const MEMBER: &str = "SeActivationRangeParam.param";

fn named(file: &BinderFile, name: &str) -> bool {
    file.name.as_deref().is_some_and(|path| path.ends_with(name))
}

fn copies(binder: Bnd4, name: &str) -> Vec<Vec<u8>> {
    binder.files.into_iter().filter(|file| named(file, name)).map(|file| file.bytes).collect()
}

fn unreadable_type(data: &[u8]) -> Vec<u8> {
    // A valid header and row layout, but an unknown type. Keep the string's length
    // and location for both fixed and offset-based type names.
    let name = Param::from_bytes(data).unwrap().param_type.unwrap();
    let index = data.windows(name.len()).position(|part| part == name.as_bytes()).unwrap();
    let mut bytes = data.to_vec();
    bytes[index..index + name.len()].fill(b'Q');
    assert_eq!(Param::from_bytes(&bytes).unwrap().param_type, Some("Q".repeat(name.len())));
    bytes
}

fn er_duplicates() -> (World, Vec<u8>) {
    let world = world_of("er_project", |_| ());
    let (mut binder, compression) = decrypt_regulation(&bytes_of(&world, ER), Game::Er, &Default::default()).unwrap();
    let first = binder.files.iter_mut().find(|file| named(file, MEMBER)).unwrap();
    let original = first.clone();
    let skipped = unreadable_type(&first.bytes);
    first.bytes.clone_from(&skipped);
    binder.files.extend([original.clone(), original]);
    fs::write(world.folder.join(ER), encrypt_regulation(&binder, compression, Game::Er, None).unwrap()).unwrap();
    world.load().unwrap();
    (world, skipped)
}

fn current(world: &World, name: &str) -> Vec<u8> {
    world.read(|_, banks| banks.primary.get(name).unwrap().param().to_bytes().unwrap())
}

#[test]
fn converging_edits_do_not_turn_independent_entries_into_copies_on_undo() {
    let edited = {
        let sample = world_of("er_project", |_| ());
        sample.load().unwrap();
        sample.change(EDIT);
        current(&sample, EDIT)
    };
    for changed_externally in [false, true] {
        let world = world_of("er_project", |_| ());
        let read = || decrypt_regulation(&bytes_of(&world, ER), Game::Er, &Default::default()).unwrap();
        let (mut binder, compression) = read();
        let write = |binder: &Bnd4| {
            fs::write(world.folder.join(ER), encrypt_regulation(binder, compression, Game::Er, None).unwrap()).unwrap();
        };
        let copy = binder.files.iter().find(|file| named(file, MEMBER)).unwrap().clone();
        binder.files.push(copy);
        if changed_externally {
            write(&binder);
            world.load().unwrap();
        }
        binder.files.last_mut().unwrap().bytes.clone_from(&edited);
        write(&binder);
        if !changed_externally {
            world.load().unwrap();
        }
        let original = current(&world, EDIT);
        assert_ne!(original, edited);
        world.change(EDIT);
        assert!(world.save().failed.is_empty());
        assert_eq!(copies(read().0, MEMBER), [edited.clone(), edited.clone()]);
        world.edit(|project| project.undo(HISTORY).map(drop));
        assert!(world.save().failed.is_empty());
        assert_eq!(copies(read().0, MEMBER), [original, edited.clone()]);
    }
}

#[test]
fn ds1_a_deliberately_skipped_member_does_not_mask_a_case_variant() {
    let world = world_of("ds1", |_| ());
    let name = "M99_ToneMapBank";
    let path = "param/GameParam/GameParam.parambnd";
    let game = bytes_of(&world, &format!("game/{path}"));
    let (mut binder, _) = sb_containers::read_file::<Bnd3>(&game).unwrap();
    let first = binder.files.iter().find(|file| named(file, "m99_ToneMapBank.param")).unwrap().clone();
    binder.files.push(BinderFile { name: Some(format!("{name}.param")), ..first.clone() });
    let target = world.folder.join("project").join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, binder.to_bytes().unwrap()).unwrap();
    world.load().unwrap();
    world.change(name);
    let edited = current(&world, name);
    assert_ne!(first.bytes, edited);
    assert!(world.save().failed.is_empty());
    let (saved, _) = sb_containers::read_file::<Bnd3>(&fs::read(target).unwrap()).unwrap();
    assert_eq!(saved.files.iter().find(|file| file.name == first.name).unwrap().bytes, first.bytes);
    assert_eq!(saved.files.last().unwrap().bytes, edited);
}

#[test]
fn a_skipped_definition_survives_a_sibling_edit_a_direct_edit_and_undo() {
    let (world, skipped) = er_duplicates();
    let check = || {
        let saved = world.read(|_, banks| banks.primary.get(EDIT).unwrap().param().to_bytes().unwrap());
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        let (binder, _) = decrypt_regulation(&bytes_of(&world, ER), Game::Er, &Default::default()).unwrap();
        assert_eq!(copies(binder, MEMBER), [skipped.clone(), saved.clone(), saved]);
    };
    world.change("ReverbAuxSendBusParam");
    check();
    world.change(EDIT);
    check();
    world.edit(|project| project.undo(HISTORY).map(drop));
    check();
}

#[test]
fn removing_the_loaded_copies_does_not_retarget_an_edit_to_the_skipped_one() {
    let (world, skipped) = er_duplicates();
    world.change(EDIT);
    let (mut binder, compression) = decrypt_regulation(&bytes_of(&world, ER), Game::Er, &Default::default()).unwrap();
    binder.files.retain(|file| !named(file, MEMBER) || file.bytes == skipped);
    let external = encrypt_regulation(&binder, compression, Game::Er, None).unwrap();
    fs::write(world.folder.join(ER), &external).unwrap();
    let report = world.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    assert_eq!(bytes_of(&world, ER), external);
    assert_eq!(world.unsaved(), [EDIT]);
}

fn held_bytes(world: &World) -> Vec<u8> {
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let (send, receive) = std::sync::mpsc::channel();
    files.before_checked_write(move |given, check| {
        assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
        send.send(given[0].1.to_vec()).unwrap();
        Err(AppError::new(ErrorCode::Held, "waiting for approval"))
    });
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Held);
    hook(world, |_| Ok(()));
    receive.try_recv().unwrap()
}

#[test]
fn a_held_duplicate_save_resumes_in_the_editor_and_can_be_undone() {
    let (world, skipped) = er_duplicates();
    let before = bytes_of(&world, ER);
    world.change(EDIT);
    let checked = held_bytes(&world);
    assert_eq!(bytes_of(&world, ER), before);
    assert_eq!(world.unsaved(), [EDIT]);
    assert!(world.save().failed.is_empty());
    assert_eq!(bytes_of(&world, ER), checked);
    assert!(world.unsaved().is_empty());
    world.edit(|project| project.undo(HISTORY).map(drop));
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let expected = world.read(|_, banks| banks.primary.get(EDIT).unwrap().param().to_bytes().unwrap());
    let (saved, _) = decrypt_regulation(&bytes_of(&world, ER), Game::Er, &Default::default()).unwrap();
    assert_eq!(copies(saved, MEMBER), [skipped, expected.clone(), expected]);
}

#[test]
fn a_ds3_duplicate_retry_keeps_the_source_version_and_approved_bytes() {
    const LOOSE: &str = "project/param/gameparam/gameparam_dlc2.parambnd.dcx";
    for first in [true, false] {
        let world = world_of(if first { "ds3_first_loose" } else { "ds3_loose" }, |_| ());
        let (mut source, compression) = if first {
            decrypt_regulation(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3, &Default::default()).unwrap()
        } else {
            sb_containers::read_file::<Bnd4>(&bytes_of(&world, LOOSE)).unwrap()
        };
        // An old version catches clock-derived output even when the retry is immediate.
        source.version = if first { "03D7R6" } else { "04B10A30" }.to_owned();
        let duplicate = source.files.iter().find(|file| named(file, "GameProgressParam.param")).unwrap().clone();
        source.files.push(duplicate);
        if first {
            let bytes = encrypt_regulation(&source, compression, Game::Ds3, None).unwrap();
            fs::write(world.folder.join("project/Data0.bdt"), bytes).unwrap();
        } else {
            fs::write(world.folder.join(LOOSE), sb_containers::write_file(&source, compression).unwrap()).unwrap();
        }
        world.load().unwrap();
        world.change("GameProgressParam");
        let checked = held_bytes(&world);
        let (proposed, _) = sb_containers::read_file::<Bnd4>(&checked).unwrap();
        assert_eq!(proposed.version, source.version);
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        assert_eq!(bytes_of(&world, LOOSE), checked);
        assert!(world.unsaved().is_empty());
    }
}

#[test]
fn a_held_first_ds3_loose_save_records_the_output_before_the_next_forced_save() {
    const LOOSE: &str = "project/param/gameparam/gameparam_dlc2.parambnd.dcx";
    let world = world_of("ds3_first_loose", |settings| settings.ParamEditor_Allow_Unmodified_Save = true);
    world.load().unwrap();
    assert!(world.unsaved().is_empty());
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let (send, receive) = std::sync::mpsc::channel();
    files.before_checked_write(move |given, check| {
        let (target, data) = given[0];
        if target.as_str().ends_with("Data0.bdt") {
            assert!(matches!(check, sb_project::vfs::WriteCheck::Save(_)));
            return Ok(());
        }
        assert!(target.as_str().ends_with("gameparam_dlc2.parambnd.dcx"));
        send.send((matches!(check, sb_project::vfs::WriteCheck::Edit), data.to_vec())).unwrap();
        Err(AppError::new(ErrorCode::Held, "waiting for approval"))
    });
    let report = world.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::Held, "{report:?}");
    let path = world.folder.join(LOOSE);
    assert!(!path.exists());
    let (retry_in_editor, checked) = receive.try_recv().unwrap();
    assert!(retry_in_editor, "the first publication must establish the loose revisions");
    hook(&world, |_| Ok(()));
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(bytes_of(&world, LOOSE), checked);
    fs::rename(&path, path.with_extension("moved")).unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(!path.exists());
}

fn des_duplicates(fixture: &str, name: &str) -> World {
    let world = world_of(fixture, |_| ());
    let path = format!("game/param/gameparam/{name}");
    let (mut binder, compression) = sb_containers::read_file::<Bnd3>(&bytes_of(&world, &path)).unwrap();
    let copy = binder.files.iter().find(|file| named(file, "GameAreaParam.param")).unwrap().clone();
    binder.files.push(copy);
    fs::write(world.folder.join(path), sb_containers::write_file(&binder, compression).unwrap()).unwrap();
    world.load().unwrap();
    world.change("GameAreaParam");
    world
}

#[test]
fn des_retry_recognizes_the_variant_written_before_a_later_failure() {
    let world = des_duplicates("des", "gameparamna.parambnd.dcx");
    hook(&world, |path| {
        if path.ends_with("gameparam.parambnd.dcx") {
            return Err(AppError::refused("stop after the NA variant"));
        }
        Ok(())
    });
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Refused);
    assert!(world.folder.join("project/param/gameparam/gameparamna.parambnd.dcx").exists());
    assert_eq!(world.unsaved(), ["GameAreaParam"]);
    hook(&world, |_| Ok(()));
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(world.unsaved().is_empty());
}

#[test]
fn des_a_new_packed_variant_can_be_the_source_of_the_next_save() {
    let world = des_duplicates("des_plain", "gameparam.parambnd");
    assert!(world.save().failed.is_empty());
    world.edit(|project| project.undo(HISTORY).map(drop));
    let expected = world.read(|_, banks| banks.primary.get("GameAreaParam").unwrap().param().to_bytes().unwrap());
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    for suffix in ["", ".dcx"] {
        let path = format!("project/param/gameparam/gameparam.parambnd{suffix}");
        let (binder, _) = sb_containers::read_file::<Bnd3>(&bytes_of(&world, &path)).unwrap();
        let entries = binder.files.iter().filter(|file| named(file, "GameAreaParam.param"));
        assert_eq!(entries.map(|entry| &entry.bytes).collect::<Vec<_>>(), [&expected, &expected]);
    }
}

fn change_stay(world: &World) {
    const FIELD: &str = "TargetNoForget_TargetEne0_LadderHeight";
    world.edit(|project| {
        let stay = &project.parts.get::<ParamBanks>()?.primary.stay_params()[0];
        let field = stay.columns().iter().find(|c| c.field(stay.def()).unwrap().internal_name == FIELD).unwrap();
        let action = ChangeStay(stay.id, FIELD.to_owned(), field.parse_value("7")?);
        project.execute(HISTORY, Box::new(action)).map(drop)
    });
}

#[test]
fn ds3_switching_to_loose_adds_a_packed_param_to_a_partial_binder() {
    const LOOSE: &str = "project/param/gameparam/gameparam_dlc2.parambnd.dcx";
    const PARAM: &str = "GameProgressParam";
    const SIBLING: &str = "BulletCreateLimitParam.param";
    let world = world_of("ds3_loose", |settings| {
        settings.ParamEditor_Loose_Param_Mode_DS3 = false;
        settings.ParamEditor_Row_Name_Strip_DS3 = false;
    });
    let (mut partial, compression) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, LOOSE)).unwrap();
    partial.files.retain(|file| !named(file, "GameProgressParam.param"));
    let sibling = partial.files.iter().find(|file| named(file, SIBLING)).unwrap().bytes.clone();
    let partial = sb_containers::write_file(&partial, compression).unwrap();
    fs::write(world.folder.join(LOOSE), &partial).unwrap();

    world.load().unwrap();
    world.set_settings(|settings| settings.ParamEditor_Loose_Param_Mode_DS3 = true);
    world.change(PARAM);
    let edited = current(&world, PARAM);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(world.unsaved().is_empty());
    let (saved, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, LOOSE)).unwrap();
    assert_eq!(copies(saved, SIBLING), [sibling]);
    world.load().unwrap();
    assert_eq!(current(&world, PARAM), edited);

    // Once the loose entry is the source, losing it to another writer is a conflict.
    world.change(PARAM);
    fs::write(world.folder.join(LOOSE), &partial).unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(world.unsaved(), [PARAM]);
    assert_eq!(bytes_of(&world, LOOSE), partial);
}

#[test]
fn ds3_a_partial_binder_inherits_the_packed_copies_only_once() {
    ds3_after_removal(false);
}

#[test]
fn ds3_a_sibling_save_does_not_recreate_a_removed_loose_copy() {
    ds3_after_removal(true);
}

#[test]
fn ds3_an_initially_shorter_loose_group_stays_shorter_after_saves() {
    const LOOSE: &str = "project/param/gameparam/gameparam_dlc2.parambnd.dcx";
    const NAME: &str = "GameProgressParam";
    const ENTRY: &str = "GameProgressParam.param";
    for loose_at_load in [true, false] {
        let world = world_of("ds3_loose", |settings| settings.ParamEditor_Loose_Param_Mode_DS3 = loose_at_load);
        let (mut packed, compression) =
            decrypt_regulation(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3, &Default::default()).unwrap();
        let copy = packed.files.iter().find(|file| named(file, ENTRY)).unwrap().clone();
        packed.files.push(copy);
        fs::write(
            world.folder.join("project/Data0.bdt"),
            encrypt_regulation(&packed, compression, Game::Ds3, None).unwrap(),
        )
        .unwrap();
        let group = || copies(sb_containers::read_file::<Bnd4>(&bytes_of(&world, LOOSE)).unwrap().0, ENTRY);
        let before = group();
        assert_eq!(before.len(), 1);
        world.load().unwrap();
        world.set_settings(|settings| settings.ParamEditor_Loose_Param_Mode_DS3 = true);
        world.change("BulletCreateLimitParam");
        assert!(world.save().failed.is_empty());
        assert_eq!(group(), before);
        world.change(NAME);
        let edited = current(&world, NAME);
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        assert_eq!(group(), [edited]);
    }
}

fn ds3_after_removal(remove_one: bool) {
    const LOOSE: &str = "project/param/gameparam/gameparam_dlc2.parambnd.dcx";
    const NAME: &str = "GameProgressParam";
    const ENTRY: &str = "GameProgressParam.param";
    let world = world_of("ds3_loose", |settings| {
        settings.ParamEditor_Loose_Param_Mode_DS3 = false;
        settings.ParamEditor_Row_Name_Strip_DS3 = false;
    });
    let (mut packed, compression) =
        decrypt_regulation(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3, &Default::default()).unwrap();
    let copy = packed.files.iter().find(|file| named(file, ENTRY)).unwrap().clone();
    packed.files.push(copy);
    fs::write(
        world.folder.join("project/Data0.bdt"),
        encrypt_regulation(&packed, compression, Game::Ds3, None).unwrap(),
    )
    .unwrap();

    let read = || sb_containers::read_file::<Bnd4>(&bytes_of(&world, LOOSE)).unwrap();
    let remove = |one: bool| {
        let (mut binder, compression) = read();
        if one {
            let last = binder.files.iter().rposition(|file| named(file, ENTRY)).unwrap();
            binder.files.remove(last);
        } else {
            binder.files.retain(|file| !named(file, ENTRY));
        }
        fs::write(world.folder.join(LOOSE), sb_containers::write_file(&binder, compression).unwrap()).unwrap();
    };
    remove(false);
    world.load().unwrap();
    world.set_settings(|settings| settings.ParamEditor_Loose_Param_Mode_DS3 = true);
    // The missing param starts clean. A later edit without reopening must see both copies.
    for edit in ["BulletCreateLimitParam", NAME] {
        world.change(edit);
        let expected = current(&world, NAME);
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        assert_eq!(copies(read().0, ENTRY), [expected.clone(), expected]);
    }
    remove(remove_one);
    let remaining = copies(read().0, ENTRY);
    assert_eq!(remaining.len(), usize::from(remove_one));
    world.change("BulletCreateLimitParam");
    assert!(world.save().failed.is_empty());
    assert_eq!(copies(read().0, ENTRY), remaining);
    let before = bytes_of(&world, LOOSE);
    world.change(NAME);
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    if remove_one {
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    }
    assert_eq!(bytes_of(&world, LOOSE), before);
    let path = world.folder.join(LOOSE);
    fs::rename(&path, path.with_extension("moved")).unwrap();
    assert_eq!(world.save().failed.len(), 1);
    assert!(!path.exists());
    assert_eq!(world.unsaved(), [NAME]);
}

#[test]
fn ds3_converging_loose_and_stay_edits_keep_their_original_members_on_undo() {
    const PACKED: &str = "project/Data0.bdt";
    const LOOSE: &str = "project/param/gameparam/gameparam_dlc2.parambnd.dcx";
    const STAY: &str = "EnemyCommonParam.stayparam";
    const PARAM: &str = "GameProgressParam.param";
    let world = world_of("ds3_loose", |_| ());
    let case = fixture("ds3_loose");
    let (mut packed, compression) =
        decrypt_regulation(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3, &Default::default()).unwrap();
    let mut sibling = packed.files.iter().find(|file| named(file, STAY)).unwrap().clone();
    let stay = sibling.bytes.clone();
    let other_stay = from_hex(&case.loaded_again.stays["EnemyCommonParam"]);
    sibling.bytes.clone_from(&other_stay);
    packed.files.push(sibling);
    fs::write(world.folder.join(PACKED), encrypt_regulation(&packed, compression, Game::Ds3, None).unwrap()).unwrap();

    let (mut loose, compression) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, LOOSE)).unwrap();
    let (edited, _) = sb_containers::read_file::<Bnd4>(&from_base64(&case.saved[LOOSE])).unwrap();
    let other_param = copies(edited, PARAM).remove(0);
    let mut sibling = loose.files.iter().find(|file| named(file, PARAM)).unwrap().clone();
    sibling.bytes.clone_from(&other_param);
    loose.files.push(sibling);
    fs::write(world.folder.join(LOOSE), sb_containers::write_file(&loose, compression).unwrap()).unwrap();
    world.load().unwrap();
    let param = current(&world, "GameProgressParam");
    assert_ne!(other_param, param);
    assert_ne!(other_stay, stay);
    world.change("GameProgressParam");
    change_stay(&world);
    let check = |first, first_stay| {
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        let (packed, _) = decrypt_regulation(&bytes_of(&world, PACKED), Game::Ds3, &Default::default()).unwrap();
        let (loose, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, LOOSE)).unwrap();
        assert_eq!(copies(packed, STAY), [first_stay, other_stay.clone()]);
        assert_eq!(copies(loose, PARAM), [first, other_param.clone()]);
    };
    check(other_param.clone(), other_stay.clone());
    world.edit(|project| project.undo(HISTORY).map(drop));
    world.edit(|project| project.undo(HISTORY).map(drop));
    check(param, stay);
}

#[test]
fn ds3_saves_the_loaded_stay_param_and_its_copies_in_both_modes() {
    const NAME: &str = "EnemyCommonParam.stayparam";
    for fixture in ["ds3", "ds3_loose"] {
        let world = world_of(fixture, |_| ());
        let (mut binder, compression) =
            decrypt_regulation(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3, &Default::default()).unwrap();
        let first = binder.files.iter_mut().find(|file| named(file, NAME)).unwrap();
        let original = first.clone();
        first.bytes = b"short".to_vec();
        binder.files.extend([original.clone(), original]);
        fs::write(
            world.folder.join("project/Data0.bdt"),
            encrypt_regulation(&binder, compression, Game::Ds3, None).unwrap(),
        )
        .unwrap();
        world.load().unwrap();
        change_stay(&world);
        let check = || {
            let data = world.read(|_, banks| banks.primary.stay_params()[0].data().to_vec());
            let report = world.save();
            assert!(report.failed.is_empty(), "{fixture}: {report:?}");
            let (binder, _) =
                decrypt_regulation(&bytes_of(&world, "project/Data0.bdt"), Game::Ds3, &Default::default()).unwrap();
            assert_eq!(copies(binder, NAME), [b"short".to_vec(), data.clone(), data]);
        };
        check();
        world.edit(|project| project.undo(HISTORY).map(drop));
        check();
    }
}

#[test]
fn ds3_a_loose_edit_and_stay_save_preserve_an_unreadable_or_changed_packed_member() {
    const PACKED: &str = "project/Data0.bdt";
    const NAME: &str = "GameProgressParam.param";
    for after_load in [false, true] {
        let world = world_of("ds3_loose", |_| ());
        let (mut binder, compression) =
            decrypt_regulation(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3, &Default::default()).unwrap();
        if after_load {
            world.load().unwrap();
        }
        binder.files.iter_mut().find(|file| named(file, NAME)).unwrap().bytes = b"other".to_vec();
        fs::write(world.folder.join(PACKED), encrypt_regulation(&binder, compression, Game::Ds3, None).unwrap())
            .unwrap();
        if !after_load {
            world.load().unwrap();
        }
        world.change("GameProgressParam");
        change_stay(&world);
        let edited = world.read(|_, banks| loaded(banks));
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        let (saved, _) = decrypt_regulation(&bytes_of(&world, PACKED), Game::Ds3, &Default::default()).unwrap();
        assert_eq!(copies(saved, NAME), [b"other".to_vec()]);
        world.load().unwrap();
        assert_eq!(world.read(|_, banks| loaded(banks)), edited);
    }
}

#[test]
fn ds2_extraction_only_removes_the_loaded_copies() {
    const FILE: &str = "project/enc_regulation.bnd.dcx";
    const NAME: &str = "EnemyParam.param";
    let world = world_of("ds2s_first_loose", |_| ());
    let (mut binder, _) =
        decrypt_regulation(&bytes_of(&world, "game/enc_regulation.bnd.dcx"), Game::Ds2s, &Default::default()).unwrap();
    let first = binder.files.iter_mut().find(|file| named(file, NAME)).unwrap();
    let original = first.clone();
    let skipped = unreadable_type(&first.bytes);
    first.bytes.clone_from(&skipped);
    binder.files.extend([original.clone(), original]);
    fs::write(world.folder.join(FILE), binder.to_bytes().unwrap()).unwrap();
    world.load().unwrap();
    world.change("EnemyParam");
    let row = || world.read(|_, banks| banks.primary.get("EnemyParam").unwrap().param().row_data(2).unwrap().to_vec());
    let edited = row();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let (saved, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap();
    assert_eq!(copies(saved, NAME), [skipped]);
    assert!(world.folder.join("project/Param/EnemyParam.param").exists());
    world.load().unwrap();
    assert_eq!(row(), edited);
}

#[test]
fn ds2_a_distinct_entry_stays_when_extraction_follows_a_converging_edit() {
    const FILE: &str = "project/enc_regulation.bnd.dcx";
    const NAME: &str = "EnemyParam.param";
    let sample = world_of("ds2s_plain", |_| ());
    sample.load().unwrap();
    sample.change("EnemyParam");
    let other = current(&sample, "EnemyParam");
    let world = world_of("ds2s_plain", |_| ());
    let (mut binder, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap();
    let mut second = binder.files.iter().find(|file| named(file, NAME)).unwrap().clone();
    second.bytes.clone_from(&other);
    binder.files.push(second);
    fs::write(world.folder.join(FILE), binder.to_bytes().unwrap()).unwrap();
    world.load().unwrap();
    world.change("EnemyParam");
    assert!(world.save().failed.is_empty());
    let entries = || copies(sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap().0, NAME);
    assert_eq!(entries(), [other.clone(), other.clone()]);
    world.set_settings(|settings| settings.ParamEditor_Loose_Param_Mode_DS2 = true);
    world.edit(|project| project.undo(HISTORY).map(drop));
    assert!(world.save().failed.is_empty());
    assert_eq!(entries(), std::slice::from_ref(&other));
    world.load().unwrap();
    world.change("EnemyParam");
    assert!(world.save().failed.is_empty());
    assert_eq!(entries(), [other]);
}

#[test]
fn ds2_a_loose_param_does_not_replace_its_skipped_regulation_namesake() {
    const FILE: &str = "project/enc_regulation.bnd.dcx";
    const NAME: &str = "MapStateActParam.param";
    const LOOSE: &str = "project/Param/MapStateActParam.param";
    for loose in [false, true] {
        let world = world_of("ds2s_first_loose", |settings| settings.ParamEditor_Loose_Param_Mode_DS2 = loose);
        let (mut binder, _) =
            decrypt_regulation(&bytes_of(&world, "game/enc_regulation.bnd.dcx"), Game::Ds2s, &Default::default())
                .unwrap();
        let entry = binder.files.iter_mut().find(|file| named(file, NAME)).unwrap();
        let skipped = unreadable_type(&entry.bytes);
        entry.bytes.clone_from(&skipped);
        fs::write(world.folder.join(FILE), binder.to_bytes().unwrap()).unwrap();
        let original = from_base64(&fixture("ds2s_repack").files[LOOSE]);
        fs::create_dir_all(world.folder.join("project/Param")).unwrap();
        fs::write(world.folder.join(LOOSE), &original).unwrap();
        world.load().unwrap();
        for param in ["EnemyParam", "MapStateActParam"] {
            world.change(param);
            let report = world.save();
            assert!(report.failed.is_empty(), "{report:?}");
            let (saved, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap();
            assert_eq!(copies(saved, NAME), std::slice::from_ref(&skipped));
        }
        assert_ne!(bytes_of(&world, LOOSE), original);
        let edited = world.read(|_, banks| loaded(banks));
        world.load().unwrap();
        assert_eq!(world.read(|_, banks| loaded(banks)), edited);
    }
}
