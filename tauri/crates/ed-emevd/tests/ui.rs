//! The views, their lists, the script as blocks and what is done with the selected lines.

mod world;

use std::fs;
use std::path::Path;

use ed_emevd::emevd_core::EmevdEditor;
use sb_contract::*;
use serde_json::{json, Value as Json};
use world::{files, World};

const EVENT: &str = "10002000";

fn texts(list: &Json, key: &str) -> Vec<String> {
    list.as_array().unwrap().iter().map(|one| one[key].as_str().unwrap_or("-").to_owned()).collect()
}

#[test]
fn bindings() {
    assert_bindings("ed-emevd/ui", ed_emevd::ui::register);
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

#[test]
fn files_and_their_events() {
    let world = World::new();
    assert_eq!(world.names("files")[..4], ["common", "common_func", "m10_00_00_00", "m20_00_00_00"]);
    let counts: Vec<_> = world.rows("files").iter().take(4).map(|row| row["cells"][2].clone()).collect();
    assert_eq!(counts, ["1 events", "1 events", "", ""]);
    assert!(world.names("events").is_empty() && world.of_view("emevd/view")["file"].is_null());

    let file = world.row("files", "m10_00_00_00");
    world.call("emevd/view/select-file", json!({ "view": 0, "file": file }));
    let panel = world.of_view("emevd/view");
    assert_eq!((&panel["file"]["name"], &panel["file"]["read"]), (&json!("m10_00_00_00"), &json!(false)));
    world.open("m10_00_00_00");
    assert_eq!(world.names("events"), ["0", EVENT, "10002100"]);
    assert_eq!(world.rows("events")[1]["cells"][2], "(10)");
    // A file is shown without an event
    assert!(world.of_view("emevd/view")["event"].is_null() && world.script_or_null().is_null());
    world.search("Events", "modified");
    assert_eq!(world.names("events"), ["10002100"]);
    world.search("Events", "");
    world.search("Files", "m1");
    assert_eq!(world.names("files"), ["m10_00_00_00"]);
    world.search("Files", "");

    // One that can't be read says why
    let file = world.row("files", "m20_00_00_00");
    world.call("emevd/view/select-file", json!({ "view": 0, "file": file }));
    let _ = world.run("emevd/view/open-file", json!({ "view": 0 }));
    let panel = world.of_view("emevd/view");
    assert!(panel["file"]["problem"].is_string() && panel["file"]["read"] == false, "{panel}");
    assert_ne!(world.rows("files")[3]["cells"][3], "");
}

impl World {
    fn script_or_null(&self) -> Json {
        self.call("emevd/view/script", json!({ "view": 0, "nested": true, "inline": false }))
    }
}

#[test]
fn an_event_as_blocks() {
    let world = World::at(EVENT);
    let script = world.script();
    let rows: Vec<_> = script["rows"].as_array().unwrap().iter().collect();
    let shape: Vec<_> = rows.iter().map(|row| format!("{} {} {}", row["kind"], row["line"], row["depth"])).collect();
    assert_eq!(
        shape,
        [
            "\"Line\" 0 0",
            "\"Line\" 1 0",
            "\"Line\" 2 1",
            "\"Else\" 3 0",
            "\"Line\" 4 1",
            "\"End\" 1 0",
            "\"Line\" 5 0",
            "\"Line\" 6 1",
            "\"End\" 5 0",
            "\"Line\" 7 0",
            "\"Line\" 8 0",
            "\"Line\" 9 0",
        ]
    );
    assert_eq!(rows[0]["conditionOf"], 1);
    assert_eq!(script["slots"], json!(["X0_4"]));
    assert_eq!((&script["undecodedLines"], &script["brokenJumps"]), (&json!(1), &json!(1)));
    // Only the jump that no block shows has a bracket
    assert_eq!(script["brackets"].as_array().unwrap().len(), 1);
    let line = &script["lines"][0];
    assert_eq!(line["name"], "IF Player Has/Doesn't Have Item");
    assert_eq!(line["args"][2]["text"], "100");
    assert_eq!(line["args"][2]["refers"], "EquipParamGoods row 100");
    let flag = &script["lines"][2]["args"][3];
    assert_eq!((&flag["text"], &flag["slot"]), (&json!("X0_4"), &json!(true)));
    assert_eq!(flag["refers"], "Event flag, set by an event parameter");
    assert_eq!(script["lines"][6]["args"][2]["refers"], "Map m10_00_00_00");
    let unknown = &script["lines"][9];
    assert_eq!((&unknown["args"], &unknown["raw"]), (&Json::Null, &json!("01020304 05060708")));
    assert_eq!((&unknown["name"], &unknown["hasName"]), (&json!("4321[07]"), &json!(false)));

    // One line after the other
    let flat = world.call("emevd/view/script", json!({ "view": 0, "nested": false, "inline": false }));
    assert_eq!((flat["rows"].as_array().unwrap().len(), flat["brackets"].as_array().unwrap().len()), (10, 4));
}

#[test]
fn a_search_greys_the_others() {
    let world = World::at(EVENT);
    world.call("emevd/view/collapse", json!({ "view": 0, "line": null, "collapsed": true }));
    let script = world.script();
    let hidden: Vec<_> = script["rows"].as_array().unwrap().iter().map(|row| row["hidden"].clone()).collect();
    assert_eq!(hidden[1], 3);
    assert_eq!(hidden.len(), 8);
    // 71 is only in a line that a collapsed block hides
    world.search("Script", "71");
    let script = world.script();
    assert_eq!(script["matches"], json!([4]));
    let lit = |script: &Json| {
        let rows = script["rows"].as_array().unwrap().iter();
        rows.filter(|row| row["dimmed"] == false).map(|row| row["line"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(lit(&script), [1, 1]);
    // Going there opens its block
    world.select(4, "One");
    assert_eq!(world.selected(), (vec![4], Some(4)));
    let script = world.script();
    assert_eq!((script["rows"].as_array().unwrap().len(), lit(&script)), (11, vec![json!(4)]));
    // Two terms in two values of a line
    world.search("Script", "Block ID+10");
    assert_eq!(world.script()["matches"], json!([6]));
    world.search("Script", "");
    assert!(world.script()["matches"].is_null());
}

#[test]
fn lines_are_selected() {
    let world = World::at(EVENT);
    assert_eq!(world.selected(), (vec![], None));
    world.select(2, "One");
    world.select(5, "Range");
    assert_eq!(world.selected(), (vec![2, 3, 4, 5], Some(5)));
    world.select(3, "Range");
    assert_eq!(world.selected(), (vec![2, 3], Some(3)));
    world.select(8, "Toggle");
    world.select(3, "Toggle");
    assert_eq!(world.selected(), (vec![2, 8], Some(8)));
    world.select(8, "Toggle");
    assert_eq!(world.selected(), (vec![2], Some(2)));
    let lines: Vec<_> = (0..10).map(|line| world.line(line)).collect();
    world.call("emevd/view/select-lines", json!({ "view": 0, "lines": lines }));
    assert_eq!(world.selected().0.len(), 10);
    world.call("emevd/view/select-line", json!({ "view": 0, "line": null, "how": "One" }));
    assert_eq!(world.selected(), (vec![], None));
}

#[test]
fn calls_are_followed_and_left_again() {
    let world = World::at("0");
    let script = world.script();
    let starts = |line: usize| script["lines"][line]["starts"].clone();
    assert_eq!((starts(0)["label"].clone(), starts(0)["file"].clone()), (json!(EVENT), Json::Null));
    assert_eq!(starts(1)["file"], "common_func");
    assert_eq!((starts(2)["event"].clone(), starts(2)["label"].clone()), (Json::Null, json!("777")));

    let follow = |line: u32| world.call("emevd/view/follow", json!({ "view": 0, "line": line }));
    let (first, second, third) = (world.line(0), world.line(1), world.line(2));
    follow(third);
    assert_eq!(world.of_view("emevd/view")["canGoBack"], false);
    world.select(1, "One");
    follow(second);
    let panel = world.of_view("emevd/view");
    assert_eq!((&panel["file"]["name"], &panel["canGoBack"]), (&json!("common_func"), &json!(true)));
    world.of_view("emevd/view/back");
    let panel = world.of_view("emevd/view");
    assert_eq!((&panel["file"]["name"], &panel["active"]), (&json!("m10_00_00_00"), &json!(second)));
    assert_eq!(panel["canGoBack"], false);

    // Where it came from is gone
    follow(first);
    world.call("emevd/lines/delete", json!({ "view": 0, "lines": [second] }));
    assert_eq!(world.of_view("emevd/view")["canGoBack"], false);
}

#[test]
fn links_open_what_they_name() {
    let world = World::new();
    let go = |command: &[&str]| world.host.edit_project(world.id, |project| EmevdEditor.navigate(project, command));
    // The file isn't read yet
    go(&["select", "m10_00_00_00", EVENT, "4"]).unwrap();
    assert!(world.of_view("emevd/view")["event"].is_null());
    world.run("emevd/view/open-file", json!({ "view": 0 })).unwrap();
    assert_eq!(world.selected(), (vec![4], Some(4)));
    // A search doesn't hide it
    world.search("Events", "nothing");
    go(&["select", "m10_00_00_00", "0"]).unwrap();
    assert_eq!((world.script()["id"].clone(), world.names("events").len()), (json!(0), 3));
    assert_eq!(go(&["select", "m99_00_00_00"]).unwrap_err().message, "There is no event file m99_00_00_00.");
    assert_eq!(go(&["select", "m10_00_00_00", "8"]).unwrap_err().message, "There is no event 8 in m10_00_00_00.");
    assert!(go(&["elsewhere"]).is_err());
}

#[test]
fn views_open_and_close() {
    let world = World::at(EVENT);
    let close = |view: u32| world.try_call("emevd/view/close", json!({ "view": view }));
    assert_eq!(close(0).unwrap_err().message, "The last view stays open.");
    assert_eq!(world.call("emevd/view/open", json!(null)), 1);
    assert_eq!(world.call("emevd/views", json!(null)), json!({ "views": [0, 1], "active": 1 }));
    close(1).unwrap();
    assert_eq!(world.call("emevd/views", json!(null)), json!({ "views": [0], "active": 0 }));
    assert!(world.try_call("emevd/view", json!({ "view": 1 })).is_err());
}

#[test]
fn selected_lines_are_edited() {
    let world = World::at(EVENT);
    let names = || texts(&world.script()["lines"], "key");
    let before = names();
    assert!(world.of_view("emevd/selection/delete").is_null(), "nothing is selected");

    // A block goes with all in it
    world.select(1, "One");
    assert_eq!(world.of_view("emevd/selection/can-wrap"), true);
    assert_eq!(world.of_view("emevd/selection/copy"), 5);
    assert_eq!(world.of_view("emevd/view")["copied"], 5);
    world.select(9, "One");
    world.of_view("emevd/selection/paste");
    assert_eq!(names().len(), 15);
    assert_eq!(world.selected(), ((10..15).collect(), Some(10)));
    world.undo();
    assert_eq!((names(), world.selected()), (before.clone(), (vec![9], Some(9))));

    world.of_view("emevd/selection/cut");
    assert_eq!((names().len(), &world.of_view("emevd/view")["copied"]), (9, &json!(1)));
    world.undo();
    world.select(9, "One");
    world.call("emevd/selection/step", json!({ "view": 0, "down": false }));
    assert_eq!(names()[8], "4321[07]");
    world.undo();
    world.call("emevd/selection/wrap", json!({ "view": 0, "bank": 1000, "id": 3 }));
    assert_eq!(names()[9..], ["1000[03]", "4321[07]"]);
    world.undo();
    world.of_view("emevd/selection/duplicate");
    assert_eq!(names().len(), 11);
    world.undo();

    // Without a selection at the top of the event
    world.call("emevd/view/select-line", json!({ "view": 0, "line": null, "how": "One" }));
    world.call("emevd/selection/insert", json!({ "view": 0, "bank": 1014, "id": 2 }));
    assert_eq!((&names()[0][..], world.selected()), ("1014[02]", (vec![0], Some(0))));
    world.undo();
    assert_eq!(names(), before);
    // In two parts of a block
    world.select(2, "One");
    world.select(8, "Toggle");
    assert_eq!(world.of_view("emevd/selection/can-wrap"), false);
}

#[test]
fn properties_of_a_line() {
    let world = World::at(EVENT);
    let of = |line: usize| world.call("emevd/line", json!({ "line": world.line(line) }));
    let line = of(0);
    assert_eq!((&line["index"], &line["layout"]["class"]), (&json!(0), &json!("Condition - Event")));
    assert_eq!(line["raw"], "01030000 64000000 01000000");
    let kind = &line["args"][1];
    assert!(kind["enum"].is_string() && kind["valueName"].is_string(), "{kind}");
    let item = &line["args"][2];
    assert_eq!((&item["offset"], &item["type"], &item["value"]), (&json!(4), &json!("s32"), &json!(100.0)));
    assert_eq!(item["link"]["commands"], json!(["param/select/-1/EquipParamGoods/100"]));
    assert_eq!(item["pick"]["title"], "EquipParamGoods");
    assert!(item["pick"]["unavailable"].is_string(), "no params are loaded");
    assert_eq!(item["newSlot"], "X4_4");
    // One that a parameter sets leads nowhere
    let flag = &of(2)["args"][3];
    assert_eq!((&flag["slot"], &flag["link"], &flag["pick"]), (&json!("X0_4"), &Json::Null, &Json::Null));
    let lines: Vec<Json> = (0..10).map(of).collect();
    let mut args = lines.iter().flat_map(|line| line["args"].as_array().unwrap());
    let flag = args.find(|arg| arg["role"] == "EventFlag" && arg["slot"].is_null()).unwrap();
    let search = |editor: &str| json!([format!("{editor}/search/{}", flag["text"].as_str().unwrap())]);
    assert_eq!((&flag["link"]["commands"], &flag["talkLink"]["commands"]), (&search("emevd"), &search("esd")));
    let unknown = of(9);
    assert_eq!((&unknown["layout"], unknown["args"].as_array().unwrap().len()), (&Json::Null, 0));

    let event = world.call("emevd/event/details", json!({ "event": world.of_view("emevd/view")["event"] }));
    let param = &event["parameters"][0];
    assert_eq!(
        (&param["slot"], &param["index"], &param["lineName"]),
        (&json!("X0_4"), &json!(2), &json!("END IF Event Flag"))
    );
    assert!(param["arg"].is_string());
}

#[test]
fn a_map_is_picked_in_all_its_arguments() {
    let world = World::at(EVENT);
    let line = world.line(6);
    let of = || world.call("emevd/line", json!({ "line": line }))["args"].clone();
    assert_eq!(
        (&of()[2]["pick"]["current"], &of()[2]["link"]["commands"]),
        (&json!(10_000_000), &json!(["map/load/m10_00_00_00"]))
    );
    assert!(of()[3]["link"].is_null(), "the first argument has it");
    world.call("emevd/pick", json!({ "view": 0, "line": line, "offset": 3, "value": 31_020_000 }));
    assert_eq!((&of()[2]["value"], &of()[3]["value"]), (&json!(31.0), &json!(2.0)));
    // In one step
    world.undo();
    assert_eq!((&of()[2]["value"], &of()[3]["value"]), (&json!(10.0), &json!(0.0)));

    let choices = json!({ "line": line, "offset": 0, "search": "", "exact": false, "first": 0, "count": 10 });
    assert!(world.try_call("emevd/choices", choices).is_err(), "a condition group is no reference");
    // The map of the file isn't open, which is no mistake
    world.run("emevd/view/read-map", json!({ "view": 0 })).unwrap();
}
