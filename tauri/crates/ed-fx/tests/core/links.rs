//! Fields of other editors that hold the id of an effect.

use crate::world::*;
use ed_fx::core::*;
use sb_contract::*;
use sb_core::reference_helpers::{resolve, Found, Link, Resolved};
use sb_project::project_model::{AliasType, FileData, FileEntry};
use sb_project::vfs::VfsPath;
use std::sync::{Arc, Mutex};

const COMMON: &str = "sfx/sfxbnd_commoneffects.ffxbnd.dcx";
const MAP: &str = "sfx/sfxbnd_m10.ffxbnd.dcx";

fn answer(world: &World, link: &Link, id: i64) -> Option<Resolved> {
    world.host.read_project(world.id, |project| Ok(resolve(project, link, id))).unwrap()
}

fn effect(world: &World, id: i64) -> Resolved {
    answer(world, &Link::Effect, id).expect("the project has effects")
}

fn found(name: &str, id: i64) -> Resolved {
    Resolved::Found(vec![Found { text: name.to_owned(), command: format!("fx/select/{id}"), ..Found::default() }])
}

fn none() -> Resolved {
    Resolved::Found(vec![])
}

/// Counts the events that make a grid with links ask again.
fn count_events(world: &World) -> impl Fn() -> usize {
    let count = Arc::new(Mutex::new(0));
    let counted = count.clone();
    world.host.subscribe(Arc::new(move |event: &Event| {
        *counted.lock().unwrap() += usize::from(matches!(event, Event::DocChanged(_)));
    }));
    move || std::mem::take(&mut *count.lock().unwrap())
}

#[test]
fn a_link_leads_to_the_effect() {
    let world = World::unread(ProjectType::ER, &fixture::<Case>("er_change").files());
    let events = count_events(&world);
    assert_eq!(effect(&world, 300), Resolved::Reading, "nobody looked for it yet");
    index(&world.cx()).unwrap();
    assert_eq!(events(), 1);
    index(&world.cx()).unwrap();
    assert_eq!(events(), 0, "they were there");
    assert_eq!(effect(&world, 300), found("f000000300", 300));
    assert_eq!(effect(&world, 10_000_001), found("f010000001", 10_000_001));
    for id in [7, 0, -1, i64::from(i32::MAX), 300 + (1 << 32), i64::MAX] {
        assert_eq!(effect(&world, id), none(), "{id}");
    }
    for link in [
        Link::Sound { letter: None },
        Link::Alias { aliases: AliasType::Particles },
        Link::MapGimmick,
        Link::param("SpEffectVfxParam"),
    ] {
        assert_eq!(answer(&world, &link, 300), None);
    }
    world.edit(unload);
    assert_eq!(answer(&world, &Link::Effect, 300), None);

    // The names of the older games have other numbers of digits. Of several versions the main one counts
    assert_eq!(effect(&World::of("des_change"), 30), found("f0000030", 30));
}

#[test]
fn a_link_follows_the_effects() {
    let world = World::of("er_change");
    let events = count_events(&world);
    let main = world.main(300);
    world.presence(&[main], false);
    assert_eq!((effect(&world, 300), events()), (none(), 1));
    world.undo();
    assert_eq!((effect(&world, 300), events()), (found("f000000300", 300), 1));
    // Another id is another effect in place of the first
    let new = world.make(7, &sample("small_ER.fxr"), &[&format!("/{COMMON}")]);
    assert_eq!((effect(&world, 7), events()), (none(), 0), "it isn't in the bank yet");
    world.execute(exchange(main, new));
    assert_eq!((effect(&world, 300), effect(&world, 7), events()), (none(), found("f000000007", 7), 1));
    world.undo();
    assert_eq!((effect(&world, 300), effect(&world, 7), events()), (found("f000000300", 300), none(), 1));

    let path = VfsPath::new("/sfx/sfxbnd_c7777.ffxbnd.dcx").unwrap();
    let (name, extension) = ("sfxbnd_c7777".into(), "ffxbnd".into());
    let binder = FileEntry::from(FileData { path, name, extension, archive: "project".into(), is_added: true });
    let file = bnd4(&[(0, "f000000302.fxr", &sample("small_ER.fxr"))]);
    std::fs::create_dir_all(world.folder.join("project/sfx")).unwrap();
    world.write("project/sfx/sfxbnd_c7777.ffxbnd.dcx", &file);
    assert!(index_binder(&world.cx(), &binder).unwrap().is_empty());
    assert_eq!((effect(&world, 302), events()), (found("f000000302", 302), 1));
}

/// C# would say that there is no such effect.
#[test]
fn effects_that_cant_be_found_are_not_missing() {
    let good = fixture::<Case>("er_change").files();
    let world = World::unread(ProjectType::ER, &good);
    let binders: Vec<_> = good.keys().filter(|path| path.contains("ffxbnd")).cloned().collect();
    binders.iter().for_each(|path| world.write(path, b"BND4 and nothing more"));
    let events = count_events(&world);
    let error = index(&world.cx()).unwrap_err();
    assert!(error.message.contains(".ffxbnd.dcx") && error.details.is_some(), "{error:?}");
    assert_eq!((effect(&world, 300), events()), (Resolved::Failed, 1));
    assert_eq!(world.read(|bank| bank.index_state().clone()), IndexState::Failed(error.clone()));
    assert!(world.unsaved().is_empty() && world.save() == SaveReport::default());

    // Whoever needs the effects gets the reason
    let common = world.binder(&format!("/{COMMON}"));
    assert_eq!(index_binder(&world.cx(), &common).unwrap_err(), error);
    let staged = world.host.edit_project(world.id, |project| {
        let bank = project.parts.get_mut::<FxBank>()?;
        bank.stage_file(ResourceKind::Texture, "s1", "s1.tpf", vec![], std::slice::from_ref(&common), None).map(drop)
    });
    assert_eq!(staged.unwrap_err(), error);

    // It is tried again. One binder is enough
    binders.iter().filter(|path| path.ends_with(MAP)).for_each(|path| world.write(path, &good[path]));
    index(&world.cx()).unwrap();
    assert_eq!((effect(&world, 10_000_000), events()), (found("f010000000", 10_000_000), 1));
    assert_eq!(effect(&world, 310), none());

    // A project without any binder has no effects, and that is no failure
    let empty = World::new(ProjectType::ER, &Files::new());
    assert_eq!(effect(&empty, 300), none());
}
