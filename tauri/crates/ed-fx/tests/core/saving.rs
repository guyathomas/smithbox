//! What a save does when something changes meanwhile, or when it fails. The plain cases are in `projects`.

use crate::world::*;
use ed_fx::core::binders::EffectTable;
use ed_fx::core::*;
use sb_contract::*;
use sb_edit::Edit;
use sb_fxmodel::fx_model::{FxEffect, FxrEffect};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

const COMMON: &str = "/sfx/sfxbnd_commoneffects.ffxbnd.dcx";
const MAP: &str = "/sfx/sfxbnd_m10.ffxbnd.dcx";
const CHARACTER: &str = "/sfx/sfxbnd_c2040.ffxbnd.dcx";

/// The bytes that a binder of the project has of an effect.
fn stored(world: &World, binder: &str, id: i32) -> Vec<u8> {
    world.bytes_in(&format!("project{binder}"), &format!("f{id:09}.fxr"))
}

fn has(world: &World, binder: &str, id: i32) -> bool {
    world.names_in(&format!("project{binder}")).contains(&format!("f{id:09}.fxr"))
}

fn now(world: &World, doc: DocId) -> Vec<u8> {
    world.read(|bank| bank.source(doc).unwrap().to_bytes().unwrap())
}

fn saved(world: &World, doc: DocId) -> Vec<u8> {
    world.read(|bank| bank.saved_source(doc).unwrap().unwrap().to_bytes().unwrap())
}

/// Refuses to write a file for as long as the switch is on.
fn refuse(world: &World, path: &'static str) -> Arc<AtomicBool> {
    let is_on = Arc::new(AtomicBool::new(true));
    let switch = is_on.clone();
    world.before_write(move |written| match switch.load(Relaxed) && written == path {
        true => Err(AppError::internal("The disk is full")),
        false => Ok(()),
    });
    is_on
}

// ---- Changes during a save ----

#[test]
fn an_edit_during_a_save_stays_unsaved() {
    let world = World::of("er_files");
    let main = world.main(300);
    world.put(main, &sample("rich_ER.fxr"));
    let effect = world.effect_for(main, &sample("mixed_ER.fxr"));
    world.during_the_save(move |project| project.execute(HISTORY, Box::new(Replace { doc: main, effect })).map(drop));
    let report = world.save();
    assert_eq!((report.saved.len(), report.failed.len()), (3, 0));
    assert!(world.is_unsaved(main));
    let first = saved(&world, main);
    assert_ne!(first, now(&world, main));
    for binder in [COMMON, MAP, CHARACTER] {
        assert_eq!(stored(&world, binder, 300), first, "{binder}");
    }
    // Back to what was saved, and to the edit again. As in C#, an undo counts as an edit
    world.undo();
    assert!(world.is_unsaved(main));
    assert_eq!(world.save_all().len(), 3);
    assert_eq!(stored(&world, MAP, 300), first);
    world.edit(|project| project.redo(HISTORY)).unwrap();
    assert_eq!(world.save_all().len(), 3);
    assert_eq!(stored(&world, MAP, 300), saved(&world, main));
    assert_ne!(stored(&world, MAP, 300), first);
}

#[test]
fn an_edit_in_place_during_a_save_isnt_written() {
    let world = World::of("er_files");
    let main = world.main(310);
    world.put(main, &sample("shared_ER.fxr"));
    let revision = world.read(|bank| bank.entry(main).unwrap().revision());
    world.during_the_save(move |project| project.execute(HISTORY, Box::new(SetId { doc: main, id: 7 })).map(drop));
    world.save();
    assert!(world.is_unsaved(main));
    assert_eq!(world.read(|bank| bank.entry(main).unwrap().revision()), revision + 1);
    let read = |bytes: &[u8]| world.read(|bank| bank.format().read(bytes, false).unwrap().effect_id());
    assert_eq!(read(&stored(&world, COMMON, 310)), 310);
    assert_eq!(read(&now(&world, main)), 7);
    world.save_all();
    assert_eq!(read(&stored(&world, COMMON, 310)), 7);
}

#[test]
fn an_effect_that_is_deleted_during_a_save_is_removed_by_the_next() {
    // The making of one is undone, and another is deleted
    for is_undone in [true, false] {
        let world = World::of("er_files");
        let new = world.make(5, &sample("small_ER.fxr"), &[COMMON, MAP]);
        world.presence(&[new], true);
        world.during_the_save(move |project| match is_undone {
            true => project.undo(HISTORY).map(drop),
            false => project.execute(HISTORY, Box::new(Presence { main: new, add: false })).map(drop),
        });
        assert!(world.save().failed.is_empty());
        assert!(has(&world, COMMON, 5) && has(&world, MAP, 5));
        assert!(world.read(|bank| bank.get(5).is_none() && bank.is_id_taken(5)));
        assert_eq!(world.read(|bank| bank.deleted().map(FxEntry::id).collect::<Vec<_>>()), [new]);
        assert_eq!(world.unsaved(), [COMMON, MAP].map(|path| format!("{path} (remove f000000005)")));
        assert_eq!(world.save_all().len(), 2);
        assert!(!has(&world, COMMON, 5) && !has(&world, MAP, 5));
        assert!(world.read(|bank| bank.deleted().next().is_none() && !bank.is_id_taken(5)));
    }
}

/// C# loses the files of an effect that isn't loaded.
#[test]
fn an_effect_that_is_restored_during_a_save_is_written_by_the_next() {
    let world = World::of("er_files");
    let main = world.main(300);
    let before = now(&world, main);
    world.presence(&[main], false);
    world.during_the_save(|project| project.undo(HISTORY).map(drop));
    assert!(world.save().failed.is_empty());
    assert!([COMMON, MAP, CHARACTER].iter().all(|binder| !has(&world, binder, 300)));
    assert!(world.read(|bank| bank.has(main) && bank.entry(main).unwrap().is_moved()));
    assert_eq!(world.edit(|project| Ok(unsaved_entries(project))), [main]);
    assert_eq!(world.unsaved(), [CHARACTER, COMMON, MAP].map(|path| format!("{path} (f000000300)")));
    assert_eq!(world.save_all().len(), 3);
    assert!([COMMON, MAP, CHARACTER].iter().all(|binder| stored(&world, binder, 300) == before));
    assert!(world.read(|bank| bank.entry(main).unwrap().effect().is_none()), "it didn't need to be read");
}

#[test]
fn a_move_during_a_save_is_done_by_the_next() {
    let world = World::of("er_files");
    let main = world.main(301);
    world.move_to(main, &[COMMON, MAP]);
    let place = world.read(|bank| bank.place_in(&world_binder(bank, main, COMMON), bank.entry(main).unwrap()));
    world.during_the_save(move |project| {
        project.execute(HISTORY, Box::new(Move { doc: main, binders: vec![place] })).map(drop)
    });
    assert!(world.save().failed.is_empty());
    assert!(has(&world, MAP, 301));
    assert_eq!(world.unsaved(), [format!("{COMMON} (f000000301)"), format!("{MAP} (remove f000000301)")]);
    world.save_all();
    assert!(!has(&world, MAP, 301) && has(&world, COMMON, 301));
}

fn world_binder(bank: &FxBank, doc: DocId, path: &str) -> sb_project::project_model::FileEntry {
    let places = bank.entry(doc).unwrap().binders();
    places.iter().find(|place| place.path().as_str() == path).unwrap().binder.clone()
}

#[test]
fn a_second_import_checks_the_member_written_by_the_first_save() {
    let effect = sample("small_ER.fxr");
    let file = "sfx/tex/s00001_a.tpf";
    let path = format!("project{COMMON}");
    let binder = |data: &[u8]| bnd4(&[(0, "f000000300.fxr", &effect), (100_000, file, data)]);
    let world = World::new(ProjectType::ER, &[(path.clone(), binder(b"initial"))].into());
    let main = world.main(300);
    let stage = |data: &[u8]| world.stage(main, 1, ResourceKind::Texture, None, data.to_vec());
    assert!(stage(b"first").is_replacing);
    world.save_all();
    let first = world.file(&path);
    assert_eq!(world.bytes_in(&path, "s00001_a.tpf"), b"first");

    assert!(stage(b"second").is_replacing);
    // Returning to the original input is itself a change since the last successful save.
    let external = binder(b"initial");
    world.write(&path, &external);
    let report = world.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.file(&path), external);
    assert_eq!(world.read(|bank| bank.pending_resources().len()), 1);

    world.write(&path, &first);
    world.save_all();
    assert_eq!(world.bytes_in(&path, "s00001_a.tpf"), b"second");
}

#[test]
fn duplicate_names_at_index_time_are_not_a_review_of_both_files() {
    let effect = sample("small_ER.fxr");
    let path = format!("project{COMMON}");
    let files: [(i32, &str, &[u8]); 3] = [
        (0, "f000000300.fxr", &effect),
        (100_000, "sfx/tex/s00001_a.tpf", b"one"),
        (100_001, "other/S00001_A.TPF", b"two"),
    ];
    let world = World::new(ProjectType::ER, &[(path.clone(), bnd4(&files))].into());
    world.stage(world.main(300), 1, ResourceKind::Texture, None, b"new".to_vec());
    for current in [bnd4(&files), bnd4(&files[..2])] {
        world.write(&path, &current);
        assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(world.file(&path), current);
        assert_eq!(world.read(|bank| bank.pending_resources().len()), 1);
    }
    // Even a single remaining occurrence cannot identify which one the user meant.
    world.project_files().redirect_writes(&world.folder.join("recovery")).unwrap();
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    assert!(!world.folder.join(format!("recovery{COMMON}")).exists());
}

#[test]
fn recovery_requires_the_same_unique_fx_resource_but_allows_a_newer_payload() {
    let effect = sample("small_ER.fxr");
    let path = format!("project{COMMON}");
    let name = "sfx/tex/s00001_a.tpf";
    let other = "other/S00001_A.TPF";
    let member = (0, "f000000300.fxr", effect.as_slice());
    let initial = bnd4(&[member, (100_000, name, b"original")]);
    let world = World::new(ProjectType::ER, &[(path.clone(), initial)].into());
    world.stage(world.main(300), 1, ResourceKind::Texture, None, b"pending".to_vec());
    let changed = bnd4(&[member, (100_000, name, b"newer"), (100_001, "other.bin", b"also newer")]);
    world.write(&path, &changed);
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);

    let copy = format!("recovery{COMMON}");
    world.project_files().redirect_writes(&world.folder.join("recovery")).unwrap();
    for unsafe_binder in [
        bnd4(&[member]),
        bnd4(&[member, (100_000, other, b"newer")]),
        bnd4(&[member, (100_000, name, b"newer"), (100_001, other, b"duplicate")]),
    ] {
        world.write(&path, &unsafe_binder);
        assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(world.file(&path), unsafe_binder);
        assert!(!world.folder.join(&copy).exists());
    }
    world.write(&path, &changed);
    assert_eq!(world.save_all(), [COMMON]);
    assert_eq!(world.file(&path), changed);
    assert_eq!(world.bytes_in(&copy, "s00001_a.tpf"), b"pending");
    assert_eq!(world.bytes_in(&copy, "other.bin"), b"also newer");
}

#[test]
fn an_import_during_a_save_waits_for_the_next() {
    let file = "s00310_a.tpf";
    let world = World::of("er_files");
    let main = world.main(310);
    let kind = ResourceKind::Texture;
    let first = world.stage(main, 310, kind, None, b"first".to_vec());
    assert_eq!((first.file_name.as_str(), first.is_replacing), (file, false));
    world.during_the_save(move |project| {
        let bank = project.parts.get_mut::<FxBank>()?;
        bank.stage(main, 310, kind, None, b"second".to_vec(), None).map(drop)
    });
    assert!(world.save().failed.is_empty());
    assert_eq!(world.bytes_in(&format!("project{COMMON}"), file), b"first");
    let second = world.read(|bank| bank.pending_resource(kind, "S00310_a").unwrap().clone());
    assert_eq!(world.unsaved(), [format!("{COMMON} ({file})")]);
    // Taking it back leaves what the binder has by now
    let take_back = |resource: &Arc<PendingResource>| {
        world.edit(|project| Ok(project.parts.get_mut::<FxBank>()?.remove_pending(resource)))
    };
    let is_there = || world.read(|bank| bank.resources(kind).get("s00310_a").map(|found| found.places.len()));
    assert!(!take_back(&first) && take_back(&second));
    assert_eq!(is_there(), Some(1));

    let third = world.stage(main, 310, kind, None, b"third".to_vec());
    assert!(third.is_replacing);
    let taken = third.clone();
    world.during_the_save(move |project| {
        assert!(project.parts.get_mut::<FxBank>()?.remove_pending(&taken));
        Ok(())
    });
    world.save_all();
    assert_eq!(world.bytes_in(&format!("project{COMMON}"), file), b"third", "it was being written already");
    assert_eq!(is_there(), Some(1));
}

/// Without folders in the names, the one that waits is called as the one that was written.
#[test]
fn an_import_with_a_plain_name_during_a_save() {
    let effect = sample("small_ER.fxr");
    let files: [(i32, &str, &[u8]); 2] = [(0, "f000000300.fxr", &effect), (100_000, "s00001_a.tpf", b"TPF\0")];
    let world = World::new(ProjectType::ER, &[(format!("game{COMMON}"), bnd4(&files))].into());
    let main = world.main(300);
    let kind = ResourceKind::Texture;
    world.stage(main, 2, kind, None, b"first".to_vec());
    world.during_the_save(move |project| {
        let bank = project.parts.get_mut::<FxBank>()?;
        bank.stage(main, 2, kind, None, b"second".to_vec(), None).map(drop)
    });
    assert!(world.save().failed.is_empty());
    let second = world.read(|bank| bank.pending_resource(kind, "s00002_a").unwrap().clone());
    assert!(world.edit(|project| Ok(project.parts.get_mut::<FxBank>()?.remove_pending(&second))));
    assert!(world.read(|bank| bank.resources(kind).get("s00002_a").is_some()), "the binder has it");
}

#[test]
fn samples_are_files_of_the_game() {
    let world = World::of("er_files");
    let [map, common] = [10_000_000, 310].map(|id| world.main(id));
    let kind = ResourceKind::Texture;
    let known = |binder: &str| world.sample_of(kind, &world.binder(binder)).unwrap().bytes.clone();
    let before = known(MAP);
    assert_eq!(before, known(COMMON), "the binder has no textures of its own");
    world.stage(map, 9, kind, None, b"new".to_vec());
    assert_eq!(known(MAP), before, "one that waits is in no file yet");
    world.save_all();
    assert_eq!(known(MAP), b"new");

    // One that an import kept isn't used any more after a save
    let bytes = crate::import::texture(crate::import::BC3).1;
    assert_ne!(known(COMMON), bytes);
    let path = world.folder.join("a.tpf");
    std::fs::write(&path, &bytes).unwrap();
    let new = NewImport { doc: common, kind, id: 300, texture_type: None, path };
    let codec = crate::import::Codec::default();
    let import = import_resource(&world.cx(), &new, &codec).unwrap();
    assert!(import.is_replacing);
    world.save_all();
    assert_eq!(known(COMMON), *import.bytes);
}

// ---- What fails ----

#[test]
fn a_binder_that_fails_holds_only_its_effects() {
    let world = World::of("er_files");
    let docs = [300, 301, 310, 10_000_000].map(|id| world.main(id));
    let [in_all, common, deleted, map] = docs;
    let before = saved(&world, in_all);
    world.put(in_all, &sample("rich_ER.fxr"));
    world.put(common, &sample("rich_ER.fxr"));
    world.put(map, &sample("rich_ER.fxr"));
    world.move_to(deleted, &[COMMON, MAP]);
    let import = world.stage(in_all, 9, ResourceKind::Texture, None, b"new".to_vec());
    assert_eq!(import.binders().count(), 3);
    let is_full = refuse(&world, MAP);
    let report = world.save();
    assert_eq!(report.failed.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), [MAP]);
    assert_eq!(report.saved, [CHARACTER, COMMON]);
    assert_eq!(docs.map(|doc| world.is_unsaved(doc)), [true, false, true, true]);
    assert_eq!(saved(&world, in_all), before, "it isn't in all binders yet");
    assert_eq!(world.read(|bank| bank.entry(deleted).unwrap().on_disk().len()), 1);
    assert_eq!(world.read(|bank| bank.pending_resources().len()), 1);
    assert!(!world.folder.join(format!("project{MAP}")).exists());

    is_full.store(false, Relaxed);
    assert_eq!(world.save_all().len(), 3);
    assert_eq!(world.read(|bank| bank.pending_resources().len()), 0);
    assert_eq!(world.bytes_in(&format!("project{MAP}"), "s00009_a.tpf"), b"new");
    assert!([COMMON, MAP, CHARACTER].iter().all(|binder| stored(&world, binder, 300) == saved(&world, in_all)));
    assert!(has(&world, MAP, 310));
}

#[test]
fn files_of_a_deleted_effect_are_removed_one_after_the_other() {
    let world = World::of("er_files");
    let main = world.main(300);
    world.presence(&[main], false);
    let is_full = refuse(&world, MAP);
    assert_eq!(world.save().failed.len(), 1);
    assert_eq!(world.unsaved(), [format!("{MAP} (remove f000000300)")]);
    assert!(world.read(|bank| bank.is_id_taken(300)), "a new effect can't have it until the last file is gone");
    is_full.store(false, Relaxed);
    assert_eq!(world.save_all(), [MAP]);
    assert!(!world.read(|bank| bank.is_id_taken(300)));
    // Its step is still there
    world.undo();
    assert_eq!(world.save_all().len(), 3);
    assert!(has(&world, MAP, 300));
}

/// One that the format can't have.
fn unwritable(world: &World, doc: DocId) -> Arc<FxEffect> {
    let effect = world.effect_for(doc, &sample("rich_ER.fxr"));
    let FxEffect::Fxr(effect) = &*effect else { panic!("it is an FXR") };
    let mut fxr = effect.fxr().clone();
    let condition = fxr.states.iter_mut().flat_map(|state| &mut state.conditions).next().unwrap();
    condition.operator = 9;
    let effect: FxEffect = FxrEffect::new(fxr, effect.schema().clone(), effect.game()).into();
    assert!(effect.to_bytes().is_err());
    Arc::new(effect)
}

#[test]
fn an_effect_that_cant_be_written_holds_no_others() {
    let world = World::of("er_files");
    let [in_all, common] = [300, 301].map(|id| world.main(id));
    let before = saved(&world, in_all);
    world.execute(Replace { doc: in_all, effect: unwritable(&world, in_all) });
    world.put(common, &sample("small_ER.fxr"));
    let report = world.save();
    // One binder has the other effect too. In the others there is nothing else to write
    let failed = |report: &SaveReport| report.failed.iter().map(|file| file.name.clone()).collect::<Vec<_>>();
    assert_eq!(failed(&report), [CHARACTER, MAP]);
    assert!(report.failed.iter().all(|file| file.error.message.contains("f000000300") && file.error.details.is_some()));
    assert_eq!(report.saved, [COMMON]);
    assert_eq!((world.is_unsaved(in_all), world.is_unsaved(common)), (true, false));
    assert_eq!((stored(&world, COMMON, 300), saved(&world, in_all)), (before.clone(), before));

    // Alone it is a binder that failed, and nothing is written
    let report = world.save();
    assert_eq!((report.saved.len(), report.failed.len()), (0, 3));
    world.undo();
    world.undo();
    world.save_all();

    // Where the first of the binders is written, the effect itself is what failed
    world.execute(Replace { doc: common, effect: unwritable(&world, common) });
    world.put(world.main(310), &sample("small_ER.fxr"));
    let report = world.save();
    assert_eq!((failed(&report), report.saved), (vec!["f000000301".to_owned()], vec![COMMON.to_owned()]));
    assert_eq!(world.edit(|project| Ok(unsaved_entries(project))), [common]);
}

#[test]
fn binders_that_others_changed() {
    let world = World::of("er_files");
    let [in_all, common] = [300, 301].map(|id| world.main(id));
    world.put(in_all, &sample("rich_ER.fxr"));
    world.put(common, &sample("rich_ER.fxr"));
    // One is damaged, and the other has lost an effect
    std::fs::create_dir_all(world.folder.join("project/sfx")).unwrap();
    world.write(&format!("project{MAP}"), b"BND4 and nothing more");
    let kept = sample("small_ER.fxr");
    world.write(&format!("project{COMMON}"), &bnd4(&[(0, "N:\\GR\\sfx\\effect\\f000000300.fxr", &kept)]));
    let report = world.save();
    let failed: Vec<_> = report.failed.iter().map(|file| file.name.clone()).collect();
    assert_eq!(failed, [MAP.to_owned(), format!("{COMMON} (f000000301)")]);
    assert_eq!(report.saved, [CHARACTER, COMMON]);
    assert!(world.is_unsaved(in_all) && world.is_unsaved(common));
    assert_ne!(stored(&world, COMMON, 300), kept);
    assert_eq!(world.file(&format!("project{MAP}")), b"BND4 and nothing more", "a damaged file isn't written over");
}

// ---- Lists and what is chosen ----

/// C# keeps the other list in the files.
#[test]
fn a_replaced_list_comes_back_with_an_undo() {
    let world = World::of("er_files");
    let main = world.main(300);
    let list = || world.bytes_in(&format!("project{COMMON}"), "f000000300.ffxreslist");
    let other = ResourceList { content: Some(b"other.tif\r\n"[..].into()), is_replacing: true, copy_of: None };
    world.execute(SetList { doc: main, list: other });
    world.save_all();
    assert!(list().starts_with(b"other.tif\r\n"));
    world.undo();
    let old = world.read(|bank| bank.entry(main).unwrap().resource_list().content.clone()).unwrap();
    assert!(world.is_unsaved(main));
    world.save_all();
    assert!(list().starts_with(&old) && !list().starts_with(b"other"));
}

#[test]
fn only_what_is_chosen_is_written() {
    let world = World::of("er_files");
    let [in_all, common, map] = [300, 301, 10_000_000].map(|id| world.main(id));
    world.put(common, &sample("rich_ER.fxr"));
    world.put(map, &sample("rich_ER.fxr"));
    world.presence(&[in_all], false);
    let chosen = |docs: Vec<DocId>| save(&world.cx(), |_| Ok(docs)).unwrap();
    let report = chosen(vec![common, common, in_all, DocId(9999)]);
    assert_eq!((report.saved.len(), report.failed.len()), (3, 0), "the files of deleted effects are always removed");
    assert_eq!(world.unsaved(), [format!("{MAP} (f010000000)")]);
    assert_eq!(chosen(vec![]), SaveReport::default());
    assert_eq!(chosen(vec![map]).saved, [MAP]);
    assert!(world.unsaved().is_empty());

    // As in C#, the file in the binder that an effect leaves goes at once. The effect stays unsaved until it is chosen
    world.move_to(common, &[MAP]);
    world.put(map, &sample("small_ER.fxr"));
    assert_eq!(chosen(vec![map]).saved, [MAP, COMMON]);
    assert!(!has(&world, COMMON, 301) && !has(&world, MAP, 301));
    assert!(world.is_unsaved(common));
    assert_eq!(world.save_all(), [MAP]);
    assert!(has(&world, MAP, 301));
}

#[test]
fn entries_that_nothing_leads_to_are_closed() {
    let world = World::of("er_files");
    let count = || world.edit(close_unused);
    assert_eq!(count(), 0);
    let never_added = world.make(5, &sample("small_ER.fxr"), &[COMMON]);
    assert_eq!(count(), 1);
    assert!(world.host.edit_project(world.id, |project| open_effect(project, never_added)).is_err());

    let new = world.make(5, &sample("small_ER.fxr"), &[COMMON]);
    world.presence(&[new], true);
    assert_eq!(count(), 0);
    world.undo();
    assert_eq!(count(), 0, "it can be done again");
    let deleted = world.main(301);
    world.presence(&[deleted], false);
    assert_eq!(count(), 1, "that is over with the next step");
    assert!(world.edit(|project| Ok(!project.documents().is_open(new))));
    world.save_all();
    assert_eq!(count(), 0, "the undo has the deleted one");
    world.edit(|project| project.forget(HISTORY));
    assert_eq!(count(), 1);
    assert!(!world.read(|bank| bank.is_id_taken(301)));
}

// ---- Tables ----

const TABLES: &str = "/sfx/sfx9999.ffxbnd.dcx";

fn records(world: &World, table: &str) -> Vec<(i32, Vec<u8>)> {
    let table = EffectTable::read(&world.bytes_in(&format!("project{TABLES}"), table)).unwrap();
    table.records().iter().map(|(id, record)| (*id, record.clone())).collect()
}

/// An edit outside the FX bank, applied to both project copies.
fn set_table_row(world: &World, name: &str, id: i32, value: u8) {
    use ed_fx::core::binders::SfxBinder;

    let target = format!("project{TABLES}");
    let (mut binder, _) = SfxBinder::read(&world.file(&target), true, &Default::default()).unwrap();
    let file = binder.files_mut().iter_mut().find(|file| file.name.as_deref() == Some(name)).unwrap();
    let mut table = EffectTable::read(&file.bytes).unwrap();
    let _ = table.remove(id);
    assert!(table.add(id, &vec![value; table.record_size()]));
    file.bytes = table.to_bytes();
    let changed = binder.to_bytes().unwrap();
    world.write(&target, &changed);
    world.write(target.strip_suffix(".dcx").unwrap(), &changed);
}

#[test]
fn undo_of_a_new_effect_preserves_an_unrelated_ds2_record_after_a_retry() {
    let world = with_tables();
    let new = like_10(&world, 31);
    world.presence(&[new], true);
    set_table_row(&world, BOTH_TABLES[0], 31, 71);
    let before = record_of(&world, 31);
    assert!(before[0].is_some() && before[1].is_none());
    let blocked = refuse(&world, TABLES);
    assert_eq!(world.save().failed.len(), 1);
    assert!(world.is_unsaved(new));
    assert_eq!(record_of(&world, 31), before);
    blocked.store(false, Relaxed);
    world.save_all();
    let added = record_of(&world, 31);
    assert_eq!(added[0], before[0]);
    assert!(added[1].is_some());

    world.undo();
    world.save_all();
    assert_eq!(record_of(&world, 31), before);
    world.edit(|project| project.redo(HISTORY));
    world.save_all();
    assert_eq!(record_of(&world, 31), added);
    set_table_row(&world, BOTH_TABLES[1], 31, added[1].as_ref().unwrap()[4].wrapping_add(1));
    let external = record_of(&world, 31);
    assert_ne!(external[1], added[1]);
    world.undo();
    world.save_all();
    assert_eq!(record_of(&world, 31), external);
}

#[test]
fn undo_after_a_partial_save_removes_only_the_ds2_rows_that_were_added() {
    let world = with_tables();
    let other = "/sfx/sfx5035.ffxbnd.dcx";
    let new = world.make(31, &sample("ds2_random8.bin"), &[other]);
    world.execute(SetRecord { doc: new, record: RecordState::needed(Some(30)) });
    world.presence(&[new], true);
    set_table_row(&world, BOTH_TABLES[1], 31, 73);
    let before = record_of(&world, 31);
    assert!(before[0].is_none() && before[1].is_some());
    let blocked = refuse(&world, other);
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.saved, [TABLES]);
    assert!(record_of(&world, 31)[0].is_some());
    world.undo();
    blocked.store(false, Relaxed);
    assert_eq!(world.save_all(), [TABLES]);
    assert_eq!(record_of(&world, 31), before);
}

#[test]
fn ds2s_table_ownership_survives_a_second_binder_retry_and_same_id_takeover() {
    let world = World::of("ds2s_tables");
    world.put(world.main(20), &sample("ds2_random8.bin"));
    world.save_all();
    let append = "/sfx/sfx9999_Append.ffxbnd.dcx";
    let added_to_append = || {
        let table = world.bytes_in(&format!("project{append}"), BOTH_TABLES[0]);
        EffectTable::read(&table).unwrap().records().contains_key(&31)
    };
    set_table_row(&world, BOTH_TABLES[0], 31, 72);
    let before = record_of(&world, 31);
    let first = like_10(&world, 31);
    world.presence(&[first], true);
    let blocked = refuse(&world, append);
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.saved, [TABLES]);
    blocked.store(false, Relaxed);
    world.save_all();
    assert!(added_to_append());
    let second = world.make(31, &sample("ds2_random9.bin"), &[TABLES]);
    world.execute(exchange(first, second));
    world.save_all();
    world.presence(&[second], false);
    world.save_all();
    assert_eq!(record_of(&world, 31), before);
    assert!(!added_to_append());
}

/// C# loses the record.
#[test]
fn records_that_a_save_removes_come_back() {
    let world = World::of("ds2_tables");
    let main = world.main(30);
    world.put(world.main(10), &sample("ds2_random8.bin"));
    world.save_all();
    let tables = ["sfxParameter.sfxparam", "sfxDebugParameter.sfxparam"];
    let before = tables.map(|table| records(&world, table));
    world.presence(&[main], false);
    world.during_the_save(|project| project.undo(HISTORY).map(drop));
    assert!(world.save().failed.is_empty());
    assert!(records(&world, tables[0]).iter().all(|(id, _)| *id != 30));
    assert!(world.read(|bank| bank.entry(main).unwrap().record().is_needed));
    assert!(!world.unsaved().is_empty());
    world.save_all();
    assert_eq!(tables.map(|table| records(&world, table)), before);
    assert!(!world.read(|bank| bank.entry(main).unwrap().record().is_needed));
}

/// C# forgets the record, because the files of the effect are gone.
#[test]
fn a_table_that_couldnt_be_written_is_written_by_the_next_save() {
    let world = World::of("ds2_tables");
    let main = world.main(5000);
    let is_full = refuse(&world, TABLES);
    world.presence(&[main], false);
    assert_eq!(world.save().failed.len(), 1);
    let left = || world.read(|bank| bank.deleted().map(FxEntry::id).collect::<Vec<_>>());
    assert!(world.is_unsaved(main) && left() == [main]);
    assert_eq!(world.unsaved(), [format!("{TABLES} (remove f0005000)")]);
    is_full.store(false, Relaxed);
    assert_eq!(world.save_all(), [TABLES]);
    assert!(left().is_empty() && !world.is_unsaved(main));
    assert!(records(&world, "sfxParameter.sfxparam").iter().all(|(id, _)| *id != 5000));

    // The table has the record of a new effect, but its own binder failed, and it is taken back
    let other = "/sfx/sfx5035.ffxbnd.dcx";
    let is_full = refuse(&world, other);
    let new = world.make(31, &sample("ds2_random8.bin"), &[other]);
    world.execute(SetRecord { doc: new, record: RecordState::needed(Some(30)) });
    world.presence(&[new], true);
    assert_eq!(world.save().failed.len(), 1);
    world.undo();
    is_full.store(false, Relaxed);
    assert_eq!(world.unsaved(), [format!("{TABLES} (remove f0000031)")]);
    assert_eq!(world.save_all(), [TABLES]);
    assert!(records(&world, "sfxParameter.sfxparam").iter().all(|(id, _)| *id != 31));
}

#[test]
fn a_record_stays_with_the_id() {
    let world = World::of("ds2_tables");
    let main = world.main(30);
    let new = world.make(30, &sample("ds2_random8.bin"), &[TABLES]);
    world.put(world.main(10), &sample("ds2_random8.bin"));
    world.save_all();
    let before = records(&world, "sfxParameter.sfxparam");
    // The new one asks for no record, because there is one
    world.execute(exchange(main, new));
    world.save_all();
    assert_eq!(records(&world, "sfxParameter.sfxparam"), before);
    assert!(world.read(|bank| bank.deleted().next().is_none()));
    world.undo();
    world.save_all();
    assert_eq!(records(&world, "sfxParameter.sfxparam"), before);
    // It goes with whoever had the id last
    world.edit(|project| project.redo(HISTORY));
    world.presence(&[new], false);
    world.save_all();
    assert!(records(&world, "sfxParameter.sfxparam").iter().all(|(id, _)| *id != 30));
}

#[test]
fn a_record_that_is_asked_for_during_a_save_is_made_by_the_next() {
    let world = World::of("ds2_tables");
    let new = world.make(31, &sample("ds2_random8.bin"), &[TABLES]);
    world.execute(SetRecord { doc: new, record: RecordState::needed(Some(30)) });
    world.presence(&[new], true);
    let is_needed = || world.read(|bank| bank.entry(new).unwrap().record().is_needed);
    world.during_the_save(move |project| {
        let mut record = RecordState::needed(None);
        record.keep(&sb_project::vfs::VfsPath::new(TABLES)?, "sfxparameter.SFXPARAM", vec![9; 64]);
        project.execute(HISTORY, Box::new(SetRecord { doc: new, record })).map(drop)
    });
    assert!(world.save().failed.is_empty());
    assert!(is_needed());
    let like_30 = records(&world, "sfxParameter.sfxparam").into_iter().filter(|(id, _)| [30, 31].contains(id));
    let like_30: Vec<_> = like_30.map(|(_, record)| record[4..].to_vec()).collect();
    assert_eq!(like_30[0], like_30[1]);
    world.save_all();
    assert!(!is_needed());
}

#[test]
fn a_damaged_table_is_left_as_it_is() {
    let effect = sample("ds2_random8.bin");
    let good = [b"sfxd\x01\0\0\0\x01\0\0\0\x20\0\0\0".to_vec(), vec![0; 16], vec![3, 0, 0, 0, 9, 9, 9, 9]].concat();
    let files: [(i32, &str, &[u8]); 3] = [
        (0, "effect\\f0000003.ffx", &effect),
        (50_000, "sfxParameter.sfxparam", b"sfxp and nothing more"),
        (50_001, "sfxDebugParameter.sfxparam", &good),
    ];
    let world = World::new(ProjectType::DS2, &[(format!("game{TABLES}"), bnd4(&files))].into());
    assert_eq!(world.read(|bank| bank.table_binders().len()), 1);
    let new = world.make(4, &effect, &[TABLES]);
    world.execute(SetRecord { doc: new, record: RecordState::needed(None) });
    world.presence(&[new], true);
    for count in [2, 1] {
        if count == 1 {
            world.presence(&[world.main(3)], false);
        }
        let report = world.save();
        assert_eq!((report.failed.len(), report.warnings.len()), (0, 1));
        assert!(report.warnings[0].contains("sfxParameter.sfxparam"), "{report:?}");
        assert_eq!(records(&world, "sfxDebugParameter.sfxparam").len(), count);
        assert_eq!(world.bytes_in(&format!("project{TABLES}"), "sfxParameter.sfxparam"), b"sfxp and nothing more");
        assert!(world.read(|bank| bank.entry(new).unwrap().record().is_needed), "one table still has none");
    }
}

#[test]
fn a_binder_and_its_plain_twin_are_written_together() {
    let world = World::of("ds2_tables");
    let main = world.main(20);
    world.put(main, &sample("ds2_random8.bin"));
    let twin = "/sfx/sfx9999.ffxbnd";
    let is_full = refuse(&world, twin);
    let report = world.save();
    assert_eq!(report.failed.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), [TABLES]);
    assert!(world.is_unsaved(main));
    is_full.store(false, Relaxed);
    assert_eq!(world.save_all(), [TABLES]);
    let bytes = |path: &str| world.bytes_in(&format!("project{path}"), "f0000020.ffx");
    assert_eq!(bytes(TABLES), bytes(twin));
    assert_eq!(bytes(TABLES), saved(&world, main));
}

#[test]
fn an_effect_edit_alone_protects_an_independent_or_racing_plain_twin() {
    for (case, path, other, id, example) in [
        ("ds2_tables", TABLES, "sfx9999res", 20, "ds2_random8.bin"),
        ("des_files", DES_MAIN, "ds_sfxbnd_commoneffects", 700, "des_random8.bin"),
    ] {
        let world = World::of(case);
        let main = world.main(id);
        world.put(main, &sample(example));
        assert_eq!(world.read(|bank| bank.pending_resources().len()), 0);
        let packed = world.file(&format!("game{path}"));
        let plain = sb_containers::decompress(&packed).unwrap().0;
        let independent = world.file(&format!("game/sfx/{other}.ffxbnd"));
        let target = format!("project{path}");
        let twin = target.strip_suffix(".dcx").unwrap();
        std::fs::create_dir_all(world.folder.join("project/sfx")).unwrap();
        world.write(&target, &packed);
        world.write(twin, &independent);
        let conflict = || {
            let report = world.save();
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
            assert!(world.is_unsaved(main));
            assert_eq!(world.file(&target), packed);
            assert_eq!(world.file(twin), independent);
        };
        conflict();
        world.write(twin, &plain);
        let (changed, destination) = (independent.clone(), world.folder.join(twin));
        world.before_write(move |name| {
            if name == path {
                std::fs::write(&destination, &changed).unwrap();
            }
            Ok(())
        });
        conflict();
        world.before_write(|_| Ok(()));
        world.write(twin, &plain);
        assert_eq!(world.save_all(), [path]);
        assert_eq!(sb_containers::decompress(&world.file(&target)).unwrap().0, world.file(twin));
        assert_eq!(world.bytes_in(twin, &format!("f{id:07}.ffx")), saved(&world, main));
    }
}

const DES_MAIN: &str = "/sfx/ds_sfxbnd_main.ffxbnd.dcx";

fn stage_texture(world: &World, path: &str) {
    let binder = world.binder(path);
    world.edit(|project| {
        project.parts.get_mut::<FxBank>()?.stage_file(
            ResourceKind::Texture,
            "s1",
            "s1.tpf",
            b"new".to_vec(),
            &[binder],
            None,
        )?;
        project.update_unsaved();
        Ok(())
    });
}

fn recover_native_twin(case: &str, path: &str, other: &str) {
    let world = World::of(case);
    let target = format!("project{path}");
    let twin = target.strip_suffix(".dcx").unwrap();
    let original = world.file(&format!("game{}", path.strip_suffix(".dcx").unwrap()));
    let independent = world.file(&format!("game/sfx/{other}.ffxbnd"));
    std::fs::create_dir_all(world.folder.join("project/sfx")).unwrap();
    // A tool has repacked the .dcx as a native BND3 (DES) or BND4 (DS2).
    world.write(&target, &original);
    world.write(twin, &independent);
    stage_texture(&world, path);
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    world.project_files().redirect_writes(&world.folder.join("recovery")).unwrap();
    assert_eq!(world.save_all(), [path]);
    assert_eq!(world.file(&target), original);
    assert_eq!(world.file(twin), independent);
    let copy = format!("recovery{path}");
    let mirror = copy.strip_suffix(".dcx").unwrap();
    assert_eq!(world.file(&copy), world.file(mirror));
    assert!(!sb_containers::is_dcx(&world.file(&copy)));
    assert_eq!(world.bytes_in(mirror, "s1.tpf"), b"new");
}

#[test]
fn a_native_ds2_binder_under_a_dcx_name_recovers_both_files() {
    recover_native_twin("ds2_tables", TABLES, "sfx9999res");
}

#[test]
fn a_native_des_binder_under_a_dcx_name_recovers_both_files() {
    recover_native_twin("des_files", DES_MAIN, "ds_sfxbnd_commoneffects");
}

#[test]
fn a_pending_resource_does_not_replace_an_independent_plain_twin() {
    for (game, path) in [(ProjectType::DS2, TABLES), (ProjectType::DES, DES_MAIN)] {
        let target = format!("project{path}");
        let twin = target.strip_suffix(".dcx").unwrap();
        let plain = bnd4(&[(0, "keep.bin", b"original")]);
        let compressed = sb_containers::compress(&plain, sb_containers::DcxType::DcxDflt10000_24_9).unwrap();
        let files = [(target.clone(), compressed.clone()), (twin.to_owned(), plain.clone())].into();
        let independent = bnd4(&[(0, "keep.bin", b"edited plain copy")]);
        let pending = || {
            let world = World::new(game, &files);
            stage_texture(&world, path);
            world.write(twin, &independent);
            world
        };
        let world = pending();
        assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(world.file(&target), compressed);
        assert_eq!(world.file(twin), independent);
        assert_eq!(world.read(|bank| bank.pending_resources().len()), 1);

        world.write(twin, &plain);
        assert_eq!(world.save_all(), [path]);
        assert_eq!(world.bytes_in(twin, "s1.tpf"), b"new");
        assert_eq!(world.bytes_in(&target, "keep.bin"), b"original");
        assert_eq!(sb_containers::decompress(&world.file(&target)).unwrap().0, world.file(twin));

        let world = pending();
        world.project_files().redirect_writes(&world.folder.join("recovery")).unwrap();
        assert_eq!(world.save_all(), [path]);
        assert_eq!(world.file(&target), compressed);
        assert_eq!(world.file(twin), independent);
        let copy = format!("recovery{path}");
        let plain_copy = copy.strip_suffix(".dcx").unwrap();
        assert_eq!(world.bytes_in(&copy, "s1.tpf"), b"new");
        assert_eq!(world.bytes_in(plain_copy, "keep.bin"), b"original");
        assert_eq!(sb_containers::decompress(&world.file(&copy)).unwrap().0, world.file(plain_copy));
    }
}

#[test]
fn an_import_must_be_reapplied_when_the_binder_changes_during_publication() {
    let path = format!("project{COMMON}");
    let effect = sample("small_ER.fxr");
    let original = bnd4(&[(0, "f000000300.fxr", &effect)]);
    let world = World::new(ProjectType::ER, &[(path.clone(), original)].into());
    let imported = world.stage(world.main(300), 1, ResourceKind::Texture, None, b"new".to_vec());
    let external = bnd4(&[(0, "f000000300.fxr", &effect), (1, "other.bin", b"outside edit")]);
    let target = world.folder.join(&path);
    let changed = external.clone();
    world.project_files().before_checked_write(move |_, check| {
        assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
        std::fs::write(&target, &changed).unwrap();
        Ok(())
    });
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.file(&path), external);
    assert_eq!(world.read(|bank| bank.pending_resources().len()), 1);

    world.before_write(|_| Ok(()));
    assert_eq!(world.save_all(), [COMMON]);
    assert_eq!(world.bytes_in(&path, "other.bin"), b"outside edit");
    assert_eq!(world.bytes_in(&path, &imported.file_name), b"new");
}

// ---- What the check found ----

/// C# would call the effect saved, and one binder would keep what was dropped.
#[test]
fn dropping_what_a_save_wrote_in_some_binders_only_isnt_saved() {
    let world = World::of("er_files");
    let main = world.main(300);
    let before = now(&world, main);
    world.put(main, &sample("rich_ER.fxr"));
    let is_full = refuse(&world, MAP);
    assert_eq!(world.save().failed.len(), 1);
    let written = stored(&world, COMMON, 300);
    assert_ne!(written, before);
    world.edit(|project| reload(project, main));
    assert_eq!(now(&world, main), before);
    assert!(world.is_unsaved(main));
    is_full.store(false, Relaxed);
    assert_eq!(world.save_all().len(), 3);
    assert!([COMMON, MAP, CHARACTER].iter().all(|binder| stored(&world, binder, 300) == before));
    // From here on it is as in its files again
    world.put(main, &sample("rich_ER.fxr"));
    world.edit(|project| reload(project, main));
    assert!(!world.is_unsaved(main));

    // Of a binder and its plain twin, the first can be written when the second fails
    let world = World::of("ds2_tables");
    let main = world.main(20);
    let is_full = refuse(&world, "/sfx/sfx9999.ffxbnd");
    world.put(main, &sample("ds2_random8.bin"));
    assert_eq!(world.save().failed.len(), 1);
    world.edit(|project| reload(project, main));
    assert!(world.is_unsaved(main));
    is_full.store(false, Relaxed);
    world.save_all();
}

/// C# removes it from its old binder, and then no file has it.
#[test]
fn an_effect_whose_new_binder_fails_stays_in_the_old_one() {
    let world = World::of("er_files");
    // Effect 300 is in all three, so without the move the old binder would come first
    let [moved, other, map] = [301, 300, 10_000_000].map(|id| world.main(id));
    world.put(other, &sample("rich_ER.fxr"));
    world.move_to(moved, &[MAP]);
    let is_full = refuse(&world, MAP);
    let report = world.save();
    assert_eq!((report.saved, report.failed.len()), (vec![CHARACTER.to_owned(), COMMON.to_owned()], 1));
    assert!(has(&world, COMMON, 301));
    assert!(world.is_unsaved(other) && world.is_unsaved(moved));
    assert!(world.unsaved().contains(&format!("{COMMON} (remove f000000301)")));
    is_full.store(false, Relaxed);
    assert_eq!(world.save_all(), [CHARACTER, MAP, COMMON], "the new one comes first");
    assert!(!has(&world, COMMON, 301) && has(&world, MAP, 301));

    // One of the new binders is enough
    world.move_to(moved, &[COMMON, CHARACTER]);
    let is_full = refuse(&world, CHARACTER);
    assert_eq!(world.save().failed.len(), 1);
    assert!(!has(&world, MAP, 301) && has(&world, COMMON, 301));
    is_full.store(false, Relaxed);
    world.save_all();

    // One that can't be made into a file
    world.move_to(map, &[COMMON]);
    let effect = unwritable(&world, map);
    world.execute(Replace { doc: map, effect });
    assert!(!world.save().failed.is_empty());
    assert!(has(&world, MAP, 10_000_000) && !has(&world, COMMON, 10_000_000));
    world.undo();
    world.save_all();
    assert!(!has(&world, MAP, 10_000_000) && has(&world, COMMON, 10_000_000));
}

#[test]
fn an_effect_that_is_still_in_its_old_binder_isnt_saved() {
    let world = World::of("er_files");
    let moved = world.main(301);
    world.move_to(moved, &[MAP]);
    let is_full = refuse(&world, COMMON);
    let report = world.save();
    assert_eq!((report.saved, report.failed.len()), (vec![MAP.to_owned()], 1));
    assert_eq!(world.read(|bank| bank.entry(moved).unwrap().on_disk().len()), 2);
    assert!(world.is_unsaved(moved));
    is_full.store(false, Relaxed);
    assert_eq!(world.save_all(), [MAP, COMMON]);
    assert!(!has(&world, COMMON, 301));
}

#[test]
fn effects_that_change_places() {
    let world = World::of("er_files");
    let [common, map] = [301, 10_000_000].map(|id| world.main(id));
    world.move_to(common, &[MAP]);
    world.move_to(map, &[COMMON]);
    assert_eq!(world.save_all().len(), 2);
    assert!(has(&world, MAP, 301) && !has(&world, COMMON, 301));
    assert!(has(&world, COMMON, 10_000_000) && !has(&world, MAP, 10_000_000));
}

/// The bank learns only at the end which binders have it.
#[test]
fn nothing_is_closed_during_a_save() {
    let world = World::of("er_files");
    let new = world.make(5, &sample("small_ER.fxr"), &[COMMON]);
    world.presence(&[new], true);
    let other = world.main(301);
    world.during_the_save(move |project| {
        project.undo(HISTORY)?;
        project.execute(HISTORY, Box::new(Rename { doc: other, alias: "a".to_owned() }))?;
        assert_eq!(close_unused(project)?, 0);
        Ok(())
    });
    assert!(world.save().failed.is_empty());
    assert!(has(&world, COMMON, 5));
    world.save_all();
    assert!(!has(&world, COMMON, 5));
    assert_eq!(world.edit(close_unused), 1);
}

const BOTH_TABLES: [&str; 2] = ["sfxParameter.sfxparam", "sfxDebugParameter.sfxparam"];

/// A new effect that asks for a record like that of effect 10.
fn like_10(world: &World, id: i32) -> DocId {
    let new = world.make(id, &sample("ds2_random8.bin"), &[TABLES]);
    world.edit(|project| project.parts.get_mut::<FxBank>()?.set_record(new, RecordState::needed(Some(10))));
    new
}

fn record_of(world: &World, id: i32) -> [Option<Vec<u8>>; 2] {
    BOTH_TABLES.map(|table| records(world, table).into_iter().find(|(known, _)| *known == id).map(|(_, record)| record))
}

/// The project has the binder with the tables, and the effects 10 and 30 have different records.
fn with_tables() -> World {
    let world = World::of("ds2_tables");
    world.put(world.main(10), &sample("ds2_random8.bin"));
    world.save_all();
    let [ten, thirty] = [10, 30].map(|id| record_of(&world, id));
    assert!(ten.iter().zip(&thirty).any(|(a, b)| a.as_ref().map(|r| &r[4..]) != b.as_ref().map(|r| &r[4..])));
    world
}

/// The new one took over the record of the first, and a save removed it when the new one was gone.
#[test]
fn a_record_goes_back_to_the_first_effect_with_the_id() {
    let world = with_tables();
    let before = record_of(&world, 30);
    let main = world.main(30);
    let new = like_10(&world, 30);
    world.presence(&[main], false);
    world.presence(&[new], true);
    world.undo();
    world.save_all();
    assert_eq!(record_of(&world, 30), [None, None]);
    world.undo();
    world.save_all();
    assert_eq!(world.main(30), main);
    assert_eq!(record_of(&world, 30), before);

    // The same when the first comes back while a save removes the record
    let new = like_10(&world, 30);
    world.presence(&[main], false);
    world.presence(&[new], true);
    world.undo();
    world.during_the_save(|project| project.undo(HISTORY).map(drop));
    assert!(world.save().failed.is_empty());
    assert_eq!(record_of(&world, 30), [None, None]);
    world.save_all();
    assert_eq!(record_of(&world, 30), before);
}

#[test]
fn recreating_an_id_does_not_claim_an_extra_copy_on_disk() {
    use ed_fx::core::binders::{effect_id, SfxBinder};

    let world = with_tables();
    let new = like_10(&world, 30);
    world.presence(&[world.main(30)], false);
    world.presence(&[new], true);
    let target = format!("project{TABLES}");
    let twin = "project/sfx/sfx9999.ffxbnd";
    let original = world.file(&target);
    let plain = world.file(twin);
    let (mut binder, _) = SfxBinder::read(&original, true, &Default::default()).unwrap();
    let mut extra = binder
        .files()
        .iter()
        .find(|f| f.name.as_deref().and_then(|n| effect_id(n, ".ffx")) == Some(30))
        .unwrap()
        .clone();
    extra.id += 1000;
    extra.bytes = b"another writer's copy".to_vec();
    binder.files_mut().push(extra);
    let changed = binder.to_bytes().unwrap();
    world.write(&target, &changed);
    world.write(twin, &changed);
    let report = world.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.file(&target), changed);
    assert_eq!(world.file(twin), changed);
    assert!(world.is_unsaved(new));
    world.write(&target, &original);
    world.write(twin, &plain);
    world.save_all();
}

/// C# leaves the record of the new effect.
#[test]
fn a_restored_effect_has_its_own_record_and_not_that_of_the_next_with_the_id() {
    let world = with_tables();
    let before = record_of(&world, 30);
    let new = like_10(&world, 30);
    world.presence(&[world.main(30)], false);
    world.save_all();
    world.presence(&[new], true);
    world.save_all();
    let like_10 = record_of(&world, 30);
    assert_ne!(like_10, before);
    for _ in 0..2 {
        world.undo();
        world.undo();
        world.save_all();
        assert_eq!(record_of(&world, 30), before);
        // And forward again, with a save after each step or only after the last
        world.edit(|project| project.redo(HISTORY));
        world.edit(|project| project.redo(HISTORY));
        world.save_all();
        assert_eq!(record_of(&world, 30), like_10);
    }
    world.undo();
    world.save_all();
    assert_eq!(record_of(&world, 30), [None, None]);
    world.undo();
    world.save_all();
    assert_eq!(record_of(&world, 30), before);
}

/// The table has the record of the next one, which isn't that of the first to keep.
#[test]
fn an_effect_that_is_deleted_again_before_a_save_keeps_its_own_record() {
    let world = with_tables();
    let before = record_of(&world, 30);
    let main = world.main(30);
    let new = like_10(&world, 30);
    world.presence(&[main], false);
    world.save_all();
    world.presence(&[new], true);
    world.save_all();
    assert_ne!(record_of(&world, 30), before);
    world.undo();
    world.undo();
    assert_eq!(world.main(30), main);
    world.presence(&[main], false);
    world.save_all();
    assert_eq!(record_of(&world, 30), [None, None]);
    world.undo();
    world.save_all();
    assert_eq!(world.main(30), main);
    assert_eq!(record_of(&world, 30), before);
}
