//! The tools beside the EMEVD Editor, on made-up files for Dark Souls III.

mod world;

use sb_contract::bindings::assert_bindings;
use sb_contract::Editor;
use serde_json::{json, Value as Json};
use world::World;

const EVENT: &str = "10002000";

/// The rows of one of the tools: their ids and cells.
struct Rows {
    list: u32,
    rows: Vec<(u32, Vec<String>)>,
}

impl Rows {
    fn of(world: &World, source: &str, args: Json) -> Self {
        let list = world.call("list/open", json!({ "source": source, "args": args }))["list"].as_u64().unwrap() as u32;
        let window = world.call("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
        let row = |row: &Json| {
            let cells = row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap().to_owned());
            (row["id"].as_u64().unwrap() as u32, cells.collect())
        };
        Self { list, rows: window["rows"].as_array().unwrap().iter().map(row).collect() }
    }

    fn cells(&self) -> Vec<Vec<&str>> {
        self.rows.iter().map(|(_, cells)| cells.iter().map(String::as_str).collect()).collect()
    }

    fn click(&self, world: &World, index: usize) {
        let row = self.rows[index].0;
        let args = json!({ "list": self.list, "rows": { "kind": "One", "id": row }, "mode": "Replace" });
        world.call("list/select", args);
    }
}

fn search(world: &World, value: Option<i64>, instruction: &str, scope: &str) -> Result<Json, String> {
    let query = json!({ "value": value, "instruction": instruction, "matchFloats": false, "scope": scope });
    world.run("emevd/search/run", json!({ "view": 0, "query": query }))
}

fn found(world: &World, state: &Json) -> Rows {
    Rows::of(world, "emevd/search", json!({ "view": 0, "run": state["run"] }))
}

#[test]
fn bindings_are_current() {
    assert_bindings("ed-emevd/tools", ed_emevd::tools::register);
}

#[test]
fn values_and_instructions_are_found_in_a_scope() {
    let world = World::at(EVENT);
    let state = search(&world, Some(71), "", "File").unwrap();
    assert_eq!((state["subject"].as_str(), state["found"].as_u64()), (Some("value 71"), Some(2)));
    assert_eq!(world.of_view("emevd/search/state"), state);
    let rows = found(&world, &state);
    assert_eq!(
        rows.cells(),
        [
            ["m10_00_00_00: event 0, line 0", "Initialize Event: Parameters"],
            ["m10_00_00_00: event 10002000, line 4", "END IF Event Flag: Target Event Flag ID"],
        ]
    );
    // Both the file and the way back
    rows.click(&world, 0);
    assert_eq!(world.script()["id"], 0);
    assert_eq!(world.of_view("emevd/view")["canGoBack"], true);

    let state = search(&world, None, " 1000[04] ", "AllFiles").unwrap();
    assert_eq!(state["subject"], "'1000[04]'");
    let places: Vec<_> = found(&world, &state).cells().iter().map(|cells| cells[0].to_owned()).collect();
    assert_eq!(places, ["common: event 0, line 0", "common_func: event 90, line 0"]);
    assert_eq!(search(&world, Some(71), "1003[02]", "Event").unwrap()["found"], 0, "event 0 is shown");
    assert_eq!(search(&world, Some(71), "1003[02]", "File").unwrap()["subject"], "value 71 in '1003[02]'");
    assert!(search(&world, None, " ", "File").unwrap().is_null());
    world.of_view("emevd/search/clear");
    assert!(world.of_view("emevd/search/state").is_null());
    assert!(found(&world, &state).rows.is_empty());

    let world = World::new();
    let no_scope = "Select a file (or an event) to search in.";
    assert_eq!(search(&world, Some(1), "", "File").unwrap_err(), no_scope);
    world.open("m10_00_00_00");
    assert_eq!(search(&world, Some(1), "", "Event").unwrap_err(), no_scope);
}

#[test]
fn a_link_asks_the_page_to_search() {
    let world = World::at(EVENT);
    let link = world.call("emevd/line", json!({ "line": world.line(4) }))["args"][3]["link"].clone();
    assert_eq!(link["tip"], "Search every event file for event flag 71.");
    assert_eq!(link["commands"], json!(["emevd/search/71"]));
    let asked = || world.call("emevd/search/asked", json!(null));
    assert!(asked().is_null());
    let go = |value| {
        world
            .host
            .edit_project(world.id, |project| ed_emevd::emevd_core::EmevdEditor.navigate(project, &["search", value]))
    };
    go("71").unwrap();
    assert_eq!(asked(), "71");
    assert_eq!(world.call("emevd/search/take", json!(null)), "71");
    assert!(asked().is_null());
    assert_eq!(go("x").unwrap_err().message, "'x' isn't a whole number.");
}

#[test]
fn events_know_who_starts_them() {
    let world = World::at(EVENT);
    let callers = || world.of_view("emevd/callers");
    let rows = |run: Json| Rows::of(&world, "emevd/callers", json!({ "view": 0, "run": run }));
    let of = callers();
    assert_eq!((&of["shared"], &of["found"], &of["run"]), (&json!(false), &json!(1), &json!(null)));
    assert_eq!(rows(json!(null)).cells(), [["m10_00_00_00: event 0, line 0", "Initialize Event"]]);

    // Any file can start one of common_func
    world.open("common_func");
    world.show("90");
    assert_eq!((&callers()["shared"], &callers()["found"]), (&json!(true), &json!(null)));
    assert!(rows(json!(null)).rows.is_empty());
    assert_eq!(world.run("emevd/callers/find", json!({ "view": 0 })).unwrap(), 1);
    assert_eq!(callers()["found"], 1);
    let rows = rows(callers()["run"].clone());
    assert_eq!(rows.cells(), [["m10_00_00_00: event 0, line 1", "Initialize Event"]]);
    rows.click(&world, 0);
    assert_eq!((world.script()["id"].clone(), world.selected()), (json!(0), (vec![1], Some(1))));

    world.open("common");
    world.show("0");
    assert_eq!(callers()["found"], json!(null), "it was another event");
}

fn mass_edit(from: i64, to: Option<i64>, add: bool, number: i64) -> Json {
    let edit = json!({
        "from": from, "to": to, "role": null, "param": "", "instruction": "", "callTargets": false,
        "add": add, "number": number, "scope": "File",
    });
    json!({ "view": 0, "edit": edit })
}

#[test]
fn many_values_change_as_one_step() {
    let world = World::at(EVENT);
    let preview = |args| world.run("emevd/mass-edit/preview", args);
    let rows = |state: &Json| Rows::of(&world, "emevd/mass-edit", json!({ "view": 0, "run": state["run"] }));
    let state = preview(mass_edit(5, Some(71), true, 1000)).unwrap();
    assert_eq!(state["subject"], "5\u{2013}71 plus 1000");
    let cells = |rows: &Rows| rows.cells().iter().map(|cells| cells.join(" | ")).collect::<Vec<_>>();
    let before = rows(&state);
    assert_eq!(
        cells(&before),
        [
            "m10_00_00_00: event 0, line 0 | Initialize Event: Parameters | 71 | 1071 | 1",
            "m10_00_00_00: event 10002000, line 4 | END IF Event Flag: Target Event Flag ID | 71 | 1071 | 1",
            "m10_00_00_00: event 10002000, line 6 | IF Player In/Out Map: Area ID | 10 | 1010 (doesn't fit u8) | x",
            "m10_00_00_00: event 10002100, line 0 | END IF Event Flag: Target Event Flag ID | 6 | 1006 | 1",
        ]
    );
    let counts = |state: &Json| ["found", "files", "misfits", "included"].map(|count| state[count].as_u64().unwrap());
    assert_eq!(counts(&state), [4, 1, 1, 3]);

    // One is left out, one is edited since
    let include = |changes: Json, included: bool| {
        let args = json!({ "view": 0, "run": state["run"], "changes": changes, "included": included });
        world.call("emevd/mass-edit/include", args)
    };
    assert_eq!(include(json!(null), false)["included"], 0);
    assert_eq!(include(json!(null), true)["included"], 3);
    assert_eq!(include(json!([0]), false)["included"], 2);
    assert_eq!(rows(&state).cells()[0][4], "");
    let change = json!({ "line": world.line(4), "offset": 4, "value": { "Int": 72 } });
    world.call("emevd/args/set", json!({ "view": 0, "changes": [change] }));
    let apply = || world.try_call("emevd/mass-edit/apply", json!({ "view": 0, "run": state["run"] }));
    assert_eq!(apply().unwrap(), json!({ "changed": 1, "files": 1, "stale": 1 }));
    assert!(apply().is_err(), "it is gone");
    assert!(world.of_view("emevd/mass-edit/state").is_null());
    let count = |value: i64| search(&world, Some(value), "", "File").unwrap()["found"].clone();
    assert_eq!((count(1006), count(6), count(72)), (json!(1), json!(0), json!(1)));
    world.undo();
    assert_eq!((count(1006), count(6), count(72)), (json!(0), json!(1), json!(1)));

    assert_eq!(preview(mass_edit(9, Some(2), true, 1)).unwrap_err(), "The end of the range is below its start.");
    assert_eq!(preview(mass_edit(71, None, false, 3)).unwrap()["subject"], "71 set to 3");
}

#[test]
fn problems_follow_the_file() {
    let world = World::new();
    let rows =
        |filter: &str| Rows::of(&world, "emevd/problems", json!({ "view": 0, "filter": filter, "exact": false }));
    assert!(world.of_view("emevd/problems").is_null());
    assert!(rows("").rows.is_empty());
    world.open("m10_00_00_00");
    let problems = world.of_view("emevd/problems");
    let all = rows("");
    assert_eq!(problems["count"], all.rows.len());
    assert_eq!(problems["file"], "m10_00_00_00");
    assert!(rows("nothing").rows.is_empty());
    let label = all.cells().iter().position(|cells| cells[0] == "Event 10002000, line 8").unwrap();
    all.click(&world, label);
    assert_eq!(world.selected(), (vec![8], Some(8)));
    world.of_view("emevd/selection/delete");
    assert_eq!(world.of_view("emevd/problems")["count"], all.rows.len() - 1);
    world.undo();
    assert_eq!(world.of_view("emevd/problems"), {
        let mut same = problems;
        same["version"] = world.of_view("emevd/problems")["version"].clone();
        same
    });
}

#[test]
fn a_closed_view_leaves_nothing_behind() {
    let world = World::at(EVENT);
    world.call("emevd/view/open", json!(null));
    world.call("emevd/view/activate", json!({ "view": 0 }));
    let query = json!({ "value": 71, "instruction": "", "matchFloats": false, "scope": "AllFiles" });
    world.run("emevd/search/run", json!({ "view": 1, "query": query })).unwrap();
    let state = || world.call("emevd/search/state", json!({ "view": 1 }));
    assert!(!state().is_null());
    world.call("emevd/view/close", json!({ "view": 1 }));
    world.call("emevd/view/open", json!(null));
    assert!(state().is_null());
}
