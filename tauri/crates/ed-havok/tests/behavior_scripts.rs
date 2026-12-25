//! The scripts that go with a behavior, as the page uses them.

mod common;

use std::path::Path;

use common::page::Page;
use common::{elden_ring, from_base64};
use ed_havok::bank::HavokEditor;
use ed_havok::scripts;
use sb_contract::*;
use serde_json::{json, Value};

const SCRIPT: &str =
    "-- The steps\nfunction Update()\n  hkbFireEvent(\"W_Move\")\n  hkbFireEvent(\"W_Nowhere\")\nend\n\
    function Stop() hkbFireEvent(\"W_Idle\") hkbFireEvent('W_Move') end\n";
const OWN: &str = "/action/script/c2010.hks";

fn files() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scripts/files.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// A behavior of `c2010` with scripts, of which the fixture's are `c2010_<name>.hks`. Those are the project's: the game has no such.
fn page(names: &[&str]) -> Page {
    let mut files = elden_ring();
    for (name, text) in [("c0000", "x = 1"), ("c9997", "function Shared() end"), ("c2010", SCRIPT), ("c20100", "")] {
        files.insert(format!("game/action/script/{name}.hks"), text.as_bytes().to_vec());
    }
    for file in self::files() {
        let name = file["Name"].as_str().unwrap();
        if names.contains(&name) {
            files
                .insert(format!("project/action/script/c2010_{name}.hks"), from_base64(file["Data"].as_str().unwrap()));
        }
    }
    Page::with(&files)
}

impl Page {
    fn scripts(&self) -> Value {
        self.0.call("behavior/scripts", json!({ "view": 0 })).unwrap()
    }

    fn load(&self, again: bool) {
        self.0.task::<()>("behavior/scripts/load", json!({ "view": 0, "again": again })).unwrap();
    }

    fn id(&self, name: &str) -> Value {
        let scripts = self.scripts();
        let found = scripts["scripts"].as_array().unwrap().iter().find(|script| script["name"] == name);
        found.unwrap_or_else(|| panic!("no {name} in {scripts}"))["script"].clone()
    }

    fn script(&self, name: &str) -> Value {
        self.0.call("behavior/script", json!({ "view": 0, "script": self.id(name) })).unwrap()
    }

    fn apply(&self, name: &str, text: &str, revision: u32, follows: bool) -> Result<Value> {
        let args =
            json!({ "view": 0, "script": self.id(name), "text": text, "revision": revision, "follows": follows });
        self.0.call("behavior/script/apply", args)
    }

    fn save(&self, scope: SaveScope) -> Result<SaveReport> {
        HavokEditor::Behavior.save(&TaskContext::detached(&self.0.host, Some(self.0.id)), scope)
    }

    fn unsaved(&self) -> Vec<String> {
        let names =
            |project: &Project| Ok(HavokEditor::Behavior.unsaved(project).into_iter().map(|file| file.name).collect());
        self.0.host.read_project(self.0.id, names).unwrap()
    }

    fn show(&self, path: &str, line: Option<u32>, from: Option<u32>) {
        let args = json!({ "view": 0, "path": path, "line": line, "from": from });
        self.0.call::<()>("behavior/script/show", args).unwrap();
    }

    fn events(&self) -> Value {
        self.0.call("behavior/scripts/events", json!({ "view": 0 })).unwrap()
    }
}

fn names(scripts: &Value) -> Vec<&str> {
    scripts["scripts"].as_array().unwrap().iter().map(|script| script["name"].as_str().unwrap()).collect()
}

#[test]
fn the_bindings_are_up_to_date() {
    assert_bindings("ed-havok/scripts", scripts::register);
}

#[test]
fn a_behavior_has_the_scripts_with_its_names() {
    let page = page(&["text", "damaged"]);
    let before = page.scripts();
    assert_eq!(names(&before), ["c2010.hks", "c9997.hks", "c2010_damaged.hks", "c2010_text.hks"]);
    assert!(before["unread"].is_number());
    assert_eq!(before["scripts"][0]["script"], Value::Null);
    assert_eq!(page.events()["isRead"], false);
    page.load(false);
    let now = page.scripts();
    assert_eq!((&now["unread"], &now["shown"], &now["canGoBack"]), (&Value::Null, &json!(0), &json!(false)));
    assert!(now["scripts"][2]["error"].is_string());
    let script = page.script("c2010.hks");
    assert_eq!(script["text"], SCRIPT);
    assert_eq!(script["functions"], json!([{ "name": "Update", "line": 1 }, { "name": "Stop", "line": 5 }]));
    assert_eq!(
        (&script["isText"], &script["fromProject"], &script["revision"]),
        (&json!(true), &json!(false), &json!(0))
    );

    // Another file of the same binder has others
    page.0.navigate("behavior", &["select", "c0000", "c0000.hkx"]).unwrap();
    page.0.follow("behavior").unwrap();
    assert_eq!(names(&page.scripts()), ["c0000.hks", "c0000_talk.hks"]);
}

#[test]
fn files_are_read_and_saved_as_in_the_other_program() {
    let page = page(&["text", "text_kept", "dcx", "unencodable", "update", "calls", "damaged"]);
    page.load(false);
    let view = SaveScope::Current { view: 0 };
    for file in files().iter().filter(|file| file["Name"] != "strings") {
        let name = file["Name"].as_str().unwrap();
        let script = format!("c2010_{name}.hks");
        if !file["Error"].is_null() {
            assert_eq!(page.id(&script), Value::Null, "{name}");
            continue;
        }
        let read = page.script(&script);
        assert_eq!(read["text"], file["Text"], "{name}");
        assert_eq!((&read["isText"], &read["isAnnotated"]), (&file["IsText"], &file["IsAnnotated"]), "{name}");
        let Some(edited) = file["Edited"].as_str() else { continue };
        page.apply(&script, edited, 0, false).unwrap();
        assert_eq!(page.unsaved(), [script.as_str()]);
        let saved = page.save(view);
        let path = page.0.folder.join("project/action/script").join(&script);
        if file["Problem"].is_null() {
            assert_eq!(saved.unwrap().failed.len(), 0, "{name}");
            let data = std::fs::read(path).unwrap();
            let is_compressed = sb_containers::is_dcx(&data);
            assert_eq!(is_compressed, name == "dcx");
            let data = if is_compressed { sb_containers::decompress(&data).unwrap().0 } else { data };
            assert_eq!(data, from_base64(file["Saved"].as_str().unwrap()), "{name}");
            assert!(page.unsaved().is_empty());
        } else {
            let problem = file["Problem"].as_str().unwrap().replace("unencodable.hks", &script);
            let error = saved.unwrap().failed.remove(0).error.message;
            assert!(error.contains(&problem), "{error}");
            assert_eq!(std::fs::read(path).unwrap(), from_base64(file["Data"].as_str().unwrap()));
            page.undo();
            assert!(page.unsaved().is_empty());
        }
    }
}

#[test]
fn an_edit_is_a_step() {
    let page = page(&[]);
    page.load(false);
    let done = page.apply("c2010.hks", "a = 1", 0, false).unwrap();
    assert_eq!(done, json!({ "isChanged": true, "revision": 1 }));
    // Typed over what was applied just before, and over what is no longer there
    assert_eq!(page.apply("c2010.hks", "a = 2", 0, true).unwrap()["revision"], 2);
    assert_eq!(page.apply("c2010.hks", "a = 3", 0, false).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(page.apply("c2010.hks", "a = 2", 2, false).unwrap()["isChanged"], false);
    assert_eq!(page.scripts()["scripts"][0]["isUnsaved"], true);

    page.show("/action/script/c9997.hks", None, None);
    assert_eq!(page.scripts()["shown"], 1);
    // It shows what it changed
    page.undo();
    assert_eq!((&page.script("c2010.hks")["text"], &page.scripts()["shown"]), (&json!("a = 1"), &json!(0)));

    let of = json!({ "view": 0, "script": page.id("c2010.hks") });
    page.0.call::<()>("behavior/script/revert", of.clone()).unwrap();
    assert_eq!(page.script("c2010.hks")["text"], SCRIPT);
    page.undo();
    page.undo();
    assert!(page.unsaved().is_empty());

    // What was edited stays when the scripts are read again
    page.apply("c9997.hks", "b = 1", 0, false).unwrap();
    std::fs::write(page.0.folder.join("game/action/script/c2010.hks"), "act(\"特殊効果IDを取得\")").unwrap();
    page.load(true);
    assert_eq!(page.script("c9997.hks")["text"], "b = 1");
    assert_ne!(page.script("c2010.hks")["text"], SCRIPT);
}

#[test]
fn japanese_names_are_replaced() {
    let page = page(&[]);
    page.load(false);
    page.apply("c2010.hks", "env(\"特殊効果IDを取得\", 1)", 0, false).unwrap();
    assert_eq!(page.script("c2010.hks")["officialNames"], 1);
    let of = json!({ "view": 0, "script": page.id("c2010.hks") });
    assert_eq!(page.0.call::<usize>("behavior/script/name-official", of).unwrap(), 1);
    let script = page.script("c2010.hks");
    assert!(script["text"].as_str().unwrap().ends_with("env(HasSpEffect, 1)"), "{script}");
    assert_eq!(script["officialNames"], 0);
}

#[test]
fn a_view_goes_to_lines_and_back() {
    let page = page(&[]);
    page.load(false);
    page.show("/action/script/c9997.hks", Some(0), Some(4));
    page.0.navigate("behavior", &["script", "c2010.hks", "2"]).unwrap();
    let info = page.scripts();
    assert_eq!((&info["shown"], &info["jump"]["line"], &info["canGoBack"]), (&json!(0), &json!(1), &json!(true)));
    page.0.call::<()>("behavior/script/back", json!({ "view": 0 })).unwrap();
    assert_eq!((page.scripts()["shown"].clone(), page.scripts()["jump"]["line"].clone()), (json!(1), json!(0)));
    page.0.call::<()>("behavior/script/back", json!({ "view": 0 })).unwrap();
    let info = page.scripts();
    assert_eq!((&info["shown"], &info["jump"]["line"], &info["canGoBack"]), (&json!(0), &json!(4), &json!(false)));
    assert_eq!(page.0.navigate("behavior", &["script", "c0000.hks", "2"]).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(page.0.navigate("behavior", &["script", "c2010.hks", "0"]).unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn the_events_know_the_scripts_that_name_them() {
    let page = page(&[]);
    assert_eq!(page.events()["scripts"], "c2010.hks, c9997.hks");
    page.load(false);
    page.pick("Events", "3", "Replace");
    let events = page.events();
    assert_eq!((&events["missing"], &events["missingCount"]), (&json!(["W_Nowhere"]), &json!(1)));
    assert_eq!(events["naming"], "c2010.hks");
    let mention = |line, function, text| json!({ "path": OWN, "name": "c2010.hks", "line": line, "function": function, "text": text });
    let mentions = [
        mention(2, "Update", "hkbFireEvent(\"W_Move\")"),
        mention(5, "Stop", "function Stop() hkbFireEvent(\"W_Idle\") hkbFireEvent('W_Move') end"),
    ];
    assert_eq!((&events["mentions"], &events["hasMore"]), (&json!(mentions), &json!(false)));
    let name = &page.properties(&[])[0];
    assert!(name["help"].as_str().unwrap().contains("c2010.hks name this event"), "{name}");
    let named = page.cells("Events", json!({ "events": "NamedByScript" }), 1);
    assert_eq!(named, ["W_Idle", "W_Move"]);
    assert!(!page.cells("Events", json!({ "events": "NotNamedByScript" }), 1).contains(&named[0]));
    assert_eq!(page.cells("Events", json!({ "events": "NamedByScript" }), 4), ["1", "1"]);
}

#[test]
fn an_event_that_a_script_names_warns_before_it_goes() {
    let page = page(&[]);
    page.load(false);
    page.pick("Events", "3", "Replace");
    let form = json!({ "kind": "DeleteEvents", "events": page.selected()["picked"] });
    let shown = page.0.call::<Value>("behavior/form", json!({ "view": 0, "form": form, "values": {} })).unwrap();
    assert!(shown.to_string().contains("c2010.hks"), "{shown}");
}

#[test]
fn words_are_suggested_and_explained() {
    let page = page(&[]);
    page.load(false);
    let of = json!({ "view": 0, "script": page.id("c2010.hks") });
    let found: Vec<Value> = page.0.call("behavior/script/suggest", of).unwrap();
    let find = |kind: &str, name: &str| found.iter().find(|one| one["kind"] == kind && one["name"] == name).unwrap();
    assert_eq!(find("Function", "Shared")["detail"], "Function in c9997.hks, line 1");
    assert_eq!(find("Event", "W_Move")["detail"], "Event 3 of this behavior");
    assert_eq!(find("Engine", "hkbFireEvent")["insert"], Value::Null);
    assert!(found.iter().any(|one| one["kind"] == "Variable"));
    // As the other program has them, which looked at a script that defines one
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scripts/suggestions.json");
    let games: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let wanted =
        games[0]["All"].as_array().unwrap().iter().filter(|one| one[1] == "Constant" && one[0] != "GetSpEffectID");
    let own = found
        .iter()
        .filter(|one| one["kind"] == "Env" || one["kind"] == "Act")
        .filter(|one| one["name"] != "GetSpEffectID");
    let own: Vec<_> = own.map(|one| json!([one["name"], "Constant", one["detail"], one["insert"]])).collect();
    assert_eq!(own, wanted.cloned().collect::<Vec<_>>());

    let player = "function SetTurnSpeed(speed)\nend\nTable = {}\nTable.Method = function(self) end";
    page.apply("c2010.hks", player, 0, false).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scripts/hovers.json");
    let games: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for word in games[0]["Words"].as_array().unwrap() {
        let args = json!({ "view": 0, "before": word["Before"], "word": word["Word"], "isString": word["IsString"] });
        let hover: Value = page.0.call("behavior/script/hover", args).unwrap();
        // Those of the fixture's script are on other lines there
        if matches!(word["Word"].as_str().unwrap(), "SetTurnSpeed" | "Update" | "Table.Method") {
            continue;
        }
        let wanted = &word["Hover"];
        assert_eq!(hover.is_null(), wanted.is_null(), "{word} {hover}");
        if hover.is_null() {
            continue;
        }
        let params: Vec<_> = hover["params"].as_array().unwrap().iter().map(|param| param["name"].clone()).collect();
        let found = json!({ "Signature": hover["signature"], "Description": hover["description"], "Params": params,
            "Returns": hover["returns"], "Notes": hover["notes"] });
        assert_eq!(found, *wanted, "{word}");
    }
}

#[test]
fn a_check_loads_the_other_scripts_too() {
    let page = page(&[]);
    page.load(false);
    let of = json!({ "view": 0, "script": page.id("c2010.hks") });
    let result: Value = page.0.task("behavior/script/check", of.clone()).unwrap();
    assert_eq!((&result["problems"], &result["functions"], &result["revision"]), (&json!([]), &json!(2), &json!(0)));
    page.apply("c2010.hks", "Shared()\nMissing()", 0, false).unwrap();
    let result: Value = page.0.task("behavior/script/check", of).unwrap();
    assert_eq!((&result["problems"][0]["line"], &result["revision"]), (&json!(2), &json!(1)), "{result}");
}
