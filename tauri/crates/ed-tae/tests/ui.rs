//! The lists of the Time Act Editor and what their menus do.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ed_tae::tae_data::TimeActEditor;
use ed_tae::tae_edit::{history, TimeActViews};
use sb_contract::{assert_bindings, Editor, ProjectType, SaveScope};
use sb_edit::Edit;
use sb_scripts::tae::AnimMiniHeader;
use serde_json::{json, Value};

#[test]
fn bindings_are_current() {
    assert_bindings("ed-tae/ui", ed_tae::ui::register);
}

/// The browser test needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (path, data) in files_of(&fixture("tae_data/er")) {
        let path = folder.join(path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

/// Elden Ring, with the sources as a load leaves them: none is read yet.
fn elden_ring() -> World {
    let world = World::with(ProjectType::ER, &files_of(&fixture("tae_data/er")), |settings| {
        settings.time_act_editor.TimeActEditor_Export_Directory = String::new();
    });
    world.load();
    world
}

impl World {
    /// The rows of a list, in view 0: id, cells, and whether it is selected.
    fn rows(&self, list: &str, mut args: Value) -> Vec<(u32, Vec<String>, bool)> {
        args["view"] = json!(0);
        let list = self.call("list/open", json!({ "source": list, "args": args })).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 })).unwrap();
        self.call("list/close", json!({ "list": list })).unwrap();
        let cells = |row: &Value| serde_json::from_value(row["cells"].clone()).unwrap();
        let row = |row: &Value| {
            (row["id"].as_u64().unwrap() as u32, cells(row), row["selected"].as_bool().unwrap_or_default())
        };
        window["rows"].as_array().unwrap().iter().map(row).collect()
    }

    fn names(&self, list: &str, args: Value) -> Vec<String> {
        self.rows(list, args).into_iter().map(|(_, mut cells, _)| cells.swap_remove(0)).collect()
    }

    fn show(&self, source: &str, time_act: &str) {
        let source = self.source(source);
        self.edit(|project| TimeActViews::select_source(project, 0, source));
        self.task("tae/view/read", json!({ "view": 0 })).unwrap();
        self.select(self.id(TIME_ACTS, time_act));
    }

    fn select(&self, time_act: u32) {
        self.call("tae/view/select-time-act", json!({ "view": 0, "timeAct": time_act })).unwrap();
    }

    fn id(&self, list: &str, name: &str) -> u32 {
        let rows = self.rows(list, json!({}));
        rows.iter().find(|row| row.1[0] == name).unwrap_or_else(|| panic!("no {name} in {rows:?}")).0
    }

    fn panels(&self) -> Value {
        self.call("tae/view/panels", json!({ "view": 0 })).unwrap()
    }

    fn undo(&self) {
        self.edit(|project| project.undo(history(0))).unwrap();
    }

    /// The files that were imported and aren't saved yet: ID and size.
    fn pending(&self, source: &str) -> Vec<(i64, usize)> {
        let source = self.source(source);
        self.read(|_, banks| {
            let pending = banks.source(source).unwrap().pending();
            pending.values().map(|file| (file.id, file.bytes.len())).collect()
        })
    }

    fn file(&self, name: &str, data: &[u8]) -> String {
        let path = self.folder.join(name);
        fs::write(&path, data).unwrap();
        path.display().to_string()
    }

    /// Makes a folder that the exports go to.
    fn export_folder(&self) -> PathBuf {
        let folder = self.folder.join("exported");
        fs::create_dir_all(&folder).unwrap();
        self.host.shared.update::<sb_settings::Settings, _>(|settings| {
            settings.time_act_editor.TimeActEditor_Export_Directory = folder.display().to_string();
        });
        folder
    }
}

const SOURCES: &str = "tae/sources";
const TIME_ACTS: &str = "tae/time-acts";
const ANIMATIONS: &str = "tae/animations";

#[test]
fn a_time_act_link_focuses_the_existing_owner_without_replacing_the_other_source() {
    let world = elden_ring();
    world.show("c3000", "a000");
    let animation = world.id(ANIMATIONS, "a000_003000");
    world.select(world.id(TIME_ACTS, "a001"));
    let other = world.edit(TimeActViews::open);
    let player = world.source("c0000");
    world.edit(|p| TimeActViews::select_source(p, other, player));
    let second = || world.call("tae/view/panels", json!({ "view": other })).unwrap();
    assert_eq!(world.panels()["focusRequest"], Value::Null);
    world.edit(|p| TimeActEditor.navigate(p, &["select", "c3000", "3000"]));
    let selected = world.panels();
    let request = selected["focusRequest"].as_u64().unwrap();
    assert_eq!(world.call("tae/view/restore", Value::Null).unwrap(), 2);
    assert_eq!(world.call("tae/views", Value::Null).unwrap()[0]["active"], true);
    assert_eq!(world.panels()["focusRequest"], request);
    assert_eq!(selected["animation"], animation);
    assert_eq!(second()["source"], player);
    assert_eq!(second()["focusRequest"], Value::Null);
    // Clicking a different tab does not replay the old link. Picking the source from that tab focuses it again.
    world.edit(|p| TimeActViews::activate(p, other));
    assert_eq!(world.panels()["focusRequest"], Value::Null);
    let enemy = world.source("c3000");
    assert_eq!(world.edit(|p| TimeActViews::select_source(p, other, enemy)), 0);
    assert_ne!(world.panels()["focusRequest"].as_u64().unwrap(), request);
    assert_eq!(second()["source"], player);
}

#[test]
fn a_new_link_after_failure_requests_a_read_even_when_the_source_did_not_change() {
    let world = elden_ring();
    world.show("c3000", "a000");
    let pending = |id| {
        world.edit(|project| TimeActEditor.navigate(project, &["copyanim", "c3001", "3000", id]));
        let panels = world.panels();
        assert_eq!(panels["sourceName"], "c3000");
        assert_eq!(panels["isWaiting"], true);
        panels["readRequest"].as_u64().unwrap()
    };
    let failed = pending("777003000");
    assert!(world.task("tae/view/read", json!({ "view": 0 })).is_err());
    assert_eq!(world.panels()["readRequest"], Value::Null);
    assert_ne!(pending("3900"), failed);
    world.task("tae/view/read", json!({ "view": 0 })).unwrap();
    assert_eq!(world.panels()["sourceName"], "c3001");
    assert_eq!(world.panels()["readRequest"], Value::Null);
}

#[test]
fn the_lists_follow_the_view() {
    let world = elden_ring();
    let characters = json!({ "kind": "Character" });
    assert_eq!(world.names(SOURCES, characters.clone()), ["c0000", "c3000", "c3001"]);
    assert_eq!(world.names(SOURCES, json!({ "kind": "Character", "filter": "c300" })).len(), 2);
    assert_eq!(world.names(SOURCES, json!({ "kind": "Asset" })), ["aeg001_003"]);
    assert_eq!(world.rows(TIME_ACTS, json!({})), []);
    assert_eq!(world.panels()["isWaiting"], json!(false));

    let source = world.source("c3000");
    let list = world.call("list/open", json!({ "source": SOURCES, "args": { "view": 0, "kind": "Character" } }));
    let rows = json!({ "kind": "One", "id": source });
    world.call("list/select", json!({ "list": list.unwrap()["list"], "rows": rows, "mode": "Replace" })).unwrap();
    let panels = world.panels();
    assert_eq!((&panels["sourceName"], &panels["isWaiting"]), (&json!("c3000"), &json!(true)));
    assert!(world.rows(SOURCES, characters)[1].2);
    world.task("tae/view/read", json!({ "view": 0 })).unwrap();
    let panels = world.panels();
    assert_eq!((&panels["isWaiting"], &panels["nameMask"]), (&json!(false), &json!("aXXX")));
    assert_eq!([&panels["hasAssets"], &panels["canSaveDeflate"], &panels["hasBehaviors"]], [true, true, false]);
    assert_eq!(world.names(TIME_ACTS, json!({})), ["a000", "a001", "a002"]);
    assert_eq!(world.names(TIME_ACTS, json!({ "filter": "a001" })), ["a001"]);

    world.select(world.id(TIME_ACTS, "a001"));
    assert_eq!(world.names(ANIMATIONS, json!({})), ["a001_003000", "a001_003001", "a001_003005"]);
    assert_eq!(world.names(ANIMATIONS, json!({ "filter": "3005" })), ["a001_003005"]);
}

#[test]
fn what_is_typed_is_checked() {
    let world = elden_ring();
    world.show("c3000", "a000");
    let time_act = world.id(TIME_ACTS, "a000");
    let check =
        |name: &str| world.call("tae/time-act/check-name", json!({ "timeAct": time_act, "name": name })).unwrap();
    assert_eq!(check("a005"), Value::Null);
    assert_eq!(check("a000"), Value::Null, "it is its own");
    for wrong in ["a001", "walk", ""] {
        assert!(check(wrong).is_string(), "{wrong}");
    }
    let animation = world.id(ANIMATIONS, "a000_003000");
    let check = |text: &str| world.call("tae/animation/check-id", json!({ "animation": animation, "text": text }));
    assert_eq!(
        check(" 3002 ").unwrap(),
        json!({ "current": "3000", "refusal": null, "name": "a000_003002", "isSame": false })
    );
    assert_eq!(check("3000").unwrap()["isSame"], json!(true));
    for wrong in ["3001", "3x", ""] {
        assert!(check(wrong).unwrap()["refusal"].is_string(), "{wrong}");
    }
}

#[test]
fn animations_are_made_and_copied() {
    let world = elden_ring();
    world.show("c3000", "a000");
    let edit = |name: &str, key: &str, id: u32| world.call(name, json!({ "view": 0, key: id })).unwrap();
    let first = world.id(ANIMATIONS, "a000_003000");
    let time_act = world.id(TIME_ACTS, "a000");
    edit("tae/animation/duplicate", "animation", first);
    let all = ["a000_003000", "a000_003001", "a000_003002", "a000_003005"];
    assert_eq!(world.names(ANIMATIONS, json!({})), all);
    assert_eq!(world.panels()["animationName"], json!("a000_003002"), "the copy is selected");
    world.undo();

    world.call("tae/animation/create", json!({ "view": 0, "timeAct": time_act, "after": first })).unwrap();
    assert_eq!(world.names(ANIMATIONS, json!({})), all);
    world.undo();
    world.call("tae/animation/create", json!({ "view": 0, "timeAct": time_act, "after": null })).unwrap();
    assert_eq!(world.panels()["animationName"], json!("a000_003006"));
    world.undo();

    assert_eq!(world.panels()["copied"], Value::Null);
    edit("tae/animation/copy", "animation", first);
    assert_eq!(world.panels()["copied"], json!("a000_003000"));
    edit("tae/animation/paste", "timeAct", time_act);
    assert_eq!(world.panels()["animationName"], json!("a000_003002"), "3000 is taken");
    // It is there for another source, and gone with the project's time acts
    world.show("c0000", "a033");
    edit("tae/animation/paste", "timeAct", world.id(TIME_ACTS, "a033"));
    assert_eq!(world.panels()["animationName"], json!("a033_003006"));
    world.load();
    assert_eq!(world.panels()["copied"], Value::Null);
}

#[test]
fn a_time_act_is_duplicated_with_its_files() {
    let world = elden_ring();
    world.show("c0000", "a033");
    let old = world.id(TIME_ACTS, "a033");
    // It isn't in a file yet
    let path = world.file("own.hkx", b"motion");
    let animation = world.id(ANIMATIONS, "a033_003005");
    let import = json!({ "view": 0, "animation": animation, "path": path, "confirmed": ["Replace", "OtherTypes"] });
    assert_eq!(world.task("tae/animation/import", import).unwrap(), Value::Null);
    assert_eq!(world.pending("c0000"), [(33_003_005, 6)]);
    assert_eq!(world.rows(ANIMATIONS, json!({ "filter": "3005" }))[0].1[2], "*");

    world.task("tae/time-act/duplicate", json!({ "view": 0, "timeAct": old })).unwrap();
    assert_eq!(world.names(TIME_ACTS, json!({})), ["a000", "a033", "a034"]);
    let new = world.pending("c0000");
    assert!(new.contains(&(34_003_005, 6)), "{new:?}");
    assert_eq!(world.panels()["timeActName"], json!("a034"));
    // One undo for both
    world.undo();
    assert_eq!(world.names(TIME_ACTS, json!({})), ["a000", "a033"]);
    assert_eq!(world.pending("c0000"), [(33_003_005, 6)]);

    // One that plays the files of another character gets none
    world.show("c3001", "a000");
    let old = world.id(TIME_ACTS, "a000");
    world.task("tae/time-act/duplicate", json!({ "view": 0, "timeAct": old })).unwrap();
    assert_eq!(world.names(TIME_ACTS, json!({})), ["a000", "a001"]);
    assert_eq!(world.pending("c3001"), []);
    assert_eq!(world.save(SaveScope::All).failed.len(), 0);
}

#[test]
fn time_acts_go_to_files_and_back() {
    let world = elden_ring();
    world.show("c3000", "a000");
    let time_act = world.id(TIME_ACTS, "a000");
    let export = |overwrite: bool| {
        world.task("tae/time-act/export", json!({ "timeAct": time_act, "overwrite": overwrite })).unwrap()
    };
    assert_eq!(export(false)["kind"], json!("NoFolder"));
    let path = world.export_folder().join("c3000").join("a000.tae");
    assert_eq!(export(false), json!({ "kind": "Done", "count": 1 }));
    let written = fs::read(&path).unwrap();
    assert_eq!(export(false), json!({ "kind": "Exists", "count": 1, "path": path.display().to_string() }));
    assert_eq!(export(true)["kind"], json!("Done"));

    let import = |path: &str, existing: Value| {
        let args = json!({ "view": 0, "timeAct": time_act, "path": path, "existing": existing });
        world.task("tae/time-act/import", args)
    };
    let path = path.display().to_string();
    assert_eq!(import(&path, Value::Null).unwrap(), json!({ "replaces": "a000" }));
    assert_eq!(world.names(TIME_ACTS, json!({})).len(), 3, "nothing is done yet");
    import(&path, json!("Keep")).unwrap();
    assert_eq!(world.names(TIME_ACTS, json!({})), ["a000", "a001", "a002", "a003"]);
    world.undo();
    world.select(time_act);
    let animation = world.id(ANIMATIONS, "a000_003000");
    world.call("tae/animation/delete", json!({ "view": 0, "animation": animation })).unwrap();
    import(&path, json!("Replace")).unwrap();
    assert_eq!(world.names(ANIMATIONS, json!({})).len(), 3, "it is as it was");
    world.undo();
    assert_eq!(world.names(ANIMATIONS, json!({})).len(), 2);

    // The name says where it goes, and one that isn't a time act's goes to the next free place
    import(&world.file("A017.tae", &written), Value::Null).unwrap();
    import(&world.file("walk.tae", &written), Value::Null).unwrap();
    assert_eq!(world.names(TIME_ACTS, json!({})), ["a000", "a001", "a002", "a003", "a017"]);
    // Neither one of another game nor one that isn't any
    let other = World::of(ProjectType::DS1, &fixture("tae_data/ds1"));
    let bytes = other.read(|_, banks| banks.model_sources().next().unwrap().entries()[0].bytes().unwrap());
    let error = import(&world.file("a018.tae", &bytes), Value::Null).unwrap_err();
    assert!(error.message.contains("DS1"), "{error}");
    assert!(import(&world.file("a019.tae", b"no time act"), Value::Null).is_err());
    assert!(import("/not/there.tae", Value::Null).is_err());
    assert_eq!(world.names(TIME_ACTS, json!({})).len(), 5);
}

#[test]
fn animations_go_to_files_and_back() {
    let world = elden_ring();
    world.show("c3000", "a000");
    let animation = world.id(ANIMATIONS, "a000_003000");
    let export = |animation: Option<u32>, overwrite: bool| {
        let args = json!({ "view": 0, "animation": animation, "filter": "", "exact": false, "overwrite": overwrite });
        world.task("tae/animation/export", args)
    };
    assert_eq!(export(Some(animation), false).unwrap()["kind"], json!("NoFolder"));
    let folder = world.export_folder().join("c3000").join("hkx");
    assert_eq!(export(Some(animation), false).unwrap(), json!({ "kind": "Done", "count": 1 }));
    let path = folder.join("a00_3000.hkx");
    assert_eq!(fs::read(&path).unwrap(), b"enemy");
    let exists = export(Some(animation), false).unwrap();
    assert_eq!(exists, json!({ "kind": "Exists", "count": 1, "path": path.display().to_string() }));
    let exists = export(None, false).unwrap();
    assert_eq!((&exists["kind"], &exists["path"]), (&json!("Exists"), &json!(folder.display().to_string())));
    assert_eq!(export(None, true).unwrap()["kind"], json!("Done"));

    let new = world.file("new.hkx", b"other");
    let import = |path: &str, confirmed: Value| {
        let args = json!({ "view": 0, "animation": animation, "path": path, "confirmed": confirmed });
        world.task("tae/animation/import", args)
    };
    assert_eq!(import(&new, json!([])).unwrap(), json!("Replace"));
    assert_eq!(world.pending("c3000"), []);
    assert_eq!(import(&new, json!(["Replace", "OtherTypes"])).unwrap(), Value::Null);
    assert_eq!(world.pending("c3000"), [(3000, 5)]);
    // What was imported is what it plays now
    export(Some(animation), true).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"other");
    world.undo();
    assert_eq!(world.pending("c3000"), []);
    assert!(import(&world.file("empty.hkx", b""), json!([])).is_err());

    // It plays those of c3000, also into files
    world.show("c3001", "a000");
    let animation = world.id(ANIMATIONS, "a000_003000");
    let args = json!({ "view": 0, "animation": animation, "path": new, "confirmed": [] });
    let error = world.task("tae/animation/import", args).unwrap_err();
    assert!(error.message.contains("c3001"), "{error}");
    assert_eq!(export(Some(animation), false).unwrap()["kind"], json!("Done"));
    assert_eq!(fs::read(world.folder.join("exported/c3001/hkx/a00_3000.hkx")).unwrap(), b"enemy");
}

#[test]
fn an_import_of_another_is_followed() {
    let world = elden_ring();
    world.show("c3000", "a000");
    let [from, to] = ["a000_003001", "a000_003005"].map(|name| world.id(ANIMATIONS, name));
    // 3005 plays what 3001 plays, and 3001 what 3000 plays
    world.edit(|project| {
        let banks = project.parts.get_mut::<ed_tae::tae_data::TimeActBanks>()?;
        for (animation, id) in [(to, 3001), (from, 3000)] {
            banks.edit_animation(animation, |edit| {
                edit.animation.data.mini_header =
                    AnimMiniHeader::ImportOtherAnim { import_from_anim_id: id, unknown: 0 };
                Ok(())
            })?;
        }
        Ok(())
    });
    world.export_folder();
    let args = json!({ "view": 0, "animation": to, "filter": "", "exact": false, "overwrite": false });
    world.task("tae/animation/export", args).unwrap();
    let files: Vec<_> = fs::read_dir(world.folder.join("exported/c3000/hkx")).unwrap().collect();
    let files: Vec<_> = files.into_iter().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();

    assert_eq!(files, ["a00_3000.hkx"]);
}
