//! The views of a behavior in the Behavior Editor.

mod common;

use common::{elden_ring, World};
use sb_contract::*;
use sb_edit::Edit;
use serde_json::{json, Value};

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-havok/behavior_ui", ed_havok::behavior_ui::register);
}

/// A view with the graph that the enemies share, as the project has it.
struct Page(World);

const OUTLINE: &str = "behavior/outline";

impl Page {
    fn new() -> Self {
        let world = World::of(ProjectType::ER, &elden_ring());
        world.navigate("behavior", &["select", "c2010", "c9997.hkx"]).unwrap();
        world.follow("behavior").unwrap();
        world.task::<()>("behavior/changes/load", json!({ "view": 0 })).unwrap();
        Self(world)
    }

    fn info(&self) -> Value {
        self.0.call("behavior/view/info", json!({ "view": 0 })).unwrap()
    }

    fn selected(&self) -> Value {
        self.0.call("behavior/view/selected", json!({ "view": 0 })).unwrap()
    }

    fn contents(&self, contents: &str) {
        self.0.call::<()>("behavior/contents", json!({ "view": 0, "contents": contents })).unwrap();
    }

    fn outline(&self) -> Vec<Value> {
        self.0.rows(OUTLINE, json!({ "view": 0 }))
    }

    /// The labels of the rows, each with its depth.
    fn tree(&self) -> Vec<String> {
        let line = |row: &Value| format!("{} {}", row["depth"], row["cells"][0].as_str().unwrap());
        self.outline().iter().map(line).collect()
    }

    fn list(&self, contents: &str, more: Value) -> Vec<Value> {
        let source = if matches!(contents, "Events" | "Variables") { "behavior/names" } else { "behavior/objects" };
        self.0.rows(source, args(contents, more))
    }

    fn cells(&self, contents: &str, more: Value, cell: usize) -> Vec<String> {
        let rows = self.list(contents, more);
        rows.iter().map(|row| row["cells"][cell].as_str().unwrap().to_owned()).collect()
    }

    /// Selects a row of a list by its first cell, as a click does.
    fn pick(&self, contents: &str, name: &str, mode: &str) {
        self.contents(contents);
        let source = if matches!(contents, "Events" | "Variables") { "behavior/names" } else { "behavior/objects" };
        self.0.select(source, args(contents, json!({})), name, mode);
    }

    fn uses(&self) -> Vec<Value> {
        self.0.rows("behavior/uses", json!({ "view": 0 })).iter().map(|row| row["cells"].clone()).collect()
    }

    fn show_use(&self, name: &str) {
        self.0.select("behavior/uses", json!({ "view": 0 }), name, "Replace");
    }

    fn navigate(&self, object: &Value) {
        self.0.call::<()>("behavior/navigate", json!({ "view": 0, "object": object })).unwrap();
    }

    fn go(&self, is_forward: bool) {
        self.0.call::<()>("behavior/history", json!({ "view": 0, "isForward": is_forward })).unwrap();
    }

    fn target(&self) -> Value {
        let info: Value = self.0.call("havok/properties/info", json!({ "editor": "behavior", "view": 0 })).unwrap();
        info["target"].clone()
    }

    fn properties(&self, open: &[&str]) -> Vec<Value> {
        let rows: Value = self.0.call("props/rows", json!({ "target": self.target(), "open": open })).unwrap();
        rows["rows"].as_array().unwrap().clone()
    }

    fn edit(&self, edit: Value) {
        let history = json!({ "editor": "behavior", "view": 0 });
        let args = json!({ "target": self.target(), "history": history, "edit": edit });
        self.0.call::<Value>("props/edit", args).unwrap();
    }

    fn undo(&self) {
        let history = HistoryId { editor: "behavior", view: 0 };
        self.0.host.edit_project(self.0.id, |project| project.undo(history).map(drop)).unwrap();
    }
}

fn args(contents: &str, more: Value) -> Value {
    let mut args = json!({ "view": 0, "contents": contents });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    args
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
    assert_eq!(row("W_Move"), json!(["3", "W_Move", "→ Locomotion_SM › Move", ""]));
    assert_eq!(row("W_Idle"), json!(["1", "W_Idle", "x2 uses", ""]));
    assert_eq!(row("FootStep"), json!(["11", "FootStep", "notify x28", ""]));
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
