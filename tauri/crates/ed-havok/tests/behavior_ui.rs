//! The views of a behavior in the Behavior Editor.

mod common;

use common::page::{Page, OUTLINE};
use sb_contract::*;
use serde_json::{json, Value};

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-havok/behavior_ui", ed_havok::behavior_ui::register);
}

#[test]
fn the_outline_opens_down_to_what_is_shown() {
    let page = Page::new();
    assert_eq!(page.tree(), ["0 Behavior", "1 Root_SM"]);
    assert!(page.info()["active"].is_null() && page.selected().is_null());

    page.pick("Clips", "a000_002001_Clip", "Replace");
    let selected = page.selected();
    let names: Vec<_> = selected["path"].as_array().unwrap().iter().map(|crumb| crumb["name"].clone()).collect();
    assert_eq!(names, ["Behavior", "Root_SM", "Locomotion", "Locomotion_SM", "Move", "Move_Blend"]);
    assert_eq!(selected["before"], 0);
    assert_eq!(page.uses().len(), 1);
    page.navigate(&selected["object"]);
    let info = page.info();
    assert_eq!((&info["contents"], &info["jumps"]), (&json!("Outline"), &json!(1)));
    let rows = page.outline();
    let active: Vec<_> = rows.iter().filter(|row| row["active"] == true).collect();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0]["id"], info["active"]);
    assert!(active[0]["cells"][0].as_str().unwrap().starts_with("a000_002001"));
    assert_eq!(active[0]["depth"], 6);

    // What isn't a node shows the one above it
    page.pick("Modifiers", "Twist", "Replace");
    assert_eq!(page.selected()["heldBy"], "Held by Modifiers, in Turn_Modifier");
    page.navigate(&page.selected()["object"]);
    assert!(page.selected()["label"].as_str().unwrap().starts_with("Turn_Modifier"));

    // Closing a row of the way hides it, but it stays selected
    let turn = page.outline().iter().find(|row| row["cells"][0] == "Turn  [id 2]").unwrap()["id"].clone();
    page.0.call::<()>("behavior/outline/open", json!({ "view": 0, "row": turn, "open": false })).unwrap();
    assert!(!page.tree().iter().any(|row| row.contains("Turn_Modifier")));
    assert!(page.selected()["label"].as_str().unwrap().starts_with("Turn_Modifier"));
}

#[test]
fn the_outline_remembers_where_one_was() {
    let page = Page::new();
    let click = |name: &str| page.0.select(OUTLINE, json!({ "view": 0, "text": "e" }), name, "Replace");
    let label = || page.selected()["label"].as_str().unwrap_or_default().to_owned();
    for name in ["Root_SM", "Idle  [id 0]", "Event_SM"] {
        click(name);
    }
    assert_eq!(page.info()["jumps"], 0, "a click stays where it is");
    page.go(false);
    page.go(false);
    assert_eq!(label(), "Root_SM");
    let info = page.info();
    assert_eq!((&info["canGoBack"], &info["canGoForward"]), (&json!(false), &json!(true)));
    page.go(false);
    assert_eq!(label(), "Root_SM");
    page.go(true);
    assert_eq!(label(), "Idle  [id 0]");
    assert!(page.tree().contains(&"4 Idle  [id 0]".to_owned()), "it is opened again");
    click("Move  [id 1]");
    assert_eq!(page.info()["canGoForward"], false);
    page.go(false);
    assert_eq!(label(), "Idle  [id 0]");
}

#[test]
fn modifiers_are_shown_when_asked() {
    let page = Page::new();
    page.pick("Modifiers", "LookAt", "Replace");
    let object = page.selected()["object"].clone();
    page.0.call::<()>("behavior/show-modifier", json!({ "view": 0, "object": object })).unwrap();
    let tree = page.tree();
    let at = tree.iter().position(|row| row.ends_with(" Turn_Modifier")).unwrap();
    let below: Vec<_> = tree[at..].iter().filter(|row| row.contains("Modifiers") || row.contains("LookAt")).collect();
    assert_eq!(below, ["6 Modifiers", "7 LookAt"]);
    assert_eq!(page.selected()["label"], "LookAt (CustomLookAtTwistModifier)");
    page.0.set(|settings| settings.behavior_editor.BehaviorEditor_Outline_Show_Modifiers = false);
    assert!(!page.tree().iter().any(|row| row.contains("LookAt")));
}

#[test]
fn objects_are_listed_by_their_kind() {
    let page = Page::new();
    let machines = page.cells("StateMachines", json!({}), 0);
    assert_eq!(machines, ["Root_SM", "Locomotion_SM", "Attack_SM", "Event_SM", "Effect_SM"]);
    assert_eq!(page.cells("Clips", json!({ "text": "a020_009000" }), 0), ["a020_009000"]);
    let twist = json!({ "class": "hkbTwistModifier" });
    assert_eq!(page.cells("Modifiers", twist, 0), ["Twist"]);
    assert_eq!(page.cells("Modifiers", json!({ "text": "hkbTwist" }), 0), ["Twist"]);

    let ids = page.cells("Animations", json!({ "sort": "AnimationID" }), 1);
    assert!(ids.is_sorted_by_key(|id| id.parse::<i32>().unwrap()));
    assert_eq!(page.cells("Animations", json!({ "text": "Attack3050  [id" }), 0), ["Attack3050_CMSG"]);
    let shared = page.list("Animations", json!({ "text": "Shared" }));
    assert_eq!(shared[0]["cells"], json!(["Shared", "9000", "OffsetNone", "Turn  [id 2]", "2", "", "", ""]));
    page.0.task::<()>("behavior/animations/reload", json!({ "view": 0 })).unwrap();
    let shared = page.list("Animations", json!({ "text": "Shared", "missing": true }));
    assert_eq!(shared[0]["cells"], json!(["Shared", "9000", "OffsetNone", "Turn  [id 2]", "2", "0", "0", ""]));

    let added = page.list("Selectors", json!({ "text": "Attack3050" }));
    assert_eq!(added[0]["vanilla"], "Added");

    page.pick("Clips", "a000_000000", "Replace");
    page.pick("Clips", "a020_000000", "Toggle");
    let is_picked = |row: &Value| row["selected"] == true;
    assert_eq!(page.list("Clips", json!({})).iter().filter(|row| is_picked(row)).count(), 2);
    assert_eq!(page.target()["objects"][0], page.selected()["object"]);
}

#[test]
fn events_say_where_they_lead() {
    let page = Page::new();
    let row = |name: &str| page.list("Events", json!({ "text": name, "exact": true }))[0]["cells"].clone();
    assert_eq!(row("W_Move"), json!(["3", "W_Move", "→ Locomotion_SM › Move", "", ""]));
    assert_eq!(row("W_Idle"), json!(["1", "W_Idle", "x2 uses", "", ""]));
    assert_eq!(row("FootStep"), json!(["11", "FootStep", "notify x28", "", ""]));
    let double = page.cells("Events", json!({ "events": "Duplicates" }), 0);
    assert_eq!(double, ["6", "8", "10"]);
    let (used, unused) = (json!({ "events": "Used" }), json!({ "events": "Unused" }));
    let count = |more: Value| page.list("Events", more).len();
    assert_eq!(count(used) + count(unused), count(json!({})));
    assert!(page.cells("Events", json!({ "text": "Attack3003" }), 1).contains(&"W_Attack3003".to_owned()));

    page.pick("Events", "3", "Replace");
    page.pick("Events", "1", "Toggle");
    let selected = page.selected();
    assert_eq!(selected["label"], "1: W_Idle");
    assert_eq!(selected["names"], json!(["W_Idle", "W_Move"]));
    assert_eq!(selected["uses"], 2);
    let uses = page.uses();
    assert_eq!(uses.len(), 2);
    let transition = uses.iter().find(|cells| cells[3] == "1").unwrap();
    assert_eq!(transition[2], "m_eventId");
    println!("L= {uses:?}");
    page.show_use(transition[0].as_str().unwrap());
    let (_, to) = transition[1].as_str().unwrap().split_once(" → ").unwrap();
    assert!(page.selected()["label"].as_str().unwrap().starts_with(to), "{to}");
}

#[test]
fn an_event_is_renamed_and_the_undo_leaves_the_list() {
    let page = Page::new();
    page.0.navigate("behavior", &["event", "3"]).unwrap();
    assert_eq!(page.info()["contents"], "Events");
    let rows = page.properties(&[]);
    let paths: Vec<_> = rows.iter().map(|row| row["path"].as_str().unwrap()).collect();
    assert_eq!(paths[..3], ["name", "index", "info"]);
    assert!(paths[3].starts_with("info.m_") && rows[3]["depth"] == 1);
    assert_eq!(page.properties(&["info"]).len(), 3);

    page.edit(json!({ "kind": "Set", "path": "name", "text": ["W_Walk"] }));
    assert_eq!(page.selected()["label"], "3: W_Walk");
    page.undo();
    assert_eq!(page.selected()["label"], "3: W_Move");
    page.edit(json!({ "kind": "Set", "path": paths[3], "text": ["2"] }));
    assert_eq!(page.properties(&[])[3]["cells"][0]["text"], json!(["2"]));

    let missing = page.0.navigate("behavior", &["event", "999"]).unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[test]
fn a_variable_has_its_kind_and_what_is_bound_to_it() {
    let page = Page::new();
    page.0.navigate("behavior", &["variable", "0"]).unwrap();
    let rows = page.properties(&[]);
    let top: Vec<_> = rows.iter().filter(|row| row["depth"] == 0).map(|row| row["path"].clone()).collect();
    assert_eq!(top, ["name", "info", "bounds", "value"]);
    let bound = (0..page.list("Variables", json!({})).len()).find_map(|index| {
        page.0.navigate("behavior", &["variable", &index.to_string()]).unwrap();
        page.uses().first().cloned()
    });
    let bound = bound.expect("a variable is used");
    page.show_use(bound[0].as_str().unwrap());
    assert_eq!(page.info()["contents"], "Outline");
}

#[test]
fn a_step_shows_what_it_changed() {
    let page = Page::new();
    page.pick("Clips", "a000_000000", "Replace");
    let clip = page.selected()["object"].clone();
    let editor = page.0.host.shared.editor("behavior").unwrap().clone();
    let reveal = |object: &Value| {
        let object = object.as_u64().unwrap() as u32;
        page.0.host.edit_project(page.0.id, |project| {
            editor.reveal(project, 0, &[object]);
            Ok(())
        })
    };
    // From another list it is shown in the outline, and from its own in there
    page.contents("Events");
    reveal(&clip).unwrap();
    assert_eq!(page.info()["contents"], "Outline");
    assert_eq!(page.selected()["object"], clip);
    page.pick("Clips", "a020_000000", "Replace");
    reveal(&clip).unwrap();
    assert_eq!((&page.info()["contents"], &page.selected()["object"]), (&json!("Clips"), &clip));
    // All objects have the other tree
    page.contents("Objects");
    reveal(&clip).unwrap();
    assert!(page.selected().is_null());
    assert_eq!(page.target()["objects"][0], clip);
}

#[test]
fn other_files_have_no_such_views() {
    let page = Page::new();
    page.0.navigate("behavior", &["select", "c2010", "c2010.hkx"]).unwrap();
    page.0.follow("behavior").unwrap();
    assert!(page.info().is_null() == page.outline().is_empty());
}

fn view_of_graph(page: &Page) -> Value {
    page.0.call("behavior/graph/view", json!({ "view": 0 })).unwrap()
}

fn graph_of(page: &Page, machine: &Value) -> Value {
    page.0.call("behavior/graph", json!({ "view": 0, "machine": machine })).unwrap()
}

/// The state machine that the graph shows, with the ones above it.
fn machines(page: &Page) -> Vec<String> {
    let view = view_of_graph(page);
    let path = view["path"].as_array().unwrap().iter().chain([&view["machine"]]);
    path.map(|crumb| crumb["name"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_graph_follows_the_selection() {
    let page = Page::new();
    // Until something is selected, it is the first one of the file
    assert_eq!(view_of_graph(&page)["follows"], true);
    page.pick("Clips", "a000_002001_Clip", "Replace");
    assert_eq!(machines(&page), ["Root_SM", "Locomotion_SM"]);
    // An event is in no state machine: then it is that of the outline
    page.pick("Events", "1", "Replace");
    assert_eq!(machines(&page), ["Root_SM"]);
    page.pick("Clips", "a000_002001_Clip", "Replace");

    let above = view_of_graph(&page)["path"][0]["object"].clone();
    let open = |machine: &Value| {
        page.0.call::<()>("behavior/graph/open", json!({ "view": 0, "machine": machine })).unwrap();
    };
    open(&above);
    let view = view_of_graph(&page);
    assert_eq!((&view["follows"], &view["canGoBack"]), (&json!(false), &json!(true)));
    let states = graph_of(&page, &above)["states"].as_array().unwrap().clone();
    let nested = states.iter().find(|state| state["name"] == "Locomotion").unwrap();
    open(&nested["machine"]);
    assert_eq!(machines(&page), ["Root_SM", "Locomotion_SM"]);
    page.0.call::<()>("behavior/graph/back", json!({ "view": 0 })).unwrap();
    assert_eq!(machines(&page), ["Root_SM"]);
    // What is selected doesn't matter any more
    page.pick("Clips", "a000_002001_Clip", "Replace");
    assert_eq!(machines(&page), ["Root_SM"]);
    page.0.call::<()>("behavior/graph/follow", json!({ "view": 0, "follows": true })).unwrap();
    assert_eq!(machines(&page), ["Root_SM", "Locomotion_SM"]);
}

#[test]
fn the_properties_are_those_of_the_graph() {
    let page = Page::new();
    page.pick("Clips", "a000_002001_Clip", "Replace");
    let machine = view_of_graph(&page)["machine"]["object"].clone();
    let graph = graph_of(&page, &machine);
    let select = |state: &Value, transitions: &[Value]| {
        let args = json!({ "view": 0, "state": state, "transitions": transitions });
        page.0.call::<()>("behavior/graph/select", args).unwrap();
    };
    let edited = || page.0.call::<Value>("behavior/view/edited", json!({ "view": 0 })).unwrap();

    let state = &graph["states"][0]["object"];
    select(state, &[]);
    assert_eq!((&view_of_graph(&page)["state"], &edited()["object"]), (state, state));
    // The Contents window goes on with its own
    assert!(page.selected()["label"].as_str().unwrap().starts_with("a000_002001"));

    let link = &graph["links"][0];
    let transitions: Vec<_> =
        link["transitions"].as_array().unwrap().iter().map(|transition| transition["object"].clone()).collect();
    select(&Value::Null, &transitions);
    assert_eq!(view_of_graph(&page)["transitions"], json!(transitions));
    assert_eq!(page.target()["objects"], json!(transitions));
    let field = || {
        let rows = page.properties(&[]);
        rows.iter().find(|row| row["path"] == "0.m_priority").unwrap()["cells"][0]["text"][0].clone()
    };
    let before = field();
    page.edit(json!({ "kind": "Set", "path": "0.m_priority", "text": ["7"] }));
    assert_eq!(field(), "7");
    page.undo();
    assert_eq!(field(), before);

    select(&Value::Null, &[]);
    assert_eq!(edited(), page.selected());
    select(state, &[]);
    page.pick("Clips", "a000_002001_Clip", "Replace");
    assert_eq!(edited(), page.selected());
}
