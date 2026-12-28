//! Finding, reading and dropping effects, also when the files are damaged or the user is faster.

use crate::world::*;
use ed_fx::core::*;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_project::project_model::{FileData, FileEntry};
use sb_project::vfs::VfsPath;
use std::sync::Arc;

const COMMON: &str = "sfx/sfxbnd_commoneffects.ffxbnd.dcx";
const MAP: &str = "sfx/sfxbnd_m10.ffxbnd.dcx";

/// Elden Ring with two binders. The project has the first with these files, uncompressed.
fn with(files: &[(i32, &str, &[u8])]) -> World {
    let game = bnd4(&[(0, "f000000300.fxr", &sample("small_ER.fxr")), (1, "f000000301.fxr", &sample("empty_ER.fxr"))]);
    let map = bnd4(&[(0, "f010000000.fxr", &sample("modifiers_ER.fxr"))]);
    let files =
        [(format!("game/{COMMON}"), game), (format!("game/{MAP}"), map), (format!("project/{COMMON}"), bnd4(files))];
    World::unread(ProjectType::ER, &files.into())
}

fn ids(world: &World) -> Vec<i32> {
    world.read(|bank| bank.effects().map(FxEntry::effect_id).collect())
}

/// What the entries have that a second look at the files must not change.
fn docs(world: &World) -> Vec<(DocId, u32)> {
    world.read(|bank| bank.all().map(|entry| (entry.id(), entry.revision())).collect())
}

#[test]
fn effects_are_found_once() {
    let world = World::of("er_change");
    let (found, version) = (docs(&world), world.read(FxBank::version));
    index(&world.cx()).unwrap();
    assert_eq!((docs(&world), world.read(FxBank::version)), (found, version));

    let world = Arc::new(World::unread(ProjectType::ER, &fixture::<Case>("er_change").files()));
    let tasks: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn({
                let world = world.clone();
                move || index(&world.cx())
            })
        })
        .collect();
    tasks.into_iter().for_each(|task| task.join().unwrap().unwrap());
    assert_eq!(docs(&world).len(), 5);
    assert_eq!(world.read(FxBank::version), 1, "only one of them put the effects in place");
}

#[test]
fn a_cancelled_index_leaves_nothing() {
    let world = World::unread(ProjectType::ER, &fixture::<Case>("er_change").files());
    let host = Arc::downgrade(&world.host);
    world.host.subscribe(Arc::new(move |event: &Event| {
        if let Event::Task(TaskInfo { id, progress: Some(_), state: TaskState::Running, .. }) = event {
            // The first binder is read
            host.upgrade().unwrap().shared.tasks().cancel(*id).unwrap();
        }
    }));
    let call = Call { name: "test/index".to_owned(), project: Some(world.id), args: serde_json::Value::Null };
    let task = world.host.call(call).unwrap().into_json().unwrap();
    let task: TaskId = serde_json::from_str(&task).unwrap();
    assert_eq!(world.host.shared.tasks().wait(task).unwrap_err().code, ErrorCode::Cancelled);
    assert!(world.read(|bank| !bank.is_indexed() && bank.all().next().is_none()));
    index(&world.cx()).unwrap();
    assert_eq!(ids(&world), [300, 301, 310, 10_000_000, 10_000_001]);
}

#[test]
fn loading_again_drops_what_is_unsaved() {
    let world = World::of("er_change");
    let main = world.main(300);
    world.put(main, &sample("empty_ER.fxr"));
    world.presence(&[world.main(301)], false);
    assert_eq!(world.unsaved().len(), 4);
    load(&world.cx()).unwrap();
    assert!(world.unsaved().is_empty() && !world.is_unsaved(main));
    assert!(!world.read(FxBank::is_indexed) && ids(&world).is_empty());
    assert!(world.edit(|project| project.undo(HISTORY)).is_none(), "the steps went with their documents");
    assert_eq!(
        world.host.edit_project(world.id, |project| open_effect(project, main)).unwrap_err().code,
        ErrorCode::NotFound
    );
    index(&world.cx()).unwrap();
    assert_eq!(ids(&world), [300, 301, 310, 10_000_000, 10_000_001]);

    world.edit(|project| {
        FxEditor.unload(project);
        assert!(!project.parts.contains::<FxBank>() && unsaved_entries(project).is_empty());
        assert!(FxEditor.unsaved(project).is_empty());
        FxEditor.mark_unsaved(project);
        unload(project)
    });
    assert!(index(&world.cx()).is_err());
    assert_eq!(
        FxEditor.available(&Descriptor { project_type: ProjectType::Undefined, ..Descriptor::default() }),
        Availability::Unsupported
    );
}

#[test]
fn a_binder_that_cant_be_read_is_left_out() {
    for damaged in [&b""[..], b"BND4", b"DCX\0\0\x01\x10\0", b"something else"] {
        let world = World::unread(ProjectType::ER, &fixture::<Case>("er_change").files());
        world.write(&format!("project/{MAP}"), damaged);
        index(&world.cx()).unwrap();
        assert_eq!(ids(&world), [300, 301, 310]);
        let binder = world.binder(&format!("/{MAP}"));
        let main = world.main(300);
        assert!(world.read(|bank| !bank.entry(main).unwrap().is_in_binder(&binder.path)));
        let error = index_binder(&world.cx(), &binder).unwrap_err();
        assert!(error.message.contains(MAP) && error.details.is_some(), "{error:?}");
    }
}

/// C# would leave out the whole binder.
#[test]
fn a_game_copy_that_cant_be_read_says_nothing() {
    let world = with(&[(0, "f000000300.fxr", &sample("small_ER.fxr"))]);
    world.write(&format!("game/{COMMON}"), b"BND4");
    index(&world.cx()).unwrap();
    let main = world.main(300);
    assert_eq!(world.read(|bank| bank.entry(main).unwrap().vanilla()), VanillaStatus::NoVanilla);
    assert!(world.read(|bank| bank.vanilla_source(main)).unwrap().is_none());
    world.put(main, &sample("empty_ER.fxr"));
    world.save_all();
    assert_eq!(world.read(|bank| bank.entry(main).unwrap().vanilla()), VanillaStatus::NoVanilla);
    assert_eq!(world.read(|bank| bank.vanilla_of(bank.get(10_000_000).unwrap())), VanillaStatus::Unchanged);
}

/// C# would leave out the others after it.
#[test]
fn a_file_that_cant_be_read_is_left_out_alone() {
    let file = |id, name: &str, sample_name| {
        let flags = if id == 1 { FileFlags::FLAG1 | FileFlags::COMPRESSED } else { FileFlags::FLAG1 };
        BinderFile::new(flags, id, Some(name.to_owned()), sample(sample_name))
    };
    let mut files = vec![
        file(0, "f000000300.fxr", "small_ER.fxr"),
        file(1, "f000000305.fxr", "empty_ER.fxr"),
        file(2, "f000000301.fxr", "empty_ER.fxr"),
    ];
    files[1].compression_type = DcxType::DcxDflt10000_24_9;
    let mut binder = sb_containers::write_file(&Bnd4 { files, ..Bnd4::default() }, DcxType::None).unwrap();
    for (is_damaged, expected) in [(false, vec![300, 301, 305, 10_000_000]), (true, vec![300, 301, 10_000_000])] {
        if is_damaged {
            let at = binder.windows(4).position(|part| part == b"DFLT").unwrap();
            binder[at + 8] ^= 0xFF;
        }
        let world = with(&[]);
        world.write(&format!("project/{COMMON}"), &binder);
        index(&world.cx()).unwrap();
        assert_eq!(ids(&world), expected);
    }
}

#[test]
fn an_effect_that_cant_be_read_says_so_until_it_is_loaded_again() {
    let world = with(&[(0, "f000000300.fxr", b"FXR\0 and more"), (1, "f000000301.fxr", b"")]);
    index(&world.cx()).unwrap();
    let main = world.main(300);
    let error = load_effect(&world.cx(), main).unwrap_err();
    assert!(error.message.contains("f000000300") && error.message.contains(COMMON), "{error:?}");
    assert!(error.details.as_deref().is_some_and(|details| !details.is_empty()), "{error:?}");
    let known = world.read(|bank| match bank.entry(main).unwrap().load_state() {
        LoadState::Failed(error) => error.clone(),
        other => panic!("{other:?}"),
    });
    assert_eq!(known, error);
    assert_eq!(load_effect(&world.cx(), main).unwrap_err(), error);
    let empty = world.main(301);
    assert!(world.host.edit_project(world.id, |project| open_effect(project, empty)).is_err());
    assert!(world.read(|bank| bank.source(main).unwrap().read()).is_err());
    assert!(world.unsaved().is_empty());

    // It fails again, and can still be moved and saved as it is
    let failed = world.host.edit_project(world.id, |project| reload(project, main)).unwrap_err();
    assert_eq!(failed, error);
    world.move_to(main, &[&format!("/{COMMON}"), &format!("/{MAP}")]);
    world.save_all();
    assert_eq!(world.bytes_in(&format!("project/{MAP}"), "f000000300.fxr"), b"FXR\0 and more");
    assert!(world.unsaved().is_empty());
}

#[test]
fn an_effect_is_read_once_and_kept() {
    let world = World::of("er_change");
    let main = world.main(300);
    let before = docs(&world);
    let effect = load_effect(&world.cx(), main).unwrap();
    assert!(Arc::ptr_eq(&effect, &load_effect(&world.cx(), main).unwrap()));
    assert!(Arc::ptr_eq(&effect, &world.edit(|project| open_effect(project, main))));
    assert!(Arc::ptr_eq(&effect, &world.read(|bank| bank.entry(main).unwrap().effect().unwrap().clone())));
    assert_eq!(docs(&world), before, "what is in it is the same as before");
    assert!(world.unsaved().is_empty());

    world.edit(|project| {
        FxEditor.mark_unsaved(project);
        Ok(())
    });
    let unsaved = world.edit(|project| Ok(unsaved_entries(project)));
    assert_eq!(unsaved, [main], "the others can't have changed");
    world.edit(|project| reload(project, main));
    assert!(world.unsaved().is_empty());
}

#[test]
fn an_effect_that_is_deleted_while_it_loads_isnt_given() {
    let world = World::of("er_change");
    let main = world.main(310);
    world.presence(&[main], false);
    let error = load_effect(&world.cx(), main).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    world.undo();
    load_effect(&world.cx(), main).unwrap();

    // Many at once: each gives the effect as it is, or says that it is gone
    let world = Arc::new(world);
    let load_often = |world: Arc<World>| {
        move || {
            let mut gone = 0;
            for _ in 0..150 {
                match load_effect(&world.cx(), main) {
                    Ok(effect) => assert_eq!(effect.effect_id(), 310),
                    Err(error) => {
                        assert_eq!(error.code, ErrorCode::NotFound);
                        gone += 1;
                    }
                }
            }
            gone
        }
    };
    let loading: Vec<_> = (0..3).map(|_| std::thread::spawn(load_often(world.clone()))).collect();
    while loading.iter().any(|thread| !thread.is_finished()) {
        world.presence(&[main], false);
        world.undo();
        world.edit(|project| reload(project, main));
    }
    loading.into_iter().for_each(|thread| _ = thread.join().unwrap());
    assert!(world.unsaved().is_empty());
}

#[test]
fn all_effects_can_be_read_without_a_lock() {
    let world = World::of("des_change");
    let main = world.main(30);
    let sources = world.read(FxBank::sources);
    assert_eq!(
        sources.iter().map(|(doc, _)| *doc).collect::<Vec<_>>(),
        docs(&world).iter().map(|(doc, _)| *doc).collect::<Vec<_>>()
    );
    let old = sources.iter().find(|(doc, _)| *doc == main).unwrap().1.clone();
    let old_bytes = old.to_bytes().unwrap();
    world.put(main, &sample("des_random3.bin"));
    assert_eq!(old.to_bytes().unwrap(), old_bytes, "a source stays as it was");
    let new = world.read(|bank| bank.source(main)).unwrap();
    assert_ne!(new.to_bytes().unwrap(), old_bytes);
    assert_eq!(new.read().unwrap().effect_id(), 30);
    assert_eq!(world.read(|bank| bank.saved_source(main)).unwrap().unwrap().to_bytes().unwrap(), old_bytes);
    assert_eq!(world.read(|bank| bank.vanilla_source(main)).unwrap().unwrap().to_bytes().unwrap(), old_bytes);
    for (doc, source) in sources {
        // Some of the effects in the fixtures aren't more than names
        assert_eq!(
            source.read().is_ok(),
            world.host.edit_project(world.id, |project| open_effect(project, doc)).is_ok()
        );
    }
}

fn entry(path: &str) -> FileEntry {
    let path = VfsPath::new(path).unwrap();
    let name = path.file_name().split('.').next().unwrap().to_owned();
    FileData { path, name, extension: "ffxbnd".into(), archive: "project".into(), is_added: true }.into()
}

#[test]
fn a_listed_binder_first_read_later_only_allows_imports_reviewed_after_it_arrived() {
    let path = format!("project/{COMMON}");
    let files = [(format!("game/{MAP}"), bnd4(&[])), (path.clone(), bnd4(&[]))];
    let world = World::unread(ProjectType::ER, &files.into());
    let binder = world.binder(&format!("/{COMMON}"));
    // The dictionary lists the binder even though the initial index can't open it.
    std::fs::rename(world.folder.join(&path), world.folder.join("unavailable")).unwrap();
    index(&world.cx()).unwrap();
    let stage = |name: &str| {
        world.edit(|project| {
            let import = project.parts.get_mut::<FxBank>()?.stage_file(
                ResourceKind::Texture,
                name,
                &format!("{name}.tpf"),
                b"mine".to_vec(),
                std::slice::from_ref(&binder),
                None,
            )?;
            project.update_unsaved();
            Ok(import)
        })
    };
    let early = stage("s00001_a");
    let incoming = bnd4(&[(100_000, "s00001_a.tpf", b"first"), (100_001, "s00002_a.tpf", b"second")]);
    world.write(&path, &incoming);
    assert!(index_binder(&world.cx(), &binder).unwrap().is_empty());
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.file(&path), incoming);

    assert!(world.edit(|project| Ok(project.parts.get_mut::<FxBank>()?.remove_pending(&early))));
    stage("s00002_a");
    world.save_all();
    assert_eq!(world.bytes_in(&path, "s00001_a.tpf"), b"first");
    assert_eq!(world.bytes_in(&path, "s00002_a.tpf"), b"mine");
}

#[test]
fn a_binder_that_comes_later() {
    let world = with(&[(0, "f000000300.fxr", &sample("small_ER.fxr")), (1, "f000000301.fxr", &sample("empty_ER.fxr"))]);
    let new = entry("/sfx/sfxbnd_c7777.ffxbnd.dcx");
    assert_eq!(index_binder(&world.cx(), &new).unwrap(), [new.path.to_string()], "there is no such file");
    let files: [(i32, &str, &[u8]); 4] = [
        (0, "f000000300.fxr", &sample("rich_ER.fxr")),
        (1, "f000000301.fxr", &sample("empty_ER.fxr")),
        (2, "f000000302.fxr", &sample("shared_ER.fxr")),
        (400_000, "f000000302.ffxreslist", b"a\r\n"),
    ];
    world.write("project/sfx/sfxbnd_c7777.ffxbnd.dcx", &bnd4(&files));
    assert_eq!(index_binder(&world.cx(), &new).unwrap_err().code, ErrorCode::NotLoaded);
    index(&world.cx()).unwrap();
    for _ in 0..2 {
        assert_eq!(index_binder(&world.cx(), &new).unwrap(), ["f300"], "the bank has another one");
        assert_eq!(ids(&world), [300, 301, 302, 10_000_000]);
        let places = |id| {
            world.read(|bank| {
                bank.get(id).unwrap().on_disk().iter().map(|place| place.path().to_string()).collect::<Vec<_>>()
            })
        };
        assert_eq!(places(301), ["/sfx/sfxbnd_c7777.ffxbnd.dcx".to_owned(), format!("/{COMMON}")]);
        assert_eq!(places(302), ["/sfx/sfxbnd_c7777.ffxbnd.dcx"]);
    }
    let list = world.read(|bank| bank.get(302).unwrap().resource_list().content.clone());
    assert_eq!(list.as_deref(), Some(&b"a\r\n"[..]));
    assert_eq!(world.read(|bank| bank.get(302).unwrap().vanilla()), VanillaStatus::Added);
    assert!(world.unsaved().is_empty());

    // An effect with unsaved changes is compared with those
    let main = world.main(300);
    world.put(main, &sample("rich_ER.fxr"));
    let now = world.read(|bank| bank.source(main).unwrap().to_bytes().unwrap());
    for (bytes, left_out) in [(sample("small_ER.fxr"), vec!["f300".to_owned()]), (now, vec![])] {
        world.write("project/sfx/sfxbnd_c7777.ffxbnd.dcx", &bnd4(&[(0, "f000000300.fxr", &bytes)]));
        assert_eq!(index_binder(&world.cx(), &new).unwrap(), left_out);
    }
}

#[test]
fn a_binder_with_tables_that_comes_later() {
    let world = World::of("ds2_files");
    let old = world.read(|bank| bank.table_binders().len());
    let new = entry("/sfx/sfx7777.ffxbnd.dcx");
    let table = [b"sfxd\x01\0\0\0\x01\0\0\0\x20\0\0\0".to_vec(), vec![0; 16], vec![10, 0, 0, 0, 9, 9, 9, 9]].concat();
    world.write("project/sfx/sfx7777.ffxbnd.dcx", &bnd4(&[(0, "sfxDebugParameter.sfxparam", &table)]));
    for _ in 0..2 {
        assert!(index_binder(&world.cx(), &new).unwrap().is_empty());
        assert_eq!(world.read(|bank| bank.table_binders().len()), old + 1);
    }
    world.presence(&[world.main(10)], false);
    world.save_all();
    let left = world.bytes_in("project/sfx/sfx7777.ffxbnd.dcx", "sfxDebugParameter.sfxparam");
    assert_eq!(left.len(), 32, "the record of the deleted effect is gone");
}

#[test]
fn a_reload_doesnt_make_a_move_or_a_deletion_saved() {
    let world = World::of("er_change");
    let [moved, deleted, plain] = [310, 301, 300].map(|id| world.main(id));
    world.move_to(moved, &[&format!("/{MAP}")]);
    world.put(plain, &sample("rich_ER.fxr"));
    world.presence(&[deleted], false);
    for doc in [moved, deleted, plain] {
        world.edit(|project| reload(project, doc));
    }
    assert_eq!([moved, deleted, plain].map(|doc| world.is_unsaved(doc)), [true, true, false]);
    assert!(world.edit(|project| project.undo(HISTORY)).is_none(), "the steps are dropped");
    world.save_all();

    // A new effect has nothing to go back to
    let new = world.make(5, &sample("rich_ER.fxr"), &[&format!("/{MAP}")]);
    world.presence(&[new], true);
    let before = world.read(|bank| bank.source(new).unwrap().to_bytes().unwrap());
    world.edit(|project| reload(project, new));
    assert_eq!(world.read(|bank| bank.source(new).unwrap().to_bytes().unwrap()), before);
    assert_eq!(world.save_all().len(), 1);
}

#[test]
fn free_ids_and_names() {
    let world = World::of("er_files");
    let free = |from| world.read(|bank| bank.free_id(from));
    assert_eq!([free(300), free(-5), free(10_000_000)], [Some(302), Some(0), Some(10_000_001)]);
    let last = world.make(i32::MAX, &sample("small_ER.fxr"), &[&format!("/{COMMON}")]);
    world.presence(&[last], true);
    assert_eq!(free(i32::MAX), None);
    assert_eq!(world.read(|bank| bank.stem_for(-7)), "f-000000007", "as D9 of .NET");
}

#[test]
fn damaged_projects_never_panic() {
    let good = bnd4(&[
        (0, "f000000300.fxr", &sample("small_ER.fxr")),
        (1, "f000000301.fxr", &sample("shared_ER.fxr")),
        (100_000, "s00300_a.tpf", b"TPF\0"),
        (400_000, "f000000300.ffxreslist", b"s00300_a.tif\r\n"),
    ]);
    let world = with(&[]);
    let mut random = 5u32;
    let mut next = |limit: usize| {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (random >> 8) as usize % limit
    };
    let mut read = 0;
    for _ in 0..80 {
        let mut binder = good.clone();
        for _ in 0..=next(6) {
            let at = if next(3) == 0 { next(400) } else { next(binder.len()) };
            binder[at] = [0, 1, 0x7F, 0x80, 0xFF, next(256) as u8][next(6)];
        }
        if next(8) == 0 {
            binder.truncate(next(good.len()));
        }
        world.write(&format!("project/{COMMON}"), &binder);
        load(&world.cx()).unwrap();
        index(&world.cx()).unwrap();
        let entries = docs(&world);
        for (doc, _) in &entries {
            if let Ok(effect) = load_effect(&world.cx(), *doc) {
                world.execute(Replace { doc: *doc, effect });
                read += 1;
            }
        }
        let new = world.make(5, &sample("small_ER.fxr"), &[&format!("/{COMMON}")]);
        world.presence(&[new], true);
        let report = world.save();
        assert_eq!(report.failed.is_empty(), world.unsaved().is_empty(), "{report:?}");
    }
    assert!(read > 120, "{read}");
}

#[test]
fn a_binder_that_is_added_again_changes_nothing() {
    let world = World::of("er_files");
    let common = world.binder(&format!("/{COMMON}"));
    let [moved, main] = [301, 310].map(|id| world.main(id));
    world.move_to(moved, &[&format!("/{MAP}")]);
    let kind = ResourceKind::Texture;
    let waiting = world.stage(main, 300, kind, None, b"new".to_vec());
    let places = || world.read(|bank| bank.resources(kind).get("s00300_a").unwrap().places.clone());
    let (unsaved, found) = (world.unsaved(), places());
    assert!(index_binder(&world.cx(), &common).unwrap().is_empty());
    assert_eq!((world.unsaved(), places()), (unsaved, found), "the effect is still to leave the binder");
    world.edit(|project| Ok(project.parts.get_mut::<FxBank>()?.remove_pending(&waiting)));
    assert_eq!(places().len(), 1);
    world.save_all();

    // A binder comes with a file that waits for it
    let new = entry("/sfx/sfxbnd_c7777.ffxbnd.dcx");
    let waiting = world.edit(|project| {
        let bank = project.parts.get_mut::<FxBank>()?;
        bank.stage_file(kind, "s1_a", "s1_a.tpf", b"new".to_vec(), std::slice::from_ref(&new), None)
    });
    world.write("project/sfx/sfxbnd_c7777.ffxbnd.dcx", &bnd4(&[(100_000, "N:\\tex\\s1_a.tpf", b"old")]));
    assert!(index_binder(&world.cx(), &new).unwrap().is_empty());
    world.edit(|project| Ok(project.parts.get_mut::<FxBank>()?.remove_pending(&waiting)));
    let names = world.read(|bank| {
        let places = &bank.resources(kind).get("s1_a").unwrap().places;
        places.iter().map(|place| place.name.to_string()).collect::<Vec<_>>()
    });
    assert_eq!(names, ["N:\\tex\\s1_a.tpf"]);
}

/// The tables of the other binders may know it already.
#[test]
fn the_record_of_an_effect_that_comes_later_goes_with_it() {
    let world = World::of("ds2_tables");
    let tables = "project/sfx/sfx9999.ffxbnd.dcx";
    let new = entry("/sfx/sfx7777.ffxbnd.dcx");
    std::fs::create_dir_all(world.folder.join("project/sfx")).unwrap();
    let id = world.read(|bank| (1..).find(|id| !bank.is_id_taken(*id))).unwrap();
    world.write("project/sfx/sfx7777.ffxbnd.dcx", &bnd4(&[(0, &format!("f{id:07}.ffx"), &sample("ds2_random8.bin"))]));
    assert!(index_binder(&world.cx(), &new).unwrap().is_empty());
    let main = world.main(id);
    world.edit(|project| project.parts.get_mut::<FxBank>()?.set_record(main, RecordState::needed(None)));
    world.put(main, &sample("ds2_random9.bin"));
    world.save_all();
    let has_record = || {
        let table = world.bytes_in(tables, "sfxParameter.sfxparam");
        ed_fx::core::binders::EffectTable::read(&table).unwrap().records().contains_key(&id)
    };
    assert!(has_record());
    // As after the project is opened again, but for the index
    load(&world.cx()).unwrap();
    world.write("project/sfx/later", &[]);
    std::fs::rename(world.folder.join("project/sfx/sfx7777.ffxbnd.dcx"), world.folder.join("project/sfx/later"))
        .unwrap();
    index(&world.cx()).unwrap();
    std::fs::rename(world.folder.join("project/sfx/later"), world.folder.join("project/sfx/sfx7777.ffxbnd.dcx"))
        .unwrap();
    assert!(index_binder(&world.cx(), &new).unwrap().is_empty());
    world.presence(&[world.main(id)], false);
    world.save_all();
    assert!(!has_record());
}

/// C# would take the file for that of the new effect, which a save then doesn't find any more.
#[test]
fn a_file_of_a_deleted_effect_isnt_that_of_the_next_with_the_id() {
    let world = World::of("er_files");
    let paths = [COMMON, MAP].map(|path| format!("/{path}"));
    let old = world.main(301);
    let bytes = world.read(|bank| bank.source(old).unwrap().to_bytes().unwrap());
    let new = world.make(301, &bytes, &[&paths[0], &paths[1]]);
    world.execute(exchange(old, new));
    assert_eq!(world.read(|bank| bank.source(new).unwrap().to_bytes().unwrap()), bytes);
    assert_eq!(index_binder(&world.cx(), &world.binder(&paths[0])).unwrap(), ["f301"]);
    assert!(world.read(|bank| bank.entry(new).unwrap().on_disk().is_empty()));
    world.save_all();
    assert_eq!(world.bytes_in(&format!("project/{COMMON}"), "f000000301.fxr"), bytes);
}
