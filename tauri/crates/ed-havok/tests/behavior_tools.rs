//! The tools of the Behavior Editor.

mod common;

use std::fs;
use std::path::Path;

use sb_contract::*;
use serde_json::{json, Value};

use common::page::Page;
use common::{binder, elden_ring, sample, Files, World};

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-havok/behavior_tools", ed_havok::behavior_tools::register);
}

fn scan(page: &Page, tool: &str) -> (Value, Vec<Value>) {
    let info: Value = page.0.call("behavior/scan", json!({ "view": 0, "tool": tool })).unwrap();
    let rows = page.0.rows("behavior/scan/results", results(tool, &info));
    (info, rows)
}

fn results(tool: &str, info: &Value) -> Value {
    json!({ "view": 0, "tool": tool, "run": info["run"], "count": info["count"] })
}

fn search(page: &Page, scope: &str, mode: &str, text: &str) -> (Value, Vec<Value>) {
    let search = json!({ "mode": mode, "text": text, "exact": false });
    page.0.task::<()>("behavior/search", json!({ "view": 0, "scope": scope, "search": search })).unwrap();
    scan(page, "Search")
}

/// Clicks on a row of a list.
fn click(page: &Page, source: &str, args: &Value, id: &Value) {
    let list = &page.0.list(source, args)["list"];
    let what = json!({ "list": list, "rows": { "kind": "One", "id": id }, "mode": "Replace" });
    page.0.call::<Value>("list/select", what).unwrap();
}

fn show_c0000(page: &Page) {
    page.0.navigate("behavior", &["select", "c0000", "c0000.hkx"]).unwrap();
    page.0.follow("behavior").unwrap();
}

#[test]
fn a_result_leads_into_its_file() {
    let page = Page::new();
    let first: Value = page.0.call("behavior/scan", json!({ "view": 0, "tool": "Search" })).unwrap();
    assert_eq!((&first["state"], &first["scope"]), (&json!("New"), &Value::Null));

    let (info, rows) = search(&page, "File", "Name", "Attack3004_CMSG");
    assert_eq!((&info["state"], rows.len()), (&json!("Done"), 0));
    let (info, rows) = search(&page, "All", "Name", "Attack3004_CMSG");
    assert_eq!((&info["count"], &info["files"], &info["doc"]), (&json!(1), &json!(1), &Value::Null));
    assert_eq!(rows[0]["cells"][0], "c0000/c0000.hkx");

    // In a file that isn't open yet it is shown once the page has read that
    click(&page, "behavior/scan/results", &results("Search", &info), &rows[0]["id"]);
    page.0.follow("behavior").unwrap();
    assert!(page.selected()["label"].as_str().unwrap().contains("Attack3004_CMSG"), "{}", page.selected());

    // An event is shown in its list
    let (info, rows) = search(&page, "Binder", "Event", "W_Move");
    click(&page, "behavior/scan/results", &results("Search", &info), &rows[0]["id"]);
    assert_eq!(page.info()["contents"], "Events");
    assert_eq!(page.selected()["label"], "2: W_Move");
    // The rows of an earlier run are gone
    let old = json!({ "view": 0, "tool": "Search", "run": 1, "count": 0 });
    assert_eq!(page.0.rows("behavior/scan/results", old).len(), 0);
}

#[test]
fn asking_for_another_file_forgets_the_result() {
    let page = Page::new();
    let (info, rows) = search(&page, "All", "Name", "Attack3004_CMSG");
    click(&page, "behavior/scan/results", &results("Search", &info), &rows[0]["id"]);
    show_c0000(&page);
    assert!(page.selected().is_null(), "{}", page.selected());
}

#[test]
fn problems_go_with_their_objects() {
    let page = Page::new();
    page.0.task::<()>("behavior/check", json!({ "view": 0, "scope": "File" })).unwrap();
    let (info, rows) = scan(&page, "Problems");
    assert_eq!((&info["count"], &info["doc"]), (&json!(3), &page.info()["doc"]));
    assert_eq!(rows[0]["cells"][1], "m_toStateId: no State has the index 4");
    assert!(rows[0]["cells"][2].as_str().unwrap().starts_with("TransitionInfo"));
    let binding = rows[2]["cells"][1].as_str().unwrap();
    assert!(binding.contains("twistParam:7"), "{binding}");
    click(&page, "behavior/scan/results", &results("Problems", &info), &rows[2]["id"]);
    let object = page.selected()["object"].clone();
    assert!(!object.is_null());
    let delete = json!({ "kind": "DeleteModifier", "object": object });
    page.0.task::<()>("behavior/do", json!({ "view": 0, "action": delete })).unwrap();
    let (info, rows) = scan(&page, "Problems");
    assert_eq!((&info["count"], rows.len()), (&json!(2), 2));
    page.undo();
    assert_eq!(scan(&page, "Problems").1.len(), 3);
}

#[test]
fn bookmarks_lead_to_objects_of_all_files() {
    let page = Page::new();
    let list = || page.0.call::<Value>("behavior/bookmarks", json!({ "view": 0 })).unwrap();
    let toggle = |object: &Value| {
        page.0.task::<()>("behavior/bookmark/toggle", json!({ "view": 0, "object": object })).unwrap();
    };
    let has =
        |object: &Value| -> Value { page.0.call("behavior/bookmark", json!({ "view": 0, "object": object })).unwrap() };
    page.pick("Clips", "a000_000000", "Replace");
    let (clip, label) = (page.selected()["object"].clone(), page.selected()["label"].clone());
    assert_eq!(has(&clip), false);
    toggle(&clip);
    assert_eq!(has(&clip), true);
    show_c0000(&page);
    page.pick("Clips", "a000_009000", "Replace");
    toggle(&page.selected()["object"]);

    // The file that is shown is first
    let labels =
        |list: &Value| -> Vec<Value> { list.as_array().unwrap().iter().map(|file| file["label"].clone()).collect() };
    assert_eq!(labels(&list()), ["c0000/c0000.hkx", "c2010/c9997.hkx"]);
    let bookmark = list()[1]["bookmarks"][0].clone();
    let args = json!({ "view": 0, "bookmark": bookmark });
    page.0.call::<()>("behavior/bookmark/show", args.clone()).unwrap();
    page.0.follow("behavior").unwrap();
    assert_eq!(page.selected()["label"], label);
    assert_eq!(labels(&list()), ["c2010/c9997.hkx", "c0000/c0000.hkx"]);
    page.0.task::<()>("behavior/bookmark/remove", args).unwrap();
    assert_eq!(labels(&list()), ["c0000/c0000.hkx"]);

    let mut missing = list()[0]["bookmarks"][0].clone();
    missing["binder"] = json!("c9999");
    let args = json!({ "view": 0, "bookmark": missing });
    let error = page.0.call::<()>("behavior/bookmark/show", args).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn changes_are_listed_and_put_back() {
    let page = Page::new();
    let info = || page.0.call::<Value>("behavior/changes", json!({ "view": 0 })).unwrap();
    let list = |more: Value| page.0.rows("behavior/changes/rows", with_view(more));
    let first = info();
    assert_eq!((&first["state"], &first["added"]), (&json!("Compared"), &json!(8)));
    assert_eq!((&first["removed"], &first["modified"]), (&json!(4), &json!(18)));
    let count = |filter: &str| list(json!({ "filter": filter })).len();
    assert_eq!([count("All"), count("Events"), count("Variables")], [30, 2, 1]);
    assert_eq!(count("Objects"), 27);
    assert_eq!(list(json!({ "text": "ATTACK_sm" })).len(), 1);

    let rows = list(json!({ "open": [3] }));
    assert_eq!(rows[3]["cells"], json!(["Modified", "hkbStateMachine", "Root_SM", "2", "1"]));
    assert_eq!(rows[4]["cells"], json!(["m_returnToPreviousStateEventId", "AttackEnd", "W_Turn", "To"]));
    // A row that is hidden has its number all the same
    let filtered = list(json!({ "open": [3], "text": "root_sm" }));
    assert_eq!(filtered[1], rows[4]);

    let revert = |row: &Value, version: &Value| {
        let args = json!({ "view": 0, "row": row["id"], "version": version });
        page.0.call::<()>("behavior/changes/revert", args)
    };
    revert(&rows[4], &first["version"]).unwrap();
    let edited = info();
    assert_eq!(edited["state"], "Outdated");
    let error = revert(&rows[5], &edited["version"]).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    let compare = || page.0.task::<()>("behavior/changes/load", json!({ "view": 0 })).unwrap();
    compare();
    let rows = list(json!({}));
    assert_eq!(rows[3]["cells"][3], "1");
    revert(&rows[3], &info()["version"]).unwrap();
    compare();
    assert_eq!(info()["modified"], 17);
    page.undo();
    page.undo();
    compare();
    assert_eq!(info()["modified"], 18);

    // What was removed can't be shown
    let object = list(json!({ "text": "root_sm" }))[0]["id"].clone();
    click(&page, "behavior/changes/rows", &with_view(json!({})), &object);
    assert!(page.selected()["label"].as_str().unwrap().contains("Root_SM"));
    let removed = list(json!({ "text": "Attack3004" }))[0]["id"].clone();
    click(&page, "behavior/changes/rows", &with_view(json!({})), &removed);
    assert!(page.selected()["label"].as_str().unwrap().contains("Root_SM"));
}

fn with_view(mut args: Value) -> Value {
    args["view"] = json!(0);
    args
}

const NEW_CATEGORY: &str = r#"{ "Name": "Own Idle", "File": "c0000.hkx", "Category": { "Default": 25, "Min": 1, "Max": 5000 },
    "Groups": [{ "Name": "Attacks", "Ids": [3002, 3003, 9999] }, { "Name": "Others", "Default": false, "Ids": [3005] }],
    "Notes": ["Animations of {Category} from {Reference}"] }"#;
const NEW_STATES: &str = r#"{ "Name": "Attack Slot", "Kind": "State", "StateMachine": "Attack_SM",
    "TemplateMatch": "^Attack(\\d+)$", "Id": { "Default": 3040, "Min": 0, "Max": 999999 },
    "Count": { "Default": 2, "Min": 1, "Max": 5 }, "Notes": ["Raise it to {Ids}"],
    "Snippet": "function {State}() Use({Id}) end" }"#;

fn page_with_templates() -> (Page, Value) {
    let mut files = elden_ring();
    let folder = "project/.smithbox/Project/HAVOK/Templates";
    for (name, text) in [("a.json", NEW_CATEGORY), ("b.json", NEW_STATES), ("c.json", "{}")] {
        files.insert(format!("{folder}/{name}"), text.as_bytes().to_vec());
    }
    let page = Page::with(&files);
    let loaded = page.0.task("behavior/templates/load", json!({ "view": 0 })).unwrap();
    (page, loaded)
}

/// Where a template is in the list.
fn place_of(loaded: &Value, name: &str) -> usize {
    loaded["templates"].as_array().unwrap().iter().position(|template| template["name"] == name).unwrap()
}

fn inputs(more: Value) -> Value {
    let mut inputs = json!({ "category": 25, "reference": -1, "fromReference": false, "groups": [0], "first": 3040,
        "count": 2, "step": 1, "state": null, "excluded": [] });
    inputs.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    inputs
}

#[test]
fn a_template_adds_a_category() {
    let (page, loaded) = page_with_templates();
    assert!(loaded["errors"][0].as_str().unwrap().contains("c.json"));
    let at = place_of(&loaded, "Own Idle");
    let template = &loaded["templates"][at];
    assert_eq!(template["category"], json!({ "value": 25, "min": 1, "max": 999 }));
    assert_eq!((&template["isFromProject"], &template["isState"]), (&json!(true), &json!(false)));
    assert_eq!(template["groups"][0]["ids"], "3002, 3003, 9999");

    let args = |more: Value| json!({ "view": 0, "template": at, "inputs": inputs(more) });
    let plan = |more: Value| page.0.call::<Value>("behavior/template/plan", args(more)).unwrap();
    let first = plan(json!({}));
    assert_eq!(first["otherFile"], json!({ "wanted": "c0000.hkx", "shown": "c9997.hkx" }));
    let rows = first["what"]["rows"].as_array().unwrap();
    let status: Vec<_> = rows.iter().map(|row| (row["name"].clone(), row["status"].clone())).collect();
    assert_eq!(status[0], (json!("a025_003002"), json!("NoSelector")));
    assert_eq!(status[1], (json!("a025_003003"), json!("Add")));
    assert_eq!(status[2], (json!("a025_009999"), json!("NoSelector")));
    assert_eq!((&first["what"]["inUse"], &first["notes"][0]), (&json!(0), &json!("Animations of 25 from -1")));
    let adds = first["adds"].as_u64().unwrap();
    assert!(adds >= 1);
    assert!(plan(json!({ "excluded": [3003] }))["adds"].as_u64().unwrap() < adds);
    // One that takes what the reference has
    let copied = plan(json!({ "reference": 0, "fromReference": true }));
    assert!(copied["what"]["referenceInUse"].as_u64().unwrap() > 0);
    let target = &copied["what"]["rows"][0]["targets"][0];
    assert!(target["copyOf"].as_str().unwrap().starts_with("a000_"), "{target}");

    let done: String = page.0.task("behavior/template/apply", args(json!({}))).unwrap();
    assert_eq!(done, format!("Own Idle: added {adds} clips for a025 (0 skipped)."));
    let after = plan(json!({}));
    assert_eq!((&after["adds"], &after["what"]["inUse"]), (&json!(0), &json!(adds)));
    let nothing: String = page.0.task("behavior/template/apply", args(json!({}))).unwrap();
    assert_eq!(nothing, "Nothing to add.");
    page.undo();
    assert_eq!(plan(json!({})), first);
}

#[test]
fn a_template_adds_states() {
    let (page, loaded) = page_with_templates();
    let at = place_of(&loaded, "Attack Slot");
    let args = |more: Value| json!({ "view": 0, "template": at, "inputs": inputs(more) });
    let plan = |more: Value| page.0.call::<Value>("behavior/template/plan", args(more)).unwrap();
    let first = plan(json!({ "category": 0 }));
    let what = &first["what"];
    assert_eq!((&what["kind"], &first["adds"], &first["otherFile"]), (&json!("States"), &json!(2), &Value::Null));
    assert_eq!(what["rows"][0]["name"], "Attack3040");
    assert_eq!(first["notes"][0], "Raise it to 3040, 3041");
    assert_eq!(first["snippet"], "function Attack3040() Use(3040) end\nfunction Attack3041() Use(3041) end");
    let less = plan(json!({ "category": 0, "excluded": [3040], "count": 99 }));
    assert_eq!((&less["adds"], &less["what"]["rows"][4]["name"]), (&json!(4), &json!("Attack3044")));
    let last = what["states"].as_array().unwrap().len() - 1;
    let other = plan(json!({ "category": 0, "state": what["states"][last]["name"] }));
    assert_eq!(other["what"]["state"], last);

    let done: String = page.0.task("behavior/template/apply", args(json!({ "category": 0 }))).unwrap();
    assert_eq!(done, "Attack Slot: added 2 states to Attack_SM (0 problems; see the log).");
    assert_eq!(plan(json!({ "category": 0 }))["what"]["rows"][0]["exists"], true);
    page.0.navigate("behavior", &["select", "c2010", "c2010.hkx"]).unwrap();
    page.0.follow("behavior").unwrap();
    let kind = plan(json!({}));
    assert!(kind.is_null() || kind["what"]["kind"] == "NoMachine", "{kind}");
}

fn query(more: Value) -> Value {
    let mut query = json!({ "inBinder": false, "kind": "All", "class": "", "name": "", "animation": "", "machine": "",
        "conditions": [], "exact": false });
    query.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    query
}

/// What a tool finds, by the texts of its rows.
fn find(page: &Page, tool: &str, more: Value) -> (Value, Vec<String>) {
    page.0.task::<()>("behavior/edit/find", json!({ "view": 0, "tool": tool, "query": query(more) })).unwrap();
    let found = found_by(page, tool);
    let rows = page.0.names("behavior/edit/matches", json!({ "view": 0, "tool": tool, "id": found["id"] }));
    assert_eq!(found["count"], rows.len());
    (found, rows)
}

fn found_by(page: &Page, tool: &str) -> Value {
    page.0.call("behavior/edit/found", json!({ "view": 0, "tool": tool })).unwrap()
}

/// `tests/fixtures/behavior_tools` is made by `parity-app/Generators/HavokBehaviorTools.cs`: what the C# app finds in the files of
/// `tests/fixtures/behavior` and plans for that.
fn cases(name: &str) -> (Page, Value) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/behavior_tools");
    let cases = serde_json::from_slice(&fs::read(folder.join(name).with_extension("json")).unwrap()).unwrap();
    let game = match &name[..2] {
        "er" => ProjectType::ER,
        "ds" => ProjectType::DS3,
        _ => ProjectType::SDT,
    };
    let graph = binder(&[(r"chr\c2010\Behaviors\c9997.hkx", &sample(&format!("{name}.hkx")))]);
    // The folder of the game has to be there
    let files = [("game/game".to_owned(), Vec::new()), ("project/chr/c2010.behbnd.dcx".to_owned(), graph)];
    let world = World::of(game, &Files::from(files));
    world.navigate("behavior", &["select", "c2010", "c9997.hkx"]).unwrap();
    world.follow("behavior").unwrap();
    (Page(world), cases)
}

/// The keys and values of an object of the generator as the commands take them: with a small letter in front.
fn small(value: &Value) -> Value {
    match value {
        Value::Array(values) => values.iter().map(small).collect(),
        Value::Object(fields) => {
            let key = |key: &str| format!("{}{}", key[..1].to_lowercase(), &key[1..]);
            Value::Object(fields.iter().map(|(name, value)| (key(name), small(value))).collect())
        }
        value => value.clone(),
    }
}

/// Everything that differs, so that one run shows all of it.
#[derive(Default)]
struct Differences(Vec<String>);

impl Differences {
    fn compare(&mut self, what: &str, case: &Value, ours: &Value, theirs: &Value) {
        if ours != theirs {
            self.0.push(format!("{what} of {}\n  ours   {ours}\n  theirs {theirs}", small(&case["Query"])));
        }
    }
}

impl Drop for Differences {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(self.0.is_empty(), "{} differ:\n{}", self.0.len(), self.0.join("\n"));
        }
    }
}

fn each_file(kind: &str, test: impl Fn(&Page, &Value, &mut Differences) + Sync) {
    std::thread::scope(|scope| {
        for name in ["er", "er_mod", "er_odd", "ds3", "ds3_mod", "ds3_odd", "sdt", "sdt_mod", "sdt_odd"] {
            let test = &test;
            scope.spawn(move || {
                let (page, cases) = cases(name);
                let mut differences = Differences::default();
                for case in cases[kind].as_array().unwrap() {
                    test(&page, case, &mut differences);
                }
            });
        }
    });
}

#[test]
fn variable_assignment_plans_as_the_csharp_app() {
    each_file("Assign", |page, case, differences| {
        let (found, rows) = find(page, "Assign", small(&case["Query"]));
        differences.compare("matches", case, &json!(rows), &case["Matches"]);
        if rows.is_empty() {
            return;
        }
        let choices: Value = page.0.call("behavior/assign/choices", json!({ "view": 0 })).unwrap();
        let member =
            |m: &Value| format!("{} {} {} {}", text(&m["name"]), text(&m["ty"]), m["count"], text(&m["suggested"]));
        let members: Vec<String> = choices["members"].as_array().unwrap().iter().map(member).collect();
        differences.compare("members", case, &json!(members), &case["Members"]);
        let args = json!({ "view": 0, "found": found["id"], "settings": small(&case["Settings"]) });
        let plan: Value = page.0.call("behavior/assign/plan", args).unwrap();
        differences.compare("changes", case, &plan["changes"], &case["Changes"]);
        let rows = page.0.rows("behavior/assign/rows", json!({ "view": 0, "id": plan["id"] }));
        let row = |row: &Value| format!("{}|{}", text(&row["cells"][0]), text(&row["cells"][2]));
        let theirs = |row: &Value| {
            let parts: Vec<_> = text(row).split('|').collect();
            format!("{}|{}", parts[0], parts[2])
        };
        let theirs: Vec<String> = case["Rows"].as_array().unwrap().iter().map(theirs).collect();
        differences.compare("rows", case, &json!(rows.iter().map(row).collect::<Vec<_>>()), &json!(theirs));
        // The detail is a part of a longer text
        for (row, theirs) in rows.iter().zip(case["Rows"].as_array().unwrap()) {
            let detail = text(theirs).split('|').nth(1).unwrap().trim_start_matches("m_");
            if !text(&row["cells"][1]).contains(detail) {
                differences.compare("detail", case, &row["cells"][1], theirs);
            }
        }
    });
}

#[test]
fn mass_edit_plans_as_the_csharp_app() {
    each_file("MassEdit", |page, case, differences| {
        let (found, rows) = find(page, "MassEdit", small(&case["Query"]));
        differences.compare("matches", case, &json!(rows), &case["Matches"]);
        if rows.is_empty() {
            return;
        }
        let fields: Value = page.0.call("behavior/mass-edit/fields", json!({ "view": 0 })).unwrap();
        let field = |f: &Value| format!("{} {} {} {}", text(&f["name"]), text(&f["ty"]), text(&f["kind"]), f["count"]);
        let fields: Vec<String> = fields.as_array().unwrap().iter().map(field).collect();
        differences.compare("fields", case, &json!(fields), &case["Fields"]);
        let args = json!({ "view": 0, "found": found["id"], "steps": small(&case["Steps"]) });
        let plan: Value = page.0.call("behavior/mass-edit/plan", args).unwrap();
        differences.compare("unchanged", case, &plan["unchanged"], &case["Unchanged"]);
        differences.compare("objects", case, &plan["objects"], &case["Objects"]);
        let listed = json!({ "view": 0, "id": plan["id"], "open": [] });
        let theirs = |change: &Value| {
            let parts: Vec<_> = text(change).split('|').collect();
            let bound = if parts[4] == "True" { "  (linked to a variable)" } else { "" };
            format!("{}  {}: {} -> {}{bound}", parts[0], parts[1], parts[2], parts[3])
        };
        let theirs: Vec<String> = case["Changes"].as_array().unwrap().iter().map(theirs).collect();
        let changes = page.0.names("behavior/mass-edit/changes", listed.clone());
        differences.compare("changes", case, &json!(changes), &json!(theirs));
        differences.compare("skips", case, &json!(page.0.names("behavior/mass-edit/skips", listed)), &case["Skips"]);
    });
}

#[test]
fn a_field_is_bound_to_a_variable() {
    let page = Page::new();
    let (found, _) = find(&page, "Assign", json!({ "kind": "Clips", "animation": "a000_0030*" }));
    assert_eq!((&found["count"], &found["files"], &found["isStale"]), (&json!(8), &json!(1), &json!(false)));
    let settings = json!({ "variable": " Swing ", "ty": "VARIABLE_TYPE_REAL", "initial": 1.5, "create": true,
        "member": "playbackSpeed", "replace": false });
    let args = json!({ "view": 0, "found": found["id"], "settings": settings });
    let plan: Value = page.0.call("behavior/assign/plan", args.clone()).unwrap();
    assert_eq!(plan["files"][0]["variable"], "Swing (VARIABLE_TYPE_REAL) will be created.");
    let apply = json!({ "view": 0, "plan": plan["id"] });
    let done: Value = page.0.call("behavior/assign/apply", apply.clone()).unwrap();
    assert!(text(&done["text"]).starts_with("Linked 8 object(s) in 1 file(s) to Swing"), "{done}");
    assert_eq!(done["errors"], json!([]));
    assert!(page.cells("Variables", json!({}), 1).contains(&"Swing".to_owned()));
    // What was found is of the file as it was
    assert_eq!(found_by(&page, "Assign")["isStale"], true);
    page.0.call::<Value>("behavior/assign/plan", args).unwrap_err();
    page.0.call::<Value>("behavior/assign/apply", apply).unwrap_err();
    // It's one step
    page.undo();
    assert!(!page.cells("Variables", json!({}), 1).contains(&"Swing".to_owned()));
}

#[test]
fn steps_change_all_that_was_found() {
    let page = Page::new();
    let query = json!({ "kind": "All", "class": "clipgenerator", "inBinder": true });
    let (found, rows) = find(&page, "MassEdit", query);
    assert!(rows.len() > 20);
    let step = json!({ "field": "playbackSpeed", "operator": "MultiplyBy", "value": "3", "value2": "" });
    let args = json!({ "view": 0, "found": found["id"], "steps": [step] });
    let plan: Value = page.0.call("behavior/mass-edit/plan", args).unwrap();
    assert_eq!(plan["objects"], rows.len());
    let apply = json!({ "view": 0, "plan": plan["id"] });
    let done: Value = page.0.call("behavior/mass-edit/apply", apply).unwrap();
    assert_eq!(done, json!({ "objects": rows.len(), "files": 1 }));
    let fast = json!({ "conditions": [{ "field": "m_playbackSpeed", "comparison": "Equals", "value": "3" }] });
    // One of them stands still
    assert_eq!(find(&page, "MassEdit", fast.clone()).1.len(), rows.len() - 1);
    page.undo();
    assert_eq!(find(&page, "MassEdit", fast).1.len(), 0);
    page.0.call::<()>("behavior/edit/forget", json!({ "view": 0, "tool": "MassEdit" })).unwrap();
    assert_eq!(found_by(&page, "MassEdit"), Value::Null);
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}
