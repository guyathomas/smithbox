//! Load lists, entry file lists, part token lists and the AI threads of Armored Core VI, on made-up files.

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::Path;

use base64::Engine;
use common::*;
use ed_map::session::MapSession;
use ed_maptools::list_files::{make_threads, read_tokens, write_tokens, LoadList};
use sb_assets::{Enfl, EnflEntry};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_fields::Value as Field;
use sb_io::SoulsFile;
use sb_mapfiles::aith::{Aith, Entry};
use sb_maps::read::MapFile;
use serde::Deserialize;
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

    fn open(&self, kind: &str) {
        self.call("map/list-files/open", json!({ "kind": kind, "path": null })).unwrap();
    }

    fn save(&self, kind: &str) {
        self.call("map/list-files/save", json!({ "kind": kind })).unwrap();
    }

    fn state(&self, of: &str) -> Value {
        self.call(&format!("map/{of}/state"), json!({ "view": 0 })).unwrap()
    }

    /// The cells of all rows.
    fn rows(&self, list: &str, args: Value) -> Vec<Vec<String>> {
        let opened = self.call("list/open", json!({ "source": list, "args": args })).unwrap();
        let window = json!({ "list": opened["list"], "first": 0, "count": 10_000 });
        let rows = self.call("list/window", window).unwrap()["rows"].as_array().unwrap().clone();
        let cells = |row: Value| {
            let cells = row["cells"].as_array().unwrap().iter();
            cells.map(|cell| cell.as_str().unwrap().to_owned()).collect()
        };
        rows.into_iter().map(cells).collect()
    }

    /// Clicks the row that begins with this name.
    fn pick(&self, list: &str, args: Value, name: &str) {
        let opened = self.call("list/open", json!({ "source": list, "args": args })).unwrap();
        let window = json!({ "list": opened["list"], "first": 0, "count": 10_000 });
        let window = self.call("list/window", window).unwrap();
        let row = window["rows"].as_array().unwrap().iter().find(|row| row["cells"][0] == name).unwrap();
        let rows = json!({ "kind": "One", "id": row["id"] });
        self.call("list/select", json!({ "list": opened["list"], "rows": rows, "mode": "Replace" })).unwrap();
    }

    fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "map", "view": 0 })).unwrap();
    }

    fn written(&self, path: &str) -> Vec<u8> {
        let data = fs::read(self.folder.join("project").join(path)).unwrap();
        sb_containers::decompress(&data).unwrap().0
    }
}

fn refusal(result: Result<Value>) -> String {
    let error = result.unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);
    error.message
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-maptools/list_files", ed_maptools::list_files::register);
}

#[test]
fn load_lists_keep_their_bytes() {
    for text in ["", "a", "map:/a\r\nmap:/b", "map:/a\nmap:/b\n\n", "map:/a  # x#y\r\n#\r\n", TEXT] {
        assert_eq!(LoadList::from_bytes(text.as_bytes()).to_bytes(), text.as_bytes());
    }
    let padded = b"map:/a\r\n\0\0\0\0\0\0\0\0\0\0\0\0";
    let mut list = LoadList::from_bytes(padded);
    assert_eq!(list.to_bytes(), padded);
    // Another length is filled up to 16
    list.lines[0].path.push_str("bc");
    assert_eq!(list.to_bytes(), b"map:/abc\r\n\0\0\0\0\0\0");
    assert_eq!(list.default_path(), "map:/MapStudio/");
}

/// What parity-app/Generators/MaptoolsListFiles.cs wrote.
#[test]
fn files_are_written_as_in_c_sharp() {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Cases {
        load_lists: Vec<Case>,
        tokens: String,
        threads: String,
    }
    #[derive(Deserialize)]
    struct Case {
        data: String,
        same: String,
        edits: Vec<Edit>,
    }
    #[derive(Deserialize)]
    struct Edit {
        line: usize,
        what: String,
        data: String,
    }
    let bytes = |text: &str| base64::engine::general_purpose::STANDARD.decode(text).unwrap();

    let cases: Cases = serde_json::from_str(include_str!("fixtures/list_files/cases.json")).unwrap();
    for case in &cases.load_lists {
        let data = bytes(&case.data);
        assert_eq!(LoadList::from_bytes(&data).to_bytes(), bytes(&case.same));
        for edit in &case.edits {
            let mut list = LoadList::from_bytes(&data);
            let line = &mut list.lines[edit.line];
            match edit.what.as_str() {
                "off" => line.set_enabled(false),
                "on" => line.set_enabled(true),
                "comment" => line.set_comment("new"),
                _ => line.set_comment(""),
            }
            let (now, wanted) = (list.to_bytes(), bytes(&edit.data));
            assert_eq!(now, wanted, "{:?}, line {}, {}", String::from_utf8_lossy(&data), edit.line, edit.what);
        }
    }
    assert_eq!(write_tokens(&[5, 0, -3, 2_000_000_000]), bytes(&cases.tokens));
    let entries = make_threads([("m01_02_30_00", 0x12, 14), ("m09_00_00_01", 0xFF, 0), ("m50_10_99_00", 0, 3)]);
    assert_eq!(Aith { entries }.to_bytes().unwrap(), bytes(&cases.threads));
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
    assert_eq!(world.call("map/list-files/kinds", Value::Null).unwrap(), json!(["LoadLists", "EntryLists"]));
    world.open("LoadLists");
    let path = world.call("map/load-lists/files", Value::Null).unwrap()[0]["path"].clone();
    let list = json!({ "path": path, "search": "", "exact": false, "hideBlank": false });
    let lines = || world.rows("map/load-list", list.clone());
    assert_eq!(lines().len(), 4);
    let edit = |edit: Value| world.call("map/load-lists/edit", json!({ "view": 0, "path": path, "edit": edit }));

    edit(json!({ "kind": "Enable", "line": 3, "enabled": true })).unwrap();
    edit(json!({ "kind": "Move", "line": 0, "down": true })).unwrap();
    edit(json!({ "kind": "Insert", "at": null, "what": "Entry" })).unwrap();
    edit(json!({ "kind": "Delete", "line": 2 })).unwrap();
    let text = world.call("map/load-lists/text", json!({ "path": path })).unwrap();
    let wanted =
        "map:/MapStudio/m10_00_00_00.msb\t# first\n#Maps\nmap:/MapStudio/m11_00_00_00.msb # off\nmap:/MapStudio/\n";
    assert_eq!(text, wanted);
    assert_eq!(edit(json!({ "kind": "Delete", "line": 9 })).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.call("map/load-lists/files", Value::Null).unwrap()[0]["unsaved"], true);
    let blank = json!({ "path": path, "search": "first", "exact": false, "hideBlank": true });
    assert_eq!(world.rows("map/load-list", blank).len(), 1);

    world.save("LoadLists");
    assert_eq!(world.written(LOAD_LIST), wanted.replace('\n', "\r\n").as_bytes());
    assert_eq!(world.call("map/load-lists/files", Value::Null).unwrap()[0]["unsaved"], false);
    for _ in 0..4 {
        world.undo();
    }
    assert_eq!(world.call("map/load-lists/files", Value::Null).unwrap()[0]["unsaved"], true);
    // What was saved comes back
    world.call("map/list-files/revert", json!({ "kind": "LoadLists", "path": null })).unwrap();
    world.open("LoadLists");
    assert_eq!(world.call("map/load-lists/text", json!({ "path": path })).unwrap(), wanted);
    edit(json!({ "kind": "Text", "text": "other:/a\n" })).unwrap();
    assert_eq!(lines().len(), 1);
}

#[test]
fn an_entry_takes_its_hash_from_another_list() {
    let world = er_world();
    // Those of the game are in the list as well
    let lists = json!({ "view": 0, "search": "" });
    let has = |name: &str| world.rows("map/entry-lists", lists.clone()).iter().any(|row| row[0] == name);
    assert!(has("e10002960") && has("i10000001") && has("e0010000980"));
    world.pick("map/entry-lists", lists.clone(), "e10002960");
    let state = world.state("entry-lists");
    assert_eq!(
        (&state["name"], &state["map"], &state["count"]),
        (&json!("e10002960"), &json!("m10_00_00_00"), &Value::Null)
    );
    assert!(state["object"].is_u64());
    let path = state["path"].clone();
    world.call("map/list-files/open", json!({ "kind": "EntryLists", "path": path })).unwrap();
    let args = json!({ "path": path, "search": "", "exact": false });
    let entries = || world.rows("map/entry-lists/entries", args.clone());
    // In the order of the hash table
    assert_eq!(entries()[0], ["0", "sfx:/a", "00000003", "0000000000000003", "", ""]);
    assert_eq!(entries()[1], ["1", "chr:/c1000", "00000007", "0000000500000007", "", ""]);

    let add = |entry: &str, blank: bool| {
        world.call("map/entry-lists/add", json!({ "view": 0, "path": path, "entry": entry, "blank": blank }))
    };
    // Written as in the other list, which isn't open
    add(" sfx:/b ", false).unwrap();
    assert_eq!(entries()[2], ["2", "SFX:/B", "00000009", "0000000000000009", "copied", "i10000001"]);
    refusal(add("sfx:/b", true));
    refusal(add("sfx:/unknown", false));
    refusal(add("  ", true));
    add("sfx:/unknown", true).unwrap();
    assert_eq!(entries()[3][4], "blank");
    world.call("map/entry-lists/delete", json!({ "view": 0, "path": path, "entry": 1 })).unwrap();
    world.save("EntryLists");
    let written = fs::read(world.folder.join("project/map/entryfilelist/e100029/e10002960.entryfilelist")).unwrap();
    let mut strings = Enfl::from_bytes(&written).unwrap().strings;
    strings.sort();
    assert_eq!(strings, ["SFX:/B", "sfx:/a", "sfx:/unknown"]);

    // A copy goes into the folder of its name, and is written with the next save
    let copy = |name: &str| world.call("map/entry-lists/copy", json!({ "view": 0, "path": path, "name": name }));
    refusal(copy("e10a"));
    refusal(copy("i10000001"));
    copy("e11002960").unwrap();
    assert_eq!(world.state("entry-lists")["name"], "e11002960");
    assert_eq!(world.state("entry-lists")["unsaved"], true);
    world.save("EntryLists");
    assert!(world.folder.join("project/map/entryfilelist/e110029/e11002960.entryfilelist").exists());

    world.pick("map/entry-lists", lists.clone(), "i10000001");
    let owner = world.state("entry-lists");
    assert_eq!(owner["name"], "i10000001");
    assert_eq!(owner["owner"].as_array().unwrap().len(), 2);

    // One that was never written goes with its changes
    copy("e12002960").unwrap();
    world.call("map/list-files/revert", json!({ "kind": "EntryLists", "path": null })).unwrap();
    assert!(has("e11002960") && !has("e12002960"));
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
    world.open("PartTokens");
    let state = world.state("part-tokens");
    assert_eq!(state["list"]["map"], "m01_00_00_00");
    assert_eq!(state["list"]["enemies"], json!({ "count": 3, "same": false }));
    let args = json!({ "view": 0, "map": "m01_00_00_00" });
    let entries = || world.rows("map/part-tokens/entries", args.clone());
    assert_eq!(entries()[0][..6], ["0", "5", "arms", "", "c1", "5"]);
    assert_eq!(entries()[1][..6], ["1", "9", "", "none", "c4", "6"]);

    let edit =
        |map: &str, edit: Value| world.call("map/part-tokens/edit", json!({ "view": 0, "map": map, "edit": edit }));
    edit("m01_00_00_00", json!({ "kind": "FromMap" })).unwrap();
    assert_eq!(world.state("part-tokens")["list"]["enemies"]["same"], true);
    refusal(edit("m02_00_00_00", json!({ "kind": "FromMap" })));
    edit("m01_00_00_00", json!({ "kind": "Duplicate", "entry": 0 })).unwrap();
    edit("m01_00_00_00", json!({ "kind": "Set", "entry": 1, "id": 8 })).unwrap();
    edit("m01_00_00_00", json!({ "kind": "Move", "entry": 0, "down": false })).unwrap();
    edit("m02_00_00_00", json!({ "kind": "Remove" })).unwrap();
    let add = |map: &str| world.call("map/part-tokens/add", json!({ "view": 0, "map": map }));
    refusal(add("m1"));
    refusal(add("m01_00_00_00"));
    add("m00_00_00_00").unwrap();
    let lists = world.rows("map/part-tokens/lists", json!({ "view": 0, "search": "" }));
    let marks: Vec<_> = lists.iter().map(|row| (row[0].as_str(), row[2].as_str(), row[3].as_str())).collect();
    assert_eq!(marks, [("m00_00_00_00", "*", "none"), ("m01_00_00_00", "*", "differs")]);

    world.save("PartTokens");
    let binder = Bnd4::from_bytes(&world.written(TOKENS)).unwrap();
    let files: Vec<_> = binder.files.iter().map(|file| (file.id, file.name.as_deref().unwrap())).collect();
    assert_eq!(files, [(0, r"W:\FNR\List\m00_00_00_00.ptidl"), (1, r"W:\FNR\List\m01_00_00_00.ptidl")]);
    assert_eq!(read_tokens(&binder.files[1].bytes).unwrap(), [5, 8, 6, 7]);
}

#[test]
fn ai_threads_are_made_for_the_enemies_of_a_map() {
    let world = ac6_world();
    world.open("AiThreads");
    let missions = json!({ "view": 0, "search": "" });
    let rows = world.rows("map/ai-threads/missions", missions.clone());
    assert_eq!(rows[..2], [["0010", "first", "", ""], ["0020", "", "", ""]]);
    assert_eq!(world.rows("map/ai-threads/missions", json!({ "view": 0, "search": "0010" })), [rows[0].clone()]);
    // Only the game has this one, and there is none here
    assert_eq!(rows[2], ["2010", "", "", "unreadable"]);
    let state = world.state("ai-threads");
    let map = &state["maps"][0];
    assert_eq!((&map["map"], &map["block"], &map["rows"]), (&json!("m01_00_00_00"), &json!(3), &json!(1)));
    assert_eq!(map["enemies"], json!({ "count": 3, "missing": 3, "past": 1 }));

    // The place of the map is known from the other file
    let add = |mission: &str| world.call("map/ai-threads/add", json!({ "view": 0, "mission": mission }));
    refusal(add("10000"));
    refusal(add("10"));
    add("30").unwrap();
    let state = world.state("ai-threads");
    assert_eq!((&state["mission"], &state["unsaved"]), (&json!(30), &json!(true)));
    let path = state["path"].clone();
    let edit = |edit: Value| world.call("map/ai-threads/edit", json!({ "view": 0, "path": path, "edit": edit }));
    edit(json!({ "kind": "AddMap", "map": "m01_00_00_00", "block": 0 })).unwrap();
    refusal(edit(json!({ "kind": "AddMap", "map": "m01_00_00_00", "block": 0 })));
    assert_eq!(world.state("ai-threads")["maps"][0]["block"], 3);
    edit(json!({ "kind": "Generate" })).unwrap();
    edit(json!({ "kind": "Slot", "row": 0, "of": "Five", "slot": 9 })).unwrap();
    edit(json!({ "kind": "Index", "row": 2, "index": 7 })).unwrap();
    let entries = world.rows("map/ai-threads/entries", json!({ "view": 0, "path": path }));
    assert_eq!(entries[0][..6], ["m01_00_00_00", "0", "4", "0", "0", "c1"]);
    assert_eq!(entries[2][..6], ["m01_00_00_00", "7", "2", "2", "2", ""]);
    edit(json!({ "kind": "AddMap", "map": "m09_00_00_00", "block": 1 })).unwrap();
    refusal(edit(json!({ "kind": "Generate" })));
    edit(json!({ "kind": "RemoveMap", "map": "m09_00_00_00" })).unwrap();
    edit(json!({ "kind": "ShareOut" })).unwrap();

    world.save("AiThreads");
    let written = Aith::from_bytes(&world.written("map/aithreadinfo/0030.aith.dcx")).unwrap().entries;
    let shares: Vec<_> = written.iter().map(|entry| (entry.index(), entry.block_index(), entry.slot5)).collect();
    assert_eq!(shares, [(0, 3, 0), (1, 3, 1), (7, 3, 2)]);

    // A new file that was never written goes, and unloading the editor closes all
    add("40").unwrap();
    world.call("map/list-files/revert", json!({ "kind": "AiThreads", "path": null })).unwrap();
    assert_eq!(world.rows("map/ai-threads/missions", missions).len(), rows.len() + 1);
    let count = |project: &Project| Ok(project.parts.get::<MapSession>()?.maps().len());
    assert_eq!(world.host.read_project(world.id, count).unwrap(), 1);
}
