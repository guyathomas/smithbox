//! The pages of the Behavior Editor for Armored Core VI, by the commands that they use. The files are those of
//! `tests/bhv_backend`, about which C# says there what is in them.

mod common;

use common::*;
use sb_contract::*;
use sb_edit::Edit;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-havok/bhv_ui", ed_havok::bhv_ui::register);
}

fn case(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/bhv_backend/{name}.json"));
    let case: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    from_base64(case["Bytes"].as_str().unwrap())
}

/// Two characters. The second has a file that can't be read, and one that is no behavior.
fn armored_core() -> Files {
    let first = [
        (r"chr\c0000\basenormal.bhv", &*case("base_v12")),
        (r"chr\c0000\w001.bhv", &*case("weapon_v12")),
        (r"chr\c0000\w002.bhv", &*case("empty_v12")),
    ];
    let second = [
        (r"chr\c0200\w001.bhv", &*case("weapon_v10")),
        (r"chr\c0200\w999.bhv", b"nothing"),
        (r"chr\c0200\c0200.tae", b"nothing"),
    ];
    Files::from([
        ("game/chr/c0000.behbnd.dcx".to_owned(), binder(&first)),
        ("game/chr/c0200.behbnd.dcx".to_owned(), binder(&second)),
    ])
}

struct Page(World);

const NONE: Value = Value::Null;

impl Page {
    fn new() -> Self {
        let world = World::of(ProjectType::AC6, &armored_core());
        let editor = world.host.shared.editor("behavior").unwrap().clone();
        editor.load(&TaskContext::detached(&world.host, Some(world.id))).unwrap();
        Self(world)
    }

    /// With this file shown, whose binder is closed.
    fn showing(binder: &str, file: &str) -> Self {
        let page = Self::new();
        page.0.navigate("behavior", &["select", binder, file]).unwrap();
        page
    }

    fn ask(&self, command: &str, args: Value) -> Value {
        self.0.call(command, args).unwrap()
    }

    fn info(&self) -> Value {
        self.ask("bhv/info", NONE)
    }

    /// The cells of each row, with its depth and whether it is open and selected.
    fn rows(&self, source: &str, args: Value) -> Vec<String> {
        let line = |row: Value| {
            let cells: Vec<_> = row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap()).collect();
            let open = row["open"].as_bool().map_or("", |open| if open { "- " } else { "+ " });
            let mark = if row["selected"] == true { " <" } else { "" };
            let depth = "  ".repeat(row["depth"].as_u64().unwrap_or(0) as usize);
            format!("{depth}{open}{}{mark}", cells.join(" | ").trim_end_matches([' ', '|']))
        };
        self.0.rows(source, args).into_iter().map(line).collect()
    }

    fn id(&self, source: &str, args: Value, row: usize) -> u64 {
        self.0.rows(source, args)[row]["id"].as_u64().unwrap()
    }

    fn open(&self, source: &str, row: usize) {
        let row = self.id(source, json!({}), row);
        self.ask("bhv/open", json!({ "row": row, "open": true }));
    }

    fn click(&self, source: &str, args: Value, row: usize) {
        let id = self.id(source, args.clone(), row);
        let list = self.0.list(source, &args);
        self.ask(
            "list/select",
            json!({ "list": list["list"], "rows": { "kind": "One", "id": id }, "mode": "Replace" }),
        );
    }

    fn state(&self, index: usize) -> u64 {
        self.id("bhv/states", json!({}), index)
    }

    fn select_state(&self, index: usize) {
        self.ask("bhv/select", json!(self.state(index)));
    }

    fn target(&self) -> Value {
        json!({ "source": "bhv/object", "objects": [self.info()["target"]["object"]] })
    }

    fn properties(&self, closed: &[&str]) -> Vec<Value> {
        let answer = self.ask("props/rows", json!({ "target": self.target(), "open": closed }));
        answer["rows"].as_array().unwrap().clone()
    }

    fn property(&self, path: &str) -> Value {
        let rows = self.properties(&[]);
        let found = rows.iter().find(|row| row["path"] == path);
        found
            .unwrap_or_else(|| panic!("no {path} in {:?}", rows.iter().map(|row| &row["path"]).collect::<Vec<_>>()))
            .clone()
    }

    fn text(&self, path: &str) -> String {
        self.property(path)["cells"][0]["text"][0].as_str().unwrap().to_owned()
    }

    fn set(&self, path: &str, text: &str) -> Result<Value> {
        self.edit(json!({ "kind": "Set", "path": path, "text": [text] }))
    }

    fn edit(&self, edit: Value) -> Result<Value> {
        let history = json!({ "editor": "behavior", "view": 0 });
        self.0.call("props/edit", json!({ "target": self.target(), "history": history, "edit": edit }))
    }

    fn undo(&self) {
        let history = HistoryId { editor: "behavior", view: 0 };
        self.0.host.edit_project(self.0.id, |project| project.undo(history).map(drop)).unwrap();
    }

    fn run(&self, tool: &str, args: Value) -> (Vec<String>, u64) {
        let report: Value = self.0.task(tool, args).unwrap();
        let summary = report["summary"].as_array().unwrap().iter().map(|line| line.as_str().unwrap().to_owned());
        (summary.collect(), report["run"].as_u64().unwrap())
    }
}

#[test]
fn the_files() {
    let page = Page::new();
    let info = page.info();
    assert_eq!((&info["file"], &info["hasBinders"]), (&NONE, &json!(true)));
    let files = |args: Value| {
        let rows = page.rows("bhv/files", args);
        rows.iter().map(|row| row.split(" | ").take(2).collect::<Vec<_>>().join(" | ")).collect::<Vec<_>>()
    };
    assert_eq!(files(json!({})), ["+ c0000 | ", "+ c0200 | "]);
    page.open("bhv/files", 1);
    let second = ["- c0200 | ", "  w001.bhv | v10 weapon, 5 states", "  w999.bhv | "];
    assert_eq!(files(json!({}))[1..], second);
    let tips = page.rows("bhv/files", json!({}));
    assert!(tips[1].contains("1 .bhv files, 1 other entries"), "{tips:?}");
    assert!(tips[2].contains("Version 10: the file reads and saves exactly"), "{tips:?}");
    assert!(tips[3].contains("This file failed to read."), "{tips:?}");

    // A search opens the binders in which it finds something
    let found = files(json!({ "text": "w001" }));
    assert_eq!(found, ["- c0000 | ", "  w001.bhv | v12 weapon, 5 states", second[0], second[1]]);
    assert_eq!(files(json!({ "text": "w999" })), [second[0], second[2]]);
    assert_eq!(files(json!({ "text": "c0000" })), ["+ c0000 | "]);

    // A binder shows nothing, and stands for its file while it is closed
    page.click("bhv/files", json!({}), 1);
    page.click("bhv/files", json!({}), 3);
    assert_eq!(page.info()["file"], NONE);
    page.click("bhv/files", json!({}), 2);
    assert_eq!(page.info()["file"]["name"], "w001.bhv");
    assert_eq!(page.info()["file"]["binder"], "c0200");
    page.ask("bhv/files/open-all", json!(false));
    assert!(page.rows("bhv/files", json!({}))[1].ends_with("binder <"));
    page.ask("bhv/files/show", NONE);
    assert_eq!(files(json!({})).len(), 4);
    page.ask("bhv/files/open-all", json!(true));
    assert_eq!(files(json!({})).len(), 7);
}

#[test]
fn the_lists_of_a_file() {
    let page = Page::showing("c0000", "w001.bhv");
    let rows = |source: &str, args: Value| page.rows(source, args);
    let states = [
        "0 | 1 | 0 | [3] TAE 3001 | 3 | 0",
        "1 | 7 | -1 | [0] TAE 3002 | 2 | 1",
        "2 | 13 | 2 |  | 3 | 5",
        "3 | 4 | 1 | [3] TAE 3001 | 0 | 2",
        "4 | 10 | 6 | [2] TAE 3000 | 2 | 2",
    ];
    assert_eq!(rows("bhv/states", json!({})), states);
    for (text, found) in [("kind 1", &states[3..4]), ("13", &states[2..3]), ("3000", &states[4..])] {
        assert_eq!(rows("bhv/states", json!({ "text": text })), found, "{text}");
    }
    let animations = [
        "0 | 3002 | 3003, 3001 | 0.2 | 2",
        "1 | 3001 | 3003, 3001 | 0.2 | 4",
        "2 | 3000 | 3001, 3001, 3002 | 0.2 | 4",
        "3 | 3001 | 3003, 3001, 3003 | 0.2 | 3",
    ];
    assert_eq!(rows("bhv/animations", json!({})), animations);
    assert_eq!(rows("bhv/animations", json!({ "text": "3000" })), animations[2..3]);

    let structures = ["File header and preamble <", "+ Struct C (2, 0x14 bytes each)", "+ Struct D (2)"];
    assert_eq!(rows("bhv/structures", json!({})), structures);
    page.open("bhv/structures", 2);
    page.open("bhv/structures", 1);
    let all = rows("bhv/structures", json!({}));
    assert_eq!(all[2..], ["  C 0", "  C 1", "- Struct D (2)", "  D 0: Unk10 -4, 1 DA", "  D 1: Unk10 4, 2 DA"]);
    // A heading shows nothing
    page.click("bhv/structures", json!({}), 1);
    assert_eq!(page.info()["target"]["place"]["kind"], "File");
    page.click("bhv/structures", json!({}), 6);
    assert_eq!(page.info()["target"]["place"], json!({ "kind": "StructD", "index": 1 }));
}

#[test]
fn the_names_in_a_file() {
    let page = Page::showing("c0000", "basenormal.bhv");
    let row = page.rows("bhv/structures", json!({})).len() - 1;
    assert_eq!(page.rows("bhv/structures", json!({}))[row], "+ Strings (2)");
    page.open("bhv/structures", row);
    let all = page.rows("bhv/structures", json!({}));
    assert!(all.len() == row + 3 && all[row + 1].starts_with("  0: "), "{all:?}");
    page.click("bhv/structures", json!({}), row + 1);
    assert_eq!(page.info()["target"]["place"]["kind"], "File");
}

#[test]
fn the_transitions_of_a_state() {
    let page = Page::showing("c0000", "w001.bhv");
    let cells = |source: &str| {
        let rows = page.rows(source, json!({}));
        rows.iter().map(|row| row.split(" | ").next().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert!(cells("bhv/transitions").is_empty());
    page.select_state(2);
    let info = page.info();
    assert_eq!((&info["stateLabel"], &info["leaving"]), (&json!("[2] ID 13, kind 2"), &json!(3)));
    // The game tries the last one first
    let last = "+ #2 → [2] ID 13, kind 2, 1 conditions  matrix 100";
    let shown = cells("bhv/transitions");
    assert_eq!((shown.len(), &*shown[0]), (3, last));
    page.open("bhv/transitions", 0);
    assert_eq!(cells("bhv/transitions")[1], "  #0 type 43 (12 bytes)  SpEffect = 2000 (SpEffectParam row)");
    page.0.set(|settings| settings.behavior_editor.BehaviorEditor_Transitions_Game_Order = false);
    assert_eq!(cells("bhv/transitions")[2], last.replace('+', "-"));

    // The fourth cell is which one it is, the fifth how many there are, and then what it is in
    let rows = page.0.rows("bhv/transitions", json!({}));
    let numbers = |row: usize| (3..6).map(|cell| rows[row]["cells"][cell].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(numbers(2), ["2", "3", &page.state(2).to_string()]);
    assert_eq!(numbers(3), ["0", "1", &rows[2]["id"].to_string()]);

    page.click("bhv/transitions", json!({}), 3);
    let info = page.info();
    let place = json!({ "kind": "Condition", "state": 2, "transition": 2, "condition": 0 });
    assert_eq!((&info["target"]["place"], &info["target"]["parent"]), (&place, &rows[2]["id"]));
    assert_eq!(info["state"]["object"], page.state(2));

    let incoming = cells("bhv/incoming");
    assert_eq!(incoming.len(), 5);
    assert!(incoming[0].starts_with("[0] ID 1, kind 0  #"), "{incoming:?}");
    page.click("bhv/incoming", json!({}), 0);
    assert_eq!(page.info()["target"]["place"], json!({ "kind": "State", "state": 0 }));
    let first = page.0.rows("bhv/transitions", json!({}))[0].clone();
    page.ask("bhv/follow", first["id"].clone());
    assert_ne!(page.info()["state"]["index"], 0);
}

#[test]
fn the_properties() {
    let page = Page::showing("c0000", "w001.bhv");
    let labels = || {
        let line =
            |row: &Value| format!("{}={}", row["path"].as_str().unwrap(), row["cells"][0]["text"][0].as_str().unwrap());
        page.properties(&[]).iter().map(line).collect::<Vec<_>>()
    };
    let decorations = |path: &str| page.property(path)["decorations"].clone();
    let file = labels();
    assert_eq!(
        file[2..7],
        [
            "info/Version=12",
            "info/Kind=weapon",
            "info/Counts=5 states, 10 transitions, 16 conditions, 4 animations",
            "info/Struct_C_Size=0x14",
            "value/FileUnk02=3",
        ]
    );
    assert_eq!(page.property("Preamble")["label"], "Preamble (64 bytes)");
    assert_eq!(decorations("Preamble/0x02")[1]["command"], "behavior/select/c0000/w001.bhv/1");
    // Closed, only the group itself
    assert_eq!(page.properties(&["Preamble"]).last().unwrap()["path"], "Preamble");
    // The length of the preamble is fixed, and what the page shows of it is all in it
    let hex = page.property("Preamble/hex")["widget"]["data"].clone();
    assert_eq!((hex["bytes"].as_str().unwrap().len(), &hex["fields"][1]["offset"]), (128, &json!(2)));
    page.0.set(|settings| settings.behavior_editor.BehaviorEditor_Properties_Show_Hex = false);
    assert!(!labels().iter().any(|row| row.contains("hex")));

    page.select_state(2);
    assert_eq!(
        labels()[..5],
        [
            "info/Index=2",
            "value/StateId=13",
            "value/StateKind=2",
            "info/Transitions=3 out, 5 in",
            "info/Preamble_Refs=1",
        ]
    );
    assert_eq!(decorations("StateBody/0x00")[1], json!({ "kind": "Hint", "text": "none" }));
    let link = decorations("StateBody/0x52")[1].clone();
    assert_eq!(
        (&link["text"], &link["command"]),
        (&json!("[3] TAE 3001"), &json!("behavior/select/c0000/w001.bhv/animation/3"))
    );
    // As a click on it does
    page.0.navigate("behavior", &["select", "c0000", "w001.bhv", "animation", "3"]).unwrap();
    assert_eq!(page.info()["target"]["place"], json!({ "kind": "Animation", "animation": 3 }));
    // The state stays, for the transitions
    assert_eq!(page.info()["state"]["index"], 2);
    assert_eq!(labels()[..3], ["info/Index=3", "info/Used_By=3", "Animation="]);
    assert_eq!(decorations("Animation/0x00")[1]["command"], "tae/select/c0000/3001");

    page.click("bhv/transitions", json!({}), 0);
    assert_eq!(page.text("value/TransitionTarget"), "2");
    assert_eq!(decorations("value/TransitionTarget")[0]["text"], "[2] ID 13, kind 2");
    assert_eq!(
        decorations("TransitionParams/0x04")[1]["command"],
        "param/select/-1/BehaviorChangeStateMatrixParam/100"
    );
    assert_eq!(page.text("TransitionParams/0x08"), "0.25");
    page.open("bhv/transitions", 0);
    page.click("bhv/transitions", json!({}), 1);
    assert_eq!(page.text("ConditionData/length"), "12");
    page.open("bhv/structures", 2);
    page.click("bhv/structures", json!({}), 4);
    assert_eq!(labels(), ["info/Index=1", "value/StructDUnk10=4", "info/Struct_DA_Count=2", "DA/0=", "DA/1="]);
}

#[test]
fn values_are_edited() {
    let page = Page::showing("c0000", "w001.bhv");
    page.select_state(2);
    page.set("value/StateId", "20").unwrap();
    assert_eq!(page.text("value/StateId"), "20");
    assert_eq!(page.info()["file"]["isUnsaved"], true);
    page.undo();
    assert_eq!(page.text("value/StateId"), "13");
    let refused = |path: &str, text: &str| page.set(path, text).unwrap_err().message;
    assert!(refused("value/StateId", "7").contains("another state already has ID 7"));
    assert!(refused("StateBody/0x00", "4").contains("4 is outside -1 to 3"));
    assert!(refused("StateBody/0x01", "4").contains("StateBody/0x01"));
    page.set("StateBody/0x00", "1").unwrap();
    assert_eq!(page.rows("bhv/states", json!({}))[2], "2 | 13 | 2 | [1] TAE 3001 | 3 | 5 <");
    // A drag stops at the last record
    page.edit(json!({ "kind": "Step", "path": "StateBody/0x00", "part": 0, "steps": 50 })).unwrap();
    assert_eq!(page.text("StateBody/0x00"), "3");

    page.set("StateData/length", "8").unwrap();
    assert_eq!(page.property("StateData")["label"], "Data (8 bytes)");
    assert!(refused("StateData/length", "5000").contains("5000 is outside 0 to 4096"));
    assert!(refused("StateData/length", "-1").contains("-1 is outside 0 to 4096"));

    page.click("bhv/transitions", json!({}), 0);
    page.set("TransitionParams/0x08", "0.5").unwrap();
    assert_eq!(page.text("TransitionParams/0x08"), "0.5");
    page.set("value/TransitionTarget", "0").unwrap();
    assert_eq!(page.info()["target"]["place"]["transition"], 2);
    assert!(refused("value/TransitionTarget", "-1").contains("-1 is outside 0 to 4"));
}

#[test]
fn bytes_are_edited() {
    let page = Page::showing("c0000", "w001.bhv");
    page.click("bhv/animations", json!({}), 1);
    let at =
        |offset: usize| json!({ "object": page.info()["target"]["object"], "record": "Animation", "offset": offset });
    let values = |offset: usize| {
        let values = page.ask("bhv/hex", at(offset));
        let texts = values.as_array().unwrap().iter().map(|value| value["text"].as_str().unwrap().to_owned());
        texts.collect::<Vec<_>>()
    };
    assert_eq!(values(0)[..4], ["185", "-71", "3001", "3001"]);
    assert!(values(0)[5].starts_with("B9 0B 00 00 ") && values(0)[5].len() == 47);
    // What would go past the end is left out
    assert_eq!(values(95).len(), 3);
    let set = |offset: usize, kind: &str, text: &str| {
        page.0.call::<Value>("bhv/hex/set", json!({ "at": at(offset), "kind": kind, "text": text }))
    };
    set(0, "S32", "3003").unwrap();
    assert_eq!(page.rows("bhv/animations", json!({}))[1], "1 | 3003 | 3003, 3001 | 0.2 | 4 <");
    set(0x20, "F32", "0.5").unwrap();
    assert_eq!(values(0x20)[4], "0.5");
    set(0, "Bytes", "b80b").unwrap();
    assert_eq!(values(0)[3], "3000");
    // What comes after the end is dropped
    set(95, "Bytes", "01 02 03").unwrap();
    assert_eq!(values(95), ["1", "1", "01"]);
    assert!(set(0, "Bytes", "0a1").unwrap_err().message.contains("is not a whole number of hex bytes"));
    assert!(set(0, "U8", "256").is_err() && set(95, "S16", "1").is_err());
    page.undo();
    assert_eq!(values(95)[0], "0");
}

#[test]
fn objects_are_added_and_deleted() {
    let page = Page::showing("c0000", "w001.bhv");
    let edit = |edit: Value| page.ask("bhv/edit", edit);
    let doc = page.info()["file"]["doc"].clone();
    edit(json!({ "kind": "AddState", "file": doc }));
    let info = page.info();
    assert_eq!((&info["target"]["index"], &info["target"]["count"]), (&json!(5), &json!(6)));
    edit(json!({ "kind": "AddTransition", "state": info["target"]["object"], "target": page.state(1) }));
    let transition = page.info()["target"]["object"].clone();
    edit(json!({ "kind": "AddCondition", "transition": transition }));
    assert_eq!(
        page.info()["target"]["place"],
        json!({ "kind": "Condition", "state": 5, "transition": 0, "condition": 0 })
    );
    edit(json!({ "kind": "Duplicate", "object": transition }));
    let copy = page.info()["target"]["object"].clone();
    assert_eq!(page.info()["target"]["index"], 1);
    edit(json!({ "kind": "Move", "object": copy, "by": -1 }));
    assert_eq!(page.info()["target"]["index"], 0);
    // Nobody is asked about a transition
    assert_eq!(page.ask("bhv/delete/question", copy.clone()), NONE);
    edit(json!({ "kind": "Delete", "object": copy }));
    assert_eq!(page.info()["leaving"], 1);

    let question = page.ask("bhv/delete/question", json!(page.state(1)));
    assert_eq!((&question["transitions"], &question["isWarning"]), (&json!(2), &json!(true)));
    assert!(question["message"].as_str().unwrap().starts_with("Delete [1] ID 7, kind -1?"));
    edit(json!({ "kind": "Delete", "object": page.state(1) }));
    assert_eq!(page.rows("bhv/states", json!({})).len(), 5);
    edit(json!({ "kind": "AddAnimation", "file": doc }));
    assert_eq!(page.rows("bhv/animations", json!({}))[4], "4 |  |  | 0 | 0 <");
}

#[test]
fn search_and_used_by() {
    let page = Page::showing("c0000", "w001.bhv");
    let results = |tool: &str, run: u64| page.rows("bhv/results", json!({ "tool": tool, "run": run }));
    let fields = page.ask("bhv/search/fields", NONE);
    let labels: Vec<_> = fields.as_array().unwrap().iter().map(|field| field["label"].as_str().unwrap()).collect();
    assert_eq!(labels[..3], ["Weapon number", "State", "Animation"]);
    let time = fields.as_array().unwrap().iter().find(|field| field["label"] == "Time").unwrap();
    assert_eq!(time["isFloat"], true);

    let search = |scope: &str, what: &str, field: Value, text: &str| {
        let (summary, run) =
            page.run("bhv/search", json!({ "scope": scope, "searchFor": what, "field": field, "text": text }));
        (summary, results("Search", run))
    };
    let (summary, found) = search("File", "StateId", NONE, "13");
    assert_eq!(
        (summary, found),
        (vec!["1 matches in 1 files.".to_owned()], vec!["c0000/w001.bhv |  | [2] ID 13, kind 2".to_owned()])
    );
    let (summary, _) = search("Binder", "StateKind", NONE, "2");
    assert!(summary[0].ends_with(" matches in 3 files."), "{summary:?}");
    let (_, found) = search("File", "ConditionType", NONE, "43");
    assert_eq!(found, ["c0000/w001.bhv |  | [2] ID 13, kind 2  ·  transition #2  ·  condition 0"]);
    let (_, found) = search("File", "Field", time["key"].clone(), "0.25");
    assert_eq!(
        found,
        [
            "c0000/w001.bhv | 0x08 | [0] ID 1, kind 0  ·  transition #2",
            "c0000/w001.bhv | 0x08 | [2] ID 13, kind 2  ·  transition #2",
        ]
    );
    let (_, found) = search("File", "Bytes", NONE, "d0 07 00 00");
    assert_eq!(
        found,
        ["c0000/w001.bhv | 0x04 | [2] ID 13, kind 2  ·  transition #2  ·  condition 0  ·  condition data"]
    );
    let wrong = json!({ "scope": "File", "searchFor": "Bytes", "field": null, "text": "d" });
    assert!(page.0.task::<Value>("bhv/search", wrong).is_err());
    assert_eq!(search("Modified", "StateId", NONE, "1").0, ["0 matches in 0 files."]);

    // A click shows what was found, and with that what it names
    let (_, run) = page.run("bhv/search", json!({ "scope": "All", "searchFor": "ConditionType", "text": "43" }));
    let args = json!({ "tool": "Search", "run": run });
    let row = results("Search", run).iter().position(|row| row.starts_with("c0000/w001")).unwrap();
    page.click("bhv/results", args, row);
    assert_eq!(page.info()["target"]["place"]["kind"], "Condition");
    let reference = page.ask("bhv/used-by/selected", NONE);
    assert_eq!(reference, json!({ "kind": "SpEffectParam", "id": 2000 }));
    let (summary, run) = page.run("bhv/used-by", json!({ "scope": "File", "reference": reference }));
    assert_eq!(summary, ["SpEffectParam row 2000: 1 uses in 1 of 1 files."]);
    assert_eq!(
        results("UsedBy", run),
        ["c0000/w001.bhv | 0x04 | [2] ID 13, kind 2  ·  transition #2  ·  condition 0  ·  SpEffect"]
    );
    page.click("bhv/animations", json!({}), 0);
    assert_eq!(page.ask("bhv/used-by/selected", NONE), json!({ "kind": "TaeAnimation", "id": 3002 }));
    page.select_state(0);
    assert_eq!(page.ask("bhv/used-by/selected", NONE), NONE);
    assert_eq!(page.ask("bhv/report", json!("UsedBy"))["run"], run);
    assert_eq!(page.ask("bhv/report", json!("Problems")), NONE);
    // An older run has no results any more
    assert!(results("UsedBy", run - 1).is_empty());
}

#[test]
fn problems() {
    let page = Page::showing("c0000", "w001.bhv");
    page.select_state(2);
    page.ask("bhv/edit", json!({ "kind": "AddTransition", "state": page.state(2), "target": null }));
    let (summary, run) = page.run("bhv/check", json!({ "scope": "File", "withTae": true }));
    assert!(summary[0].starts_with("1 files checked: 0 errors, 0 warnings, "), "{summary:?}");
    // There are no params, and no animations either
    assert!(summary[1].starts_with("Param rows not checked"), "{summary:?}");
    assert!(summary[2].ends_with(": c0000"), "{summary:?}");
    let results = |notes: bool| page.rows("bhv/results", json!({ "tool": "Problems", "run": run, "notes": notes }));
    assert!(results(false).is_empty());
    let all = results(true);
    let own = "c0000/w001.bhv | Note | [2] ID 13, kind 2  ·  transition #3:  leads to the state itself, which the game skips | Note";
    assert!(all.iter().any(|row| row == own), "{all:#?}");
    let without = Page::new().0.task::<Value>("bhv/check", json!({ "scope": "Binder", "withTae": false }));
    assert_eq!(without.unwrap_err().message, "Select a .bhv file in the Files window first.");
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project_ac6");
    for (name, data) in armored_core() {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

#[test]
fn the_states_as_a_graph() {
    let page = Page::new();
    let graph = |steps: Value| page.ask("bhv/graph", json!({ "steps": steps }));
    assert!(graph(NONE).is_null());
    page.0.navigate("behavior", &["select", "c0000", "w001.bhv"]).unwrap();

    // A small file is shown whole
    let shown = graph(NONE);
    assert_eq!((&shown["steps"], &shown["count"], &shown["selected"]), (&json!(0), &json!(5), &NONE));
    assert_eq!(shown["states"].as_array().unwrap().len(), 5);
    page.select_state(2);
    let shown = graph(json!(1));
    assert_eq!(shown["selected"], 2);
    let state = |index: usize| {
        let states = graph(json!(0))["states"].as_array().unwrap().clone();
        states.into_iter().find(|state| state["index"] == index).unwrap()
    };
    let transitions = state(2)["transitions"].as_array().unwrap().clone();
    assert_eq!(transitions.len(), 3);
    // The one that the game tries first
    assert_eq!((&transitions[0]["index"], &transitions[0]["target"]), (&json!(2), &json!(2)));

    let transition = &transitions[0]["object"];
    let to = |target: i32| json!({ "kind": "Retarget", "transition": transition, "target": target });
    page.0.call::<Value>("bhv/edit", to(0)).unwrap();
    assert_eq!(state(2)["transitions"][0]["target"], 0);
    page.undo();
    assert_eq!(state(2)["transitions"], json!(transitions));
}
