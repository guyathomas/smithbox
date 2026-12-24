//! The views, their lists, the states as blocks, and what is done with them.

mod world;

use std::fs;
use std::path::Path;

use sb_contract::*;
use serde_json::{json, Value as Json};
use world::{files, World, SUB};

#[test]
fn bindings() {
    assert_bindings("ed-esd/ui", ed_esd::ui::register);
    assert_bindings("ed-esd/tools", ed_esd::tools::register);
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (path, data) in files() {
        let path = folder.join(path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

fn state(id: &str, world: &World) -> Json {
    world.block(id, "State")
}

#[test]
fn files_and_machines() {
    let world = World::new();
    let maps = ["m30_00_00_00.talkesdbnd", "m31_00_00_00.talkesdbnd", "m32_00_00_00.talkesdbnd"];
    // The others are those that the game has, which this folder hasn't
    let names = world.names("files");
    assert!(maps.iter().all(|map| names.iter().any(|name| name == map)) && names[0].starts_with("Talk"), "{names:?}");
    assert!(world.of_view("esd/view")["container"].is_null() && world.names("machines").is_empty());

    world.open(maps[0]);
    let names = world.names("files");
    let first = names.iter().position(|name| name == maps[0]).unwrap();
    assert_eq!(names[first..][..3], [maps[0], "t300000", "t300100"]);
    let panel = world.of_view("esd/view");
    assert_eq!((&panel["container"]["read"], &panel["file"]), (&json!(true), &Json::Null));
    assert_eq!(panel["container"]["deleteRefusal"].as_str().map(|text| text.contains("game")), Some(true));
    world.select_row("files", "t300100");
    assert_eq!(world.names("machines"), ["1", "x0"]);
    let cells = &world.rows("machines")[1]["cells"];
    assert_eq!((&cells[2], &cells[6], &cells[8]), (&json!("1"), &json!(SUB.to_string()), &json!("1")));
    // The one that the game starts comes first
    assert_eq!(world.of_view("esd/view")["machine"], "1");
    world.select_row("machines", "x0");
    assert_eq!(world.of_view("esd/view")["machine"], SUB.to_string());

    // A binder with one ESD shows it at once
    world.open(maps[1]);
    assert_eq!(world.of_view("esd/view")["file"]["name"], "t310000");
    world.select_row("files", maps[2]);
    assert!(world.run("esd/view/open-container", json!({ "view": 0 })).is_err());
    assert!(world.of_view("esd/view")["container"]["problem"].is_string());

    let search = json!({ "text": "t3001", "exact": false });
    world.call("esd/view/search", json!({ "view": 0, "list": "Files", "search": search }));
    assert_eq!(world.names("files")[1..], [maps[0], "t300100"]);
}

#[test]
fn states_as_blocks() {
    let world = World::at_talk();
    let states = world.states(false);
    let count = |key: &str| states[key].as_u64().unwrap();
    assert_eq!((count("stateCount"), count("called"), count("unreached")), (4, 0, 1));
    let looks = world.looks();
    assert_eq!(looks.iter().filter(|look| *look == "State").count(), 4);
    assert!(!world.states(true)["rows"].as_array().unwrap().is_empty());
    let search = json!({ "text": "SetEventFlag", "exact": false });
    world.call("esd/view/search", json!({ "view": 0, "list": "States", "search": search }));
    assert_eq!(world.states(false)["matches"].as_array().unwrap().len(), 1);
}

#[test]
fn going_to_what_is_called_and_back() {
    let world = World::at_talk();
    world.select(&world.block("1", "Command"));
    world.call("esd/view/go-machine", json!({ "view": 0, "machine": SUB.to_string() }));
    assert_eq!(world.of_view("esd/view")["machine"], SUB.to_string());
    let callers = world.of_view("esd/callers");
    assert_eq!((&callers["found"], &callers["isSub"]), (&json!(1), &json!(true)));
    world.of_view("esd/view/back");
    let panel = world.of_view("esd/view");
    assert_eq!((&panel["machine"], &panel["block"]["state"]), (&json!("1"), &json!("1")));
    world.call("esd/view/go-state", json!({ "view": 0, "state": "2" }));
    assert_eq!(world.of_view("esd/view")["block"]["state"], "2");
}

#[test]
fn details_of_everything() {
    let world = World::at_talk();
    let machine = world.of_view("esd/details");
    assert_eq!((&machine["kind"], &machine["stateCount"]), (&json!("Machine"), &json!(4)));
    assert_eq!(machine["catalog"], "DS3 Talk");

    let of_state = world.details(&state("0", &world));
    assert_eq!((&of_state["kind"], &of_state["reachedFrom"]), (&json!("State"), &json!(["2"])));
    assert!(of_state["deleteRefusal"].is_string() && of_state["branchRefusal"].is_string());

    let test = world.details(&world.block("0", "Condition"));
    assert_eq!((&test["kind"], &test["target"]), (&json!("Condition"), &json!("1")));
    assert_eq!(test["test"]["text"], "GetEventFlag(70) == 1");
    let values = test["test"]["values"].as_array().unwrap();
    let labels: Vec<_> = values.iter().map(|value| value["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["GetEventFlag › eventFlagId", "GetEventFlag(70) == …"]);
    let code: Vec<_> = test["test"]["code"].as_array().unwrap().iter().map(|line| line["op"].clone()).collect();
    assert_eq!(code, ["95", "85", "82", "41"]);

    let command = world.details(&world.block("2", "Command"));
    assert_eq!((&command["name"], &command["what"]["kind"]), (&json!("SetEventFlag"), &json!("Game")));
    let flag = &command["args"][0];
    assert_eq!((&flag["name"], &flag["value"]["text"]), (&json!("eventFlagId"), &json!("70")));
    assert_eq!(flag["canRemove"], false);
    assert!(flag["value"]["role"].is_string());
    let unknown = world.details(&world.block("5", "Command"));
    assert_eq!((&unknown["name"], &unknown["nextArg"]), (&json!("1:99"), &json!("")));

    let choices = world.of_view("esd/choices");
    assert_eq!(choices["states"].as_array().unwrap().len(), 4);
    assert_eq!(choices["machines"].as_array().unwrap().len(), 2);
    let catalog = world.of_view("esd/catalog");
    let known = |list: &str, name: &str| catalog[list].as_array().unwrap().iter().any(|call| call["name"] == name);
    assert!(known("commands", "SetEventFlag") && known("functions", "GetEventFlag"));
}

/// The text of the test of a condition.
fn test_of(world: &World, block: &Json) -> String {
    world.details(block)["test"]["text"].as_str().unwrap().to_owned()
}

#[test]
fn tests_are_edited() {
    let world = World::at_talk();
    let block = world.block("0", "Condition");
    let test = || test_of(&world, &block);
    world.edit(&block, json!({ "kind": "SetValue", "arg": null, "path": [0, 1], "text": "0x47" }));
    assert_eq!(test(), "GetEventFlag(71) == 1");
    let wrong = json!({ "kind": "SetValue", "arg": null, "path": [0, 1], "text": "4000000000" });
    assert!(world.try_edit(&block, wrong).is_err());
    world.edit(&block, json!({ "kind": "SetText", "arg": null, "text": "GetEventFlag(5) == 0" }));
    assert_eq!(test(), "GetEventFlag(5) == 0");
    let wrong = world.try_edit(&block, json!({ "kind": "SetText", "arg": null, "text": "GetEventFlag(" }));
    assert_eq!(wrong.unwrap_err().code, ErrorCode::Invalid);

    let put = |path: Json, expression: Json| {
        world.edit(&block, json!({ "kind": "PutExpression", "arg": null, "path": path, "expression": expression }));
    };
    put(Json::Null, json!({ "kind": "Function", "id": 15 }));
    assert_eq!(test(), "GetEventFlag(5) == 0 && GetEventFlag(0)");
    put(json!([1]), json!({ "kind": "CallStatus" }));
    assert_eq!(test(), "GetEventFlag(5) == 0 && CallStatus");
    world.undo();
    world.undo();
    assert_eq!(test(), "GetEventFlag(5) == 0");
    world.edit(&block, json!({ "kind": "SetNever" }));
    put(Json::Null, json!({ "kind": "Function", "id": 15 }));
    assert_eq!(test(), "GetEventFlag(0)");
    world.edit(&block, json!({ "kind": "SetTarget", "state": "2" }));
    assert_eq!(world.details(&block)["target"], "2");

    // What it would be is told without changing it
    let of = json!({ "view": 0, "block": block, "arg": null });
    let checked = world.call("esd/text", json!({ "of": of, "text": null }));
    assert_eq!((&checked["text"], &checked["isSame"]), (&json!("GetEventFlag(0)"), &json!(true)));
    let checked = world.call("esd/text", json!({ "of": of, "text": "1 +" }));
    assert!(checked["problem"].is_string() && checked["size"].is_null());
}

#[test]
fn states_are_added_and_deleted() {
    let world = World::at_talk();
    let selected = || world.of_view("esd/view")["block"].clone();
    let ids = || -> Vec<String> {
        let choices = world.of_view("esd/choices");
        choices["states"].as_array().unwrap().iter().map(|state| state["id"].as_str().unwrap().to_owned()).collect()
    };
    let refused = world.try_edit(&state("0", &world), json!({ "kind": "Delete" })).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Refused);
    assert!(world.try_edit(&state("1", &world), json!({ "kind": "Delete" })).is_err());
    world.edit(&state("5", &world), json!({ "kind": "Delete" }));
    assert_eq!((ids(), selected()), (["0", "1", "2"].map(String::from).to_vec(), Json::Null));
    world.undo();

    world.edit(&state("2", &world), json!({ "kind": "Duplicate" }));
    let new = selected()["state"].as_str().unwrap().to_owned();
    assert_eq!((ids().len(), world.blocks(&new, "Command").len()), (5, 2));
    world.undo();
    world.edit(&state("1", &world), json!({ "kind": "InsertStateAfter" }));
    let new = selected()["state"].as_str().unwrap().to_owned();
    assert_eq!(world.details(&world.block("1", "Condition"))["target"], *new);
    world.edit(&state(&new, &world), json!({ "kind": "RemoveStep" }));
    assert_eq!(ids().len(), 4);
    world.edit(&state("0", &world), json!({ "kind": "InsertCall", "machine": SUB.to_string() }));
    assert_eq!(ids().len(), 5);
    world.edit(&Json::Null, json!({ "kind": "AddState" }));
    assert_eq!(ids().len(), 6);
    world.edit(&Json::Null, json!({ "kind": "AddTransition" }));
    let added = world.of_view("esd/details");
    assert_eq!((&added["kind"], &added["test"]["text"]), (&json!("Condition"), &json!("0")));
}

#[test]
fn commands_are_added_moved_and_changed() {
    let world = World::at_talk();
    let names = |state: &str| -> Vec<String> {
        let blocks = world.blocks(state, "Command");
        blocks.iter().map(|block| world.details(block)["name"].as_str().unwrap().to_owned()).collect()
    };
    let known = json!({ "kind": "Known", "bank": 1, "id": 11 });
    world.edit(&state("0", &world), json!({ "kind": "AddCommand", "command": known, "place": "Entry" }));
    let added = world.of_view("esd/details");
    assert_eq!((&added["name"], added["args"].as_array().unwrap().len()), (&json!("SetEventFlag"), 2));
    let call = json!({ "kind": "Call", "machine": SUB.to_string(), "withArgs": true });
    world.edit(&Json::Null, json!({ "kind": "AddCommand", "command": call, "place": "Before" }));
    assert_eq!(world.of_view("esd/details")["what"], json!({ "kind": "Call", "machine": SUB.to_string() }));
    let back = json!({ "kind": "Return" });
    world.edit(&Json::Null, json!({ "kind": "AddCommand", "command": back, "place": "Behind" }));
    assert_eq!(names("0").len(), 3);
    assert_eq!(names("0")[2], "SetEventFlag");

    let last = world.blocks("0", "Command")[2].clone();
    world.edit(&last, json!({ "kind": "MoveUp" }));
    assert_eq!(names("0")[1], "SetEventFlag");
    world.edit(&last, json!({ "kind": "MoveTo", "to": state("5", &world) }));
    assert_eq!((names("0").len(), names("5").len()), (2, 2));
    assert_eq!(world.of_view("esd/view")["block"]["state"], "5");
    // An undo shows where it was changed
    world.select(&state("1", &world));
    world.undo();
    assert_eq!(names("0").len(), 3);

    // Flag and state of the flag stay whole numbers of the new command
    let talk = world.blocks("2", "Command")[0].clone();
    world.edit(&talk, json!({ "kind": "ChangeCommand", "bank": 1, "id": 1 }));
    let changed = world.details(&talk);
    let args: Vec<_> = changed["args"].as_array().unwrap().iter().map(|arg| arg["value"]["text"].clone()).collect();
    assert_eq!(
        (&changed["name"], args),
        (&json!("TalkToPlayer"), vec![json!("70"), json!("1"), json!("0"), json!("0")])
    );
    let unknown = world.blocks("5", "Command")[0].clone();
    world.edit(&unknown, json!({ "kind": "AddArgument" }));
    assert_eq!(world.details(&unknown)["args"][1]["canRemove"], true);
    world.edit(&unknown, json!({ "kind": "RemoveArgument", "arg": 1 }));
    assert_eq!(world.details(&unknown)["args"].as_array().unwrap().len(), 1);
    world.edit(&talk, json!({ "kind": "SetValue", "arg": 0, "path": [], "text": "12" }));
    assert_eq!(world.details(&talk)["args"][0]["value"]["text"], "12");
    world.edit(&talk, json!({ "kind": "Delete" }));
    assert_eq!(world.of_view("esd/view")["block"]["state"], "2");
}

#[test]
fn machines_are_added_and_deleted() {
    let world = World::at_talk();
    let edit = |edit: Json| world.try_call("esd/machine/edit", json!({ "view": 0, "edit": edit }));
    let shown = || world.of_view("esd/view")["machine"].as_str().unwrap().to_owned();
    edit(json!({ "kind": "New" })).unwrap();
    let new = shown();
    assert_eq!(world.names("machines"), ["1", "x0", "x1"]);
    edit(json!({ "kind": "Delete", "machine": new })).unwrap();
    assert_eq!((shown(), world.names("machines").len()), ("1".to_owned(), 2));
    edit(json!({ "kind": "Duplicate", "machine": SUB.to_string() })).unwrap();
    assert_ne!(shown(), "1");
    assert!(edit(json!({ "kind": "Delete", "machine": SUB.to_string() })).is_err());
}

#[test]
fn files_are_made_and_deleted() {
    let world = World::at_talk();
    let panel = || world.of_view("esd/view");
    let (file, container) = (panel()["file"]["file"].clone(), panel()["container"]["container"].clone());
    let name = |of: &Json, name: &str, first: Json| {
        world.run("esd/name/use", json!({ "view": 0, "of": of, "name": name, "first": first }))
    };
    let copy = json!({ "kind": "DuplicateFile", "file": file });
    let suggested = world.call("esd/name/suggest", json!({ "of": copy }));
    assert_eq!((&suggested["name"], &suggested["isTalk"]), (&json!("t300001"), &json!(true)));
    let check = |of: &Json, name: &str, first: Json| {
        world.call("esd/name/check", json!({ "of": of, "name": name, "first": first }))
    };
    assert!(check(&copy, "t300100", Json::Null)["refusal"].is_string());
    assert!(check(&copy, "t300001", Json::Null)["refusal"].is_null());
    name(&copy, "t300001", Json::Null).unwrap();
    assert_eq!(panel()["file"]["name"], "t300001");
    let new = panel()["file"]["file"].clone();
    name(&json!({ "kind": "RenameFile", "file": new }), "t300007", Json::Null).unwrap();
    assert_eq!(panel()["file"]["name"], "t300007");
    world.call("esd/file/delete", json!({ "view": 0, "file": new }));
    // Another one of the binder is shown then
    assert!(["t300000", "t300100"].contains(&panel()["file"]["name"].as_str().unwrap()));
    name(&json!({ "kind": "NewFile", "container": container }), "t300555", Json::Null).unwrap();
    assert_eq!((&panel()["file"]["name"], world.names("machines").len()), (&json!("t300555"), 1));

    let binder = json!({ "kind": "NewBinder", "container": container });
    let suggested = world.call("esd/name/suggest", json!({ "of": binder }));
    assert_eq!((&suggested["name"], &suggested["first"]), (&json!("m30_00_00_01"), &json!("t300001000")));
    assert!(check(&binder, "m30_00_00_01", json!("name"))["firstRefusal"].is_string());
    name(&binder, "m30_00_00_01", json!("t300001000")).unwrap();
    assert_eq!(panel()["container"]["name"], "m30_00_00_01.talkesdbnd");
    assert_eq!(panel()["file"]["name"], "t300001000");
    let made = panel()["container"]["container"].clone();
    world.run("esd/container/delete", json!({ "view": 0, "container": made })).unwrap();
    assert!(!world.names("files").contains(&"m30_00_00_01.talkesdbnd".to_owned()));
}

#[test]
fn values_are_searched_for() {
    let world = World::at_talk();
    let run = |value: &str, flags_only: bool, all_files: bool| {
        let args = json!({ "view": 0, "value": value, "flagsOnly": flags_only, "allFiles": all_files });
        world.run("esd/search/run", args)
    };
    assert!(run("flag", true, true).is_err());
    let state = run("70", true, true).unwrap();
    assert_eq!((&state["found"], &state["files"]), (&json!(7), &json!(world.binders())));
    let args = json!({ "view": 0, "run": state["run"] });
    let (_, rows) = world.list("esd/search", args.clone());
    let last = rows.last().unwrap()["cells"].clone();
    assert!(last[0].as_str().unwrap().starts_with("t310000 · "), "{last}");
    assert_eq!(rows[0]["cells"][1], "SetEventFlag · eventFlagId");
    world.click("esd/search", args, rows.len() - 1);
    assert_eq!(world.of_view("esd/view")["file"]["name"], "t310000");
    assert_eq!(run("71", true, false).unwrap()["found"], 1);

    // A link asks the page to search
    world.navigate(&["search", "71"]);
    assert_eq!(world.call("esd/search/take", Json::Null), "71");
    assert!(world.call("esd/search/asked", Json::Null).is_null());
}
