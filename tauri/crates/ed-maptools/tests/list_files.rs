//! Load lists, entry file lists, part token lists and the AI threads of Armored Core VI, on made-up files.

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::Path;

use common::*;
use ed_map::session::MapSession;
use sb_assets::{Enfl, EnflEntry};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_fields::Value as Field;
use sb_io::SoulsFile;
use sb_mapfiles::aith::{Aith, Entry};
use sb_maps::read::MapFile;
use serde_json::{json, Value};

const LOAD_LIST: &str = "map/worldmsblist.worldloadlistlist.dcx";
const TEXT: &str =
    "#Maps\r\nmap:/MapStudio/m10_00_00_00.msb\t# first\r\n\r\n#map:/MapStudio/m11_00_00_00.msb # off\r\n";
const TOKENS: &str = "map/partstokenidlist/partstokenidlist.ptidlbnd.dcx";

fn dcx(data: &[u8]) -> Vec<u8> {
    sb_containers::compress(data, sb_containers::DcxType::DcxZstd).unwrap()
}

fn text(value: &str) -> Field {
    Field::String(value.to_owned())
}

impl World {
    fn load(&self, map: &str) {
        self.call("map/load-all", json!({ "view": 0, "maps": [map], "preferred": null })).unwrap();
        let find = || self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
        while let Some(task) = find() {
            let _ = self.host.shared.tasks().wait(task.id);
        }
    }

    fn files(&self, kind: &str) -> Vec<Value> {
        self.call("map/lists/files", json!({"kind":kind})).unwrap().as_array().unwrap().clone()
    }

    fn open(&self, kind: &str, name: &str) -> Value {
        let files = self.files(kind);
        let file = files.iter().find(|f| f["name"] == name).unwrap();
        self.call("map/lists/open", json!({"kind":kind,"path": file["path"]})).unwrap()
    }

    fn show(&self, doc: &Value) -> Value {
        self.call("map/lists/show", json!({"doc": doc, "count":100, "raw":true})).unwrap()
    }

    fn revision(&self, doc: &Value) -> Value {
        json!({"doc":doc, "version":self.show(doc)["version"]})
    }

    fn edit(&self, doc: &Value, change: Value) -> Result<Value> {
        self.call("map/lists/edit", json!({"view":0, "target":self.revision(doc),"change":change}))
    }

    fn group(&self, kind: &str) -> Value {
        let files = self.files(kind);
        let revisions: Vec<_> = files
            .iter()
            .filter(|f| f["dirty"] == true)
            .map(|f| json!({"doc":f["doc"],"version":f["version"]}))
            .collect();
        json!({"kind":kind, "revisions":revisions})
    }

    fn save(&self, kind: &str) {
        let result = self.call("map/lists/save-kind", self.group(kind)).unwrap();
        assert_eq!(result["failed"], json!([]));
    }

    fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "map", "view": 0 })).unwrap();
    }

    fn written(&self, path: &str) -> Vec<u8> {
        let data = fs::read(self.folder.join("project").join(path)).unwrap();
        sb_containers::decompress(&data).unwrap().0
    }
}

fn er_world() -> World {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    add(map.regions_mut(), "Other", "start", vec![("EntityID", Field::U32(10_002_960))]);
    let entries = |entries: &[(&str, i64)]| {
        let mut enfl = Enfl::default();
        for (path, hash) in entries {
            enfl.strings.push((*path).to_owned());
            enfl.struct2s.push(EnflEntry { unk1: *hash });
        }
        enfl.to_bytes().unwrap()
    };
    let one = entries(&[("chr:/c1000", 0x5_0000_0007), ("sfx:/a", 3)]);
    let files = [
        msb("m10_00_00_00", &map),
        (LOAD_LIST.to_owned(), dcx(TEXT.as_bytes())),
        ("map/entryfilelist/e100029/e10002960.entryfilelist".to_owned(), one),
        ("map/entryfilelist/i100000/i10000001.entryfilelist".to_owned(), entries(&[("SFX:/B", 9)])),
    ];
    let world = World::with(ProjectType::ER, &files, &[("NpcParam", vec![row(10, "", &[])])], ed_maptools::register);
    world.load("m10_00_00_00");
    world
}

#[test]
fn a_load_list_is_edited_by_line_and_as_text() {
    let world = er_world();
    let doc = world.open("Load", "worldmsblist");
    assert_eq!(world.show(&doc)["total"], 4);
    let shown = world.call("map/lists/show", json!({"doc":doc,"count":40,"hide_blank":true})).unwrap();
    assert_eq!(shown["total"], 3);
    assert_eq!(shown["rows"][2]["row"], 3);
    let edit = |change| world.edit(&doc, change);
    edit(json!({"Enable":{"row":3,"enabled":true}})).unwrap();
    edit(json!({"Move":{"row":0,"to":1}})).unwrap();
    edit(json!({"AddLine":{"value":world.show(&doc)["default_path"]}})).unwrap();
    edit(json!({"Remove":{"row":2}})).unwrap();
    let wanted =
        "map:/MapStudio/m10_00_00_00.msb\t# first\n#Maps\nmap:/MapStudio/m11_00_00_00.msb # off\nmap:/MapStudio/\n";
    assert_eq!(world.show(&doc)["text"], wanted);
    assert!(edit(json!({"Remove":{"row":9}})).is_err());
    assert_eq!(world.show(&doc)["dirty"], true);
    let found = world.call("map/lists/show", json!({"doc":doc,"count":10,"filter":"first","hide_blank":true})).unwrap();
    assert_eq!(found["total"], 1);
    world.save("Load");
    assert_eq!(world.written(LOAD_LIST), wanted.replace('\n', "\r\n").as_bytes());
    assert_eq!(world.show(&doc)["dirty"], false);
    for _ in 0..4 {
        world.undo();
    }
    assert_eq!(world.show(&doc)["dirty"], true);
    world.call("map/lists/revert-kind", world.group("Load")).unwrap();
    assert_eq!(world.show(&doc)["text"], wanted);
    edit(json!({"Raw":{"value":"other:/a\n"}})).unwrap();
    assert_eq!(world.show(&doc)["total"], 1);
}

#[test]
fn an_entry_takes_its_hash_from_another_list() {
    let world = er_world();
    let has = |name: &str| world.files("Entry").iter().any(|f| f["name"] == name);
    assert!(has("e10002960") && has("i10000001") && has("e0010000980"));
    let doc = world.open("Entry", "e10002960");
    let state = world.show(&doc);
    assert_eq!(state["owner"]["map"], "m10_00_00_00");
    assert!(state["owner"]["object"]["id"].is_u64());
    assert_eq!(state["rows"][0]["value"], "3");
    assert_eq!(state["rows"][1]["value"], (0x5_0000_0007_i64).to_string());
    let add = |entry: &str, blank: bool| {
        world.call("map/lists/import", json!({"view":0, "target":world.revision(&doc), "path": entry, "blank":blank}))
    };
    add(" sfx:/b ", false).unwrap();
    let row = &world.show(&doc)["rows"][2];
    assert_eq!(row["path"], "SFX:/B");
    assert_eq!(row["source"], "i10000001.entryfilelist");
    assert_eq!(row["value"], "9");
    assert!(add("sfx:/b", true).is_err());
    assert!(add("sfx:/unknown", false).is_err());
    assert!(add("  ", true).is_err());
    add("sfx:/unknown", true).unwrap();
    assert_eq!(world.show(&doc)["rows"][3]["blank"], true);
    world.edit(&doc, json!({"Remove":{"row":2}})).unwrap();
    world.undo();
    assert_eq!(world.show(&doc)["rows"][2]["source"], "i10000001.entryfilelist");
    world.edit(&doc, json!({"Remove":{"row":1}})).unwrap();
    world.save("Entry");
    let written = fs::read(world.folder.join("project/map/entryfilelist/e100029/e10002960.entryfilelist")).unwrap();
    let mut strings = Enfl::from_bytes(&written).unwrap().strings;
    strings.sort();
    assert_eq!(strings, ["SFX:/B", "sfx:/a", "sfx:/unknown"]);
    let copy =
        |name: &str| world.call("map/lists/create", json!({"Entry":{"source":world.revision(&doc),"name":name}}));
    assert!(copy("e10a").is_err());
    assert!(copy("i10000001").is_err());
    let copied = copy("e11002960").unwrap();
    assert_eq!(world.show(&copied)["dirty"], true);
    world.save("Entry");
    assert!(world.folder.join("project/map/entryfilelist/e110029/e11002960.entryfilelist").exists());
    let invasion = world.open("Entry", "i10000001");
    assert_eq!(world.show(&invasion)["owner"]["invasion"], 1);
    copy("e12002960").unwrap();
    let stale = world.group("Entry");
    let last = copy("e13002960").unwrap();
    assert!(world.call("map/lists/revert-kind", stale.clone()).is_err());
    assert!(world.call("map/lists/save-kind", stale).is_err());
    let stale = world.group("Entry");
    world.edit(&last, json!({"Remove":{"row":1}})).unwrap();
    assert!(world.call("map/lists/revert-kind", stale).is_err());
    assert!(has("e12002960") && has("e13002960"));
    world.call("map/lists/revert-kind", world.group("Entry")).unwrap();
    assert!(has("e11002960") && !has("e12002960") && !has("e13002960"));
}

fn ac6_files() -> Vec<(String, Vec<u8>)> {
    let mut map = MapFile::new(ProjectType::AC6).unwrap();
    for (class, name, token) in [("Enemy", "c1", 5), ("Enemy", "c2", -1), ("DummyEnemy", "c3", 7), ("Enemy", "c4", 6)] {
        let fields = vec![("ModelName", text("c1000")), ("PartsTokenParamID", Field::I32(token))];
        add(map.parts_mut(), class, name, fields);
    }
    map.rebuild_models("m01_00_00_00");
    let mut binder = Bnd4 { version: "07D7R6".to_owned(), ..Bnd4::default() };
    let name = |map: &str| Some(format!(r"W:\FNR\List\{map}.ptidl"));
    binder.files.push(BinderFile::new(FileFlags::FLAG1, 0, name("m01_00_00_00"), b"5\n9\n".to_vec()));
    binder.files.push(BinderFile::new(FileFlags::FLAG1, 1, name("m02_00_00_00"), b"1\n".to_vec()));
    let mut entry = Entry { map_aa: 1, ..Entry::default() };
    entry.set_index(4);
    entry.set_block_index(3);
    vec![
        msb("m01_00_00_00", &map),
        (TOKENS.to_owned(), dcx(&binder.to_bytes().unwrap())),
        ("map/aithreadinfo/0010.aith.dcx".to_owned(), dcx(&Aith { entries: vec![entry] }.to_bytes().unwrap())),
        ("map/aithreadinfo/0020.aith.dcx".to_owned(), dcx(&[])),
    ]
}

/// It needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/list_files_project/project");
    let list =
        Enfl { strings: vec!["chr:/c1000".to_owned()], struct2s: vec![EnflEntry { unk1: 7 }], ..Enfl::default() };
    let more = [
        ("map/worldmsblist.worldloadlistlist".to_owned(), TEXT.as_bytes().to_vec()),
        ("map/entryfilelist/e010000/e0100000999.entryfilelist".to_owned(), list.to_bytes().unwrap()),
    ];
    for (path, data) in ac6_files().into_iter().chain(more) {
        let file = folder.join(&path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, &data).unwrap();
        }
        assert!(fs::read(&file).unwrap() == data, "{path} is old: UPDATE_FIXTURES=1");
    }
}

fn ac6_world() -> World {
    let params = [("PartsTokenParam", vec![row(5, "arms", &[])]), ("MissionParam", vec![row(10, "first", &[])])];
    let world = World::with(ProjectType::AC6, &ac6_files(), &params, ed_maptools::register);
    world.load("m01_00_00_00");
    world
}

#[test]
fn part_tokens_are_compared_with_the_map_and_taken_from_it() {
    let world = ac6_world();
    let doc = world.open("Tokens", "partstokenidlist");
    let state = world.show(&doc);
    assert_eq!(state["maps"][0]["loaded"], 3);
    assert_eq!(state["maps"][0]["matches"], false);
    assert_eq!(state["rows"][0]["name"], "arms");
    assert_eq!(state["rows"][0]["enemy"]["name"], "c1");
    assert_eq!(state["rows"][1]["enemy"]["name"], "c4");
    assert_eq!(state["rows"][1]["expected"], 6);
    let edit = |change| world.edit(&doc, change);
    let map = "m01_00_00_00";
    edit(json!({"Generate":{"map":map}})).unwrap();
    assert_eq!(world.show(&doc)["maps"][0]["matches"], true);
    assert!(edit(json!({"Generate":{"map":"m02_00_00_00"}})).is_err());
    edit(json!({"Duplicate":{"map":map,"row":0}})).unwrap();
    edit(json!({"Token":{"map":map,"row":1,"id":8}})).unwrap();
    edit(json!({"Move":{"map":map,"row":0,"to":0}})).unwrap();
    edit(json!({"RemoveMap":{"map":"m02_00_00_00"}})).unwrap();
    let add = |map: &str| edit(json!({"AddMap":{"map":map,"block":0}}));
    assert!(add("m1").is_err());
    assert!(add(map).is_err());
    add("m00_00_00_00").unwrap();
    assert_eq!(world.show(&doc)["maps"][1]["past"], 1);
    world.save("Tokens");
    let binder = Bnd4::from_bytes(&world.written(TOKENS)).unwrap();
    let files: Vec<_> = binder.files.iter().map(|file| (file.id, file.name.as_deref().unwrap())).collect();
    assert_eq!(files, [(0, r"W:\FNR\List\m00_00_00_00.ptidl"), (1, r"W:\FNR\List\m01_00_00_00.ptidl")]);
    assert_eq!(binder.files[1].bytes, b"5\n8\n6\n7\n");
}

#[test]
fn ai_threads_are_made_for_the_enemies_of_a_map() {
    let world = ac6_world();
    let files = world.files("Threads");
    assert_eq!(files[0]["name"], "0010");
    assert_eq!(files[0]["mission_name"], "first");
    let blocks = world.call("map/lists/blocks", Value::Null).unwrap();
    assert_eq!(blocks["m01_00_00_00"], 3);
    assert!(world.files("Threads").iter().all(|f| f["doc"].is_null()));
    let old = world.open("Threads", "0010");
    let map = &world.show(&old)["maps"][0];
    assert_eq!(
        (&map["block"], &map["count"], &map["missing"], &map["past"]),
        (&json!(3), &json!(1), &json!(3), &json!(1))
    );
    let add = |mission: u32| world.call("map/lists/create", json!({"Threads":{"mission":mission,"template":old}}));
    assert!(add(10000).is_err());
    assert!(add(10).is_err());
    let doc = add(30).unwrap();
    let edit = |change| world.edit(&doc, change);
    let map = json!({"AddMap":{"map":"m01_00_00_00","block":0}});
    edit(map.clone()).unwrap();
    assert!(edit(map).is_err());
    assert_eq!(world.show(&doc)["maps"][0]["block"], 3);
    edit(json!({"Generate":{"map":null}})).unwrap();
    assert!(edit(json!({"Thread":{"row":0,"index":0,"slots":[9,0,0]}})).is_err());
    edit(json!({"Thread":{"row":0,"index":0,"slots":[4,0,0]}})).unwrap();
    edit(json!({"Thread":{"row":2,"index":7,"slots":[2,2,2]}})).unwrap();
    let state = world.show(&doc);
    assert_eq!(state["rows"][0]["enemy"]["name"], "c1");
    assert_eq!(state["rows"][0]["slots"][0], 4);
    assert!(state["rows"][2]["enemy"].is_null());
    edit(json!({"AddMap":{"map":"m09_00_00_00","block":1}})).unwrap();
    assert!(edit(json!({"Generate":{"map":null}})).is_err());
    edit(json!({"RemoveMap":{"map":"m09_00_00_00"}})).unwrap();
    edit(json!("Assign")).unwrap();
    world.save("Threads");
    let written = Aith::from_bytes(&world.written("map/aithreadinfo/0030.aith.dcx")).unwrap().entries;
    let shares: Vec<_> = written.iter().map(|entry| (entry.index(), entry.block_index(), entry.slot5)).collect();
    assert_eq!(shares, [(0, 3, 0), (1, 3, 1), (7, 3, 2)]);
    add(40).unwrap();
    world.call("map/lists/revert-kind", world.group("Threads")).unwrap();
    assert_eq!(world.files("Threads").len(), files.len() + 1);
    let count = |project: &Project| Ok(project.parts.get::<MapSession>()?.maps().len());
    assert_eq!(world.host.read_project(world.id, count).unwrap(), 1);
}
