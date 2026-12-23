//! Links of other editors to talk scripts. The rules are those of `EsdReferenceHelper.cs`, but nothing is read while a link
//! is looked at.

mod esd_core_common;

use std::process::Command;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use ed_esd::esd_core::bank::{delete_container, duplicate_file, history, open, Contents, EsdBank, EsdEditor};
use ed_esd::esd_core::ScriptKind;
use ed_param::bank::ParamEditor;
use esd_core_common::{binder_of, World};
use sb_containers::{encrypt_regulation, BinderFile, Bnd4, DcxType, Game};
use sb_contract::*;
use sb_core::app_host::crash;
use sb_core::reference_helpers::{resolve, Found, Link, Resolved, Resolver};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_params::{Param, ParamDef, Value};
use sb_scripts::Esd;
use sb_settings::Assets;

const MAP: &str = "m30_01_00_00";
const WAIT: Duration = Duration::from_secs(60);

impl World {
    /// `binders`: the talk scripts of maps, and the names of the files in them.
    fn with(game: ProjectType, binders: &[(&str, &[&str])], others: &[(&str, Vec<u8>)]) -> Self {
        let path = |name: &str| format!("project/script/talk/{name}.talkesdbnd.dcx");
        let binders: Vec<_> = binders.iter().map(|(name, names)| (path(name), scripts(names))).collect();
        let binders = binders.iter().map(|(path, data)| (path.as_str(), data.clone()));
        Self::new(game, binders.chain(others.iter().cloned()))
    }

    /// With the talk scripts listed, and none of them read.
    fn listed(game: ProjectType, binders: &[(&str, &[&str])], others: &[(&str, Vec<u8>)]) -> Self {
        let world = Self::with(game, binders, others);
        EsdEditor.load(&world.cx()).unwrap();
        while world.changed.try_recv().is_ok() {}
        world
    }

    fn resolve(&self, link: &Link, id: i64) -> Option<Resolved> {
        self.host.read_project(self.id, |project| Ok(resolve(project, link, id))).unwrap()
    }

    /// Asks again after each `doc-changed`, as a grid does.
    fn resolve_read(&self, link: &Link, id: i64) -> Option<Resolved> {
        loop {
            match self.resolve(link, id) {
                Some(Resolved::Reading) => drop(self.changed.recv_timeout(WAIT).expect("an event")),
                other => return other,
            }
        }
    }

    fn doc(&self, name: &str) -> DocId {
        self.read(|_, bank| bank.find(name).unwrap().doc)
    }

    fn open(&self, binder: &str) {
        open(&self.cx(), self.doc(&format!("{binder}.talkesdbnd"))).unwrap();
    }

    /// How many files with talk scripts weren't read.
    fn unread(&self) -> usize {
        self.read(|_, bank| {
            let talk = bank.containers().filter(|container| container.kind == ScriptKind::Talk);
            talk.filter(|container| matches!(container.contents, Contents::NotRead)).count()
        })
    }

    fn search(&self, link: &Link, id: i32) -> Option<Option<String>> {
        let resolvers = self.host.shared.services::<dyn Resolver>();
        resolvers.iter().find_map(|resolver| resolver.search(&self.cx(), link, id)).map(Result::unwrap)
    }
}

/// A binder of empty scripts.
fn scripts(names: &[&str]) -> Vec<u8> {
    binder_of(names.iter().map(|name| ((*name).to_owned(), Esd::default())))
}

fn talk(map: Option<&str>) -> Link {
    Link::TalkScript { map: map.map(str::to_owned) }
}

fn found(text: &str, command: &str) -> Option<Resolved> {
    Some(Resolved::Found(vec![Found { text: text.into(), command: command.into(), ..Found::default() }]))
}

const NONE: Option<Resolved> = Some(Resolved::Found(Vec::new()));

#[test]
fn the_scripts_of_the_map_come_first() {
    let binders: [(&str, &[&str]); 3] = [
        ("m30_00_00_00", &["t300001000", "t300002000"]),
        (MAP, &["t300001000", "x300003000", "t"]),
        ("m31_00_00_00", &["t300001000", "T000310000"]),
    ];
    let world = World::listed(ProjectType::DS3, &binders, &[]);
    let own = found("m30_01_00_00 / t300001000", "esd/select/m30_01_00_00.talkesdbnd/t300001000");
    let of_area = found("m30_00_00_00 / t300002000", "esd/select/m30_00_00_00.talkesdbnd/t300002000");
    let elsewhere = found("m31_00_00_00 / T000310000", "esd/select/m31_00_00_00.talkesdbnd/T000310000");

    let all = world.unread();
    assert_eq!(world.resolve(&talk(Some(MAP)), 300_001_000), Some(Resolved::Reading));
    assert_eq!(world.resolve_read(&talk(Some(MAP)), 300_001_000), own);
    assert_eq!(all - world.unread(), 1, "it is in the map, so that nothing else has to be read");
    assert_eq!(world.resolve_read(&talk(Some(MAP)), 300_002_000), of_area);
    assert_eq!(all - world.unread(), 2);

    // The others aren't read for a link, but once they are, they count
    assert_eq!(world.resolve(&talk(Some(MAP)), 310_000), Some(Resolved::Unread));
    assert_eq!(world.resolve(&talk(None), 310_000), Some(Resolved::Unread));
    world.open("m31_00_00_00");
    assert_eq!(world.resolve(&talk(Some(MAP)), 310_000), elsewhere);
    assert_eq!(world.resolve(&talk(None), 310_000), elsewhere);
    assert_eq!(world.resolve(&talk(Some("m3")), 310_000), elsewhere);
    // `x300003000` isn't a talk script, and `t` has no number
    assert_eq!(world.resolve(&talk(Some(MAP)), 300_003_000), Some(Resolved::Unread));
    assert_eq!(world.resolve(&talk(Some(MAP)), 0), Some(Resolved::Unread));
}

#[test]
fn all_scripts_are_searched_when_asked() {
    let binders: [(&str, &[&str]); 3] =
        [(MAP, &["t300001000"]), ("m31_00_00_00", &["t310000"]), ("m32_00_00_00", &["t320000"])];
    let broken = ("project/script/talk/m33_00_00_00.talkesdbnd.dcx", b"nothing".to_vec());
    let world = World::listed(ProjectType::DS3, &binders, &[broken]);
    let link = talk(Some(MAP));
    assert_eq!(world.search(&link, 310_000), Some(Some("esd/select/m31_00_00_00.talkesdbnd/t310000".into())));
    // It goes on behind files that can't be read
    assert_eq!(world.search(&link, 5), Some(None));
    assert_eq!(world.unread(), 0);
    assert_eq!(world.resolve(&link, 5), NONE);
    assert_eq!(world.search(&Link::Effect, 5), None);
    assert_eq!(world.search(&Link::MapGimmick, 5), None);
}

#[test]
fn a_script_that_was_just_made_is_found() {
    let world = World::listed(ProjectType::DS3, &[(MAP, &["t300001000"])], &[]);
    world.open(MAP);
    assert_eq!(world.resolve(&talk(None), 300_009_000), Some(Resolved::Unread));
    let change = |project: &mut Project| {
        let bank = project.parts.get::<EsdBank>()?;
        let file = bank.files_of(bank.find("m30_01_00_00.talkesdbnd").unwrap()).next().unwrap().id;
        duplicate_file(project, 0, file, "t300009000").map(drop)
    };
    world.host.edit_project(world.id, change).unwrap();
    let new = found("m30_01_00_00 / t300009000", "esd/select/m30_01_00_00.talkesdbnd/t300009000");
    assert_eq!(world.resolve_read(&talk(Some(MAP)), 300_009_000), new);
    assert_eq!(world.resolve(&talk(None), 300_009_000), new);
    world.host.edit_project(world.id, |project| project.undo(history(0))).unwrap();
    assert_eq!(world.resolve(&talk(None), 300_009_000), Some(Resolved::Unread));
}

#[test]
fn a_loose_script_is_found_by_its_name() {
    let script = Esd::default().to_bytes().unwrap();
    let world = World::listed(ProjectType::DS3, &[], &[("project/script/talk/t000777.esd", script.clone())]);
    // Only a search reads it, since the number has zeros
    assert_eq!(world.resolve(&talk(None), 777), Some(Resolved::Unread));
    assert_eq!(world.search(&talk(None), 777), Some(Some("esd/select/t000777/".into())));

    let world = World::listed(ProjectType::DS3, &[], &[("project/script/talk/t777.esd", script)]);
    assert_eq!(world.resolve(&talk(Some(MAP)), 777), Some(Resolved::Reading));
    assert_eq!(world.resolve_read(&talk(Some(MAP)), 777), found("t777", "esd/select/t777/"));
}

/// Before the editor has its list, or when it is off, a value stays a plain number.
#[test]
fn without_the_editor_there_are_no_links() {
    let world = World::with(ProjectType::DS3, &[(MAP, &["t300001000"])], &[]);
    assert_eq!(world.resolve(&talk(Some(MAP)), 300_001_000), None);
    assert_eq!(world.resolve(&Link::MapGimmick, 1), None);
}

/// A regulation of Armored Core VI with these rows of MapGimmickParam: the id and the type of the gimmick.
fn regulation(rows: &[(i32, u16)]) -> Vec<u8> {
    let def = fs::read(Assets::path("PARAM/AC6/Defs/MapGimmickParam.xml")).unwrap();
    let mut param = Param::from_paramdef(Arc::new(ParamDef::from_xml(&def, true).unwrap()), false, u64::MAX).unwrap();
    param.param_type = Some("MAP_GIMMICK_PARAM_ST".into());
    for (at, (id, gimmick)) in rows.iter().enumerate() {
        param.add_row(param.new_row(*id, None)).unwrap();
        let column = *param.column("gimmickType").unwrap();
        param.set_value(at, &column, &Value::U16(*gimmick)).unwrap();
    }
    let name = Some(r"N:\FNR\data\Param\param\GameParam\MapGimmickParam.param".into());
    let file = BinderFile { name, bytes: param.to_bytes().unwrap(), ..BinderFile::default() };
    let binder = Bnd4 { files: vec![file], version: "10601000".into(), ..Bnd4::default() };
    encrypt_regulation(&binder, DcxType::DcxDflt11000_44_9_15, Game::Ac6, Some([1; 16])).unwrap()
}

#[test]
fn gimmicks_of_armored_core_name_their_scripts() {
    let binders: [(&str, &[&str]); 2] = [("m02_12_03_00", &["t021203000"]), ("m02_00_07_00", &["t1", "t2"])];
    let rows = regulation(&[(0, 1203), (5, 7), (6, 9899), (7, 31203)]);
    let world = World::listed(ProjectType::AC6, &binders, &[("game/regulation.bin", rows)]);
    // Without its params nothing says which script it is
    assert_eq!(world.resolve(&Link::MapGimmick, 0), None);
    ParamEditor.load(&world.cx()).unwrap();

    let whole = found("m02_12_03_00", "esd/select/m02_12_03_00.talkesdbnd/");
    let only = found("m02_12_03_00 / t021203000", "esd/select/m02_12_03_00.talkesdbnd/t021203000");
    while world.changed.try_recv().is_ok() {}
    assert_eq!(world.resolve(&Link::MapGimmick, 0), whole);
    // The file in it is known once it was read
    while world.resolve(&Link::MapGimmick, 0) == whole {
        world.changed.recv_timeout(WAIT).expect("an event");
    }
    assert_eq!(world.resolve(&Link::MapGimmick, 0), only);
    assert_eq!(world.resolve(&Link::MapGimmick, 7), only, "only the last four digits count");
    // Which of two it is only the game knows
    world.open("m02_00_07_00");
    assert_eq!(world.resolve(&Link::MapGimmick, 5), found("m02_00_07_00", "esd/select/m02_00_07_00.talkesdbnd/"));

    let broken = |id| match world.resolve(&Link::MapGimmick, id) {
        Some(Resolved::Broken(reason)) => reason,
        other => panic!("{other:?}"),
    };
    assert!(broken(6).contains("m02_98_99_00"), "{}", broken(6));
    assert!(broken(4).contains("MapGimmickParam") && broken(4).contains('4'), "{}", broken(4));
    assert!(broken(i64::MAX).contains("MapGimmickParam"));
}

/// As in C#, three letters are the area, and only the last extension isn't shown.
#[test]
fn odd_names_of_maps() {
    let binders: [(&str, &[&str]); 2] = [("mäp_00_00_00", &["t5"]), ("m30_01_00_00.old", &["t6"])];
    let world = World::listed(ProjectType::DS3, &binders, &[]);
    let of_area = found("mäp_00_00_00 / t5", "esd/select/mäp_00_00_00.talkesdbnd/t5");
    assert_eq!(world.resolve_read(&talk(Some("mäp_01_00_00")), 5), of_area);
    let old = found("m30_01_00_00.old / t6", "esd/select/m30_01_00_00.old.talkesdbnd/t6");
    assert_eq!(world.resolve_read(&talk(Some("m30_01_00_00.old")), 6), old);
    for map in ["", "m", "mä"] {
        assert_eq!(world.resolve(&talk(Some(map)), 7), Some(Resolved::Unread));
    }
}

/// The save takes the project's file away just after it was read, so that the game's has to be read too.
#[test]
fn a_file_is_read_again_that_changed_while_it_was_read() {
    let binder = format!("script/talk/{MAP}.talkesdbnd.dcx");
    let own = (&*format!("game/{binder}"), scripts(&["t2"]));
    let world = World::listed(ProjectType::DS3, &[(MAP, &["t1"])], &[own]);
    let link = talk(Some(MAP));
    let (let_go, held) = channel::<()>();
    let held = Mutex::new(held);
    world.host.subscribe(Arc::new(move |_: &Event| {
        let _ = held.lock().unwrap().recv();
    }));
    let unread = world.unread();
    assert_eq!(world.resolve(&link, 1), Some(Resolved::Reading));
    world.changed.recv_timeout(WAIT).expect("an event");

    // The thread that read it isn't done yet, as it sends that event
    delete_container(&world.cx(), 0, world.doc("m30_01_00_00.talkesdbnd")).unwrap();
    assert!(EsdEditor.save(&world.cx(), SaveScope::All).unwrap().failed.is_empty());
    assert_eq!(world.unread(), unread);
    assert_eq!(world.resolve(&link, 2), Some(Resolved::Reading));
    drop(let_go);
    while world.unread() == unread {
        world.changed.recv_timeout(WAIT).expect("an event");
    }
    assert_eq!(world.resolve(&link, 2), found("m30_01_00_00 / t2", "esd/select/m30_01_00_00.talkesdbnd/t2"));
}

#[test]
fn a_list_that_replaces_another_is_announced() {
    let world = World::listed(ProjectType::DS3, &[(MAP, &["t1"])], &[]);
    let link = talk(Some(MAP));
    let ask = |project: &mut Project| {
        let answer = resolve(project, &link, 1);
        EsdEditor.unload(project);
        Ok(answer)
    };
    assert_eq!(world.host.edit_project(world.id, ask).unwrap(), Some(Resolved::Reading));
    EsdEditor.load(&world.cx()).unwrap();
    world.changed.recv_timeout(WAIT).expect("an event");
    assert_eq!(world.resolve_read(&link, 1), found("m30_01_00_00 / t1", "esd/select/m30_01_00_00.talkesdbnd/t1"));
}

/// No command is there to catch it, so it would end the program.
#[test]
fn a_panic_while_a_file_is_read_is_caught() {
    const CHILD: &str = "ESD_CORE_LINKS_CHILD";
    if env::var_os(CHILD).is_none() {
        let name = "a_panic_while_a_file_is_read_is_caught";
        let mut child = Command::new(env::current_exe().unwrap());
        let output = child.args([name, "--exact", "--nocapture"]).env(CHILD, "1").output().unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(text.contains("ran out of ids"), "{text}");
        return assert!(output.status.success(), "{text}");
    }
    crash::install("test", |_, _| {});
    let world = World::listed(ProjectType::DS3, &[(MAP, &["t1"])], &[]);
    let take_ids = |project: &Project| Ok(project.ids(u32::MAX - project.new_id() - 1));
    world.host.read_project(world.id, take_ids).unwrap();
    for _ in 0..2 {
        assert_eq!(world.resolve(&talk(Some(MAP)), 1), Some(Resolved::Reading));
        // Until the thread is over
        while Arc::strong_count(&world.host) > 1 {
            thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Each would look at every file otherwise.
#[test]
fn many_links_to_nowhere_cost_little() {
    let stems: Vec<_> = (0..100).map(|map| format!("m{:02}_{:02}_00_00", 10 + map / 10, map % 10)).collect();
    let files: Vec<Vec<_>> =
        (0..100).map(|map| (0..200).map(|file| format!("t{}", map * 1000 + file)).collect()).collect();
    let files: Vec<Vec<_>> = files.iter().map(|files| files.iter().map(String::as_str).collect()).collect();
    let binders: Vec<_> = stems.iter().zip(&files).map(|(stem, files)| (&**stem, &**files)).collect();
    let world = World::listed(ProjectType::DS3, &binders, &[]);
    assert_eq!(world.search(&talk(None), i32::MAX), Some(None));
    let cost = |id: i64, count: usize| {
        let look = |project: &Project| {
            let started = Instant::now();
            let all: Vec<_> = (0..50).map(|_| resolve(project, &talk(Some(&stems[0])), id)).collect();
            assert!(all.iter().all(|one| matches!(one, Some(Resolved::Found(found)) if found.len() == count)));
            Ok(started.elapsed())
        };
        (0..5).map(|_| world.host.read_project(world.id, look).unwrap()).min().unwrap()
    };
    let (own, none) = (cost(1, 1), cost(i32::MAX.into(), 0));
    assert!(none < own * 10, "{none:?}, but one that is in the map {own:?}");
}
