//! What the menus and dialogs of the Behavior Editor do.

mod common;

use common::page::Page;
use sb_contract::*;
use serde_json::{json, Value};

/// The lines of a dialog as a reader sees them.
fn lines(form: &Value) -> Vec<String> {
    let line = |item: &Value| {
        let text = |key: &str| item[key].as_str().unwrap_or_default().to_owned();
        match item["kind"].as_str().unwrap() {
            "Heading" => format!("# {}", text("text")),
            "Text" => format!("{}{}", "  ".repeat(item["depth"].as_u64().unwrap() as usize), text("text")),
            "Field" => format!("{} = {}", text("label"), text("value")),
            "Check" => format!("[{}] {}", if item["value"] == true { "x" } else { " " }, text("label")),
            _ => format!("{} {} of {}", text("label"), item["ticked"], item["names"]),
        }
    };
    form["items"].as_array().unwrap().iter().map(line).collect()
}

impl Page {
    fn form(&self, form: &Value, values: Value) -> Value {
        self.0.call("behavior/form", json!({ "view": 0, "form": form, "values": values })).unwrap()
    }

    fn apply(&self, form: &Value, values: Value) -> Result<()> {
        self.0.task("behavior/form/apply", json!({ "view": 0, "form": form, "values": values }))
    }

    fn act(&self, action: Value) -> Result<()> {
        self.0.task("behavior/do", json!({ "view": 0, "action": action }))
    }

    /// Picks an object of a list and gives its id.
    fn object(&self, contents: &str, name: &str) -> Value {
        self.pick(contents, name, "Replace");
        self.selected()["picked"][0].clone()
    }

    /// The id of one of the objects above another.
    fn above(&self, contents: &str, name: &str, above: &str) -> Value {
        self.object(contents, name);
        let path = self.selected()["path"].clone();
        path.as_array().unwrap().iter().find(|crumb| crumb["name"] == above).unwrap()["object"].clone()
    }

    fn label(&self) -> String {
        self.selected()["label"].as_str().unwrap().to_owned()
    }
}

#[test]
fn a_clip_is_added_to_a_selector_for_a_category() {
    let page = Page::new();
    let selector = page.object("Selectors", "Attack3050_CMSG");
    let form = json!({ "kind": "AddAnimation", "selector": selector });
    let shown = page.form(&form, json!({}));
    assert_eq!((&shown["title"], &shown["canApply"]), (&json!("Add Animation"), &json!(true)));
    let of = "Selector: Attack3050_CMSG  [anim 3050]";
    let used = "Categories this selector plays (2): 0, 20";
    assert_eq!(lines(&shown), [of, "Category = 21", used, "New clip: a021_003050"]);

    let taken = page.form(&form, json!({ "category": ["20"] }));
    let offer = taken["items"].as_array().unwrap().iter().find(|item| item["offer"].is_object()).unwrap();
    assert_eq!((&offer["tone"], &offer["offer"]["value"]), (&json!("Warning"), &json!("21")));
    let wrong = page.form(&form, json!({ "category": ["x"] }));
    assert!(wrong["items"][1]["error"].is_string() && wrong["items"][1]["value"] == "x");
    assert_eq!(page.apply(&form, json!({ "category": ["x"] })).unwrap_err().code, ErrorCode::Refused);

    page.0.task::<()>("behavior/animations/reload", json!({ "view": 0 })).unwrap();
    assert!(lines(&page.form(&form, json!({}))).last().unwrap().contains("  ·  "));

    page.apply(&form, json!({})).unwrap();
    assert!(page.label().starts_with("a021_003050"), "{}", page.label());
    assert_eq!(page.info()["contents"], "Outline");
    page.undo();
    assert!(page.list("Clips", json!({ "text": "a021_003050" })).is_empty());
}

#[test]
fn copies_go_where_the_first_one_is() {
    let page = Page::new();
    let selector = page.object("Selectors", "Attack3050_CMSG");
    let form = json!({ "kind": "Duplicate", "object": selector });
    let shown = page.form(&form, json!({}));
    assert_eq!(shown["title"], "Duplicate Selector");
    let shown = lines(&shown);
    for line in ["Name = Attack3050_CMSG_Copy", "Animation ID = 3050", "New state name = Attack3050_Copy"] {
        assert!(shown.contains(&line.to_owned()), "{line} in {shown:?}");
    }
    page.apply(&form, json!({ "name": ["Fresh"], "animation": ["3060"] })).unwrap();
    // The list has it, so that is where it is shown
    assert_eq!((page.label().as_str(), &page.info()["contents"]), ("Fresh  [anim 3060]", &json!("Selectors")));

    let clip = page.object("Clips", "a020_009000");
    let form = json!({ "kind": "Duplicate", "object": clip });
    assert_eq!(page.form(&form, json!({}))["title"], "Duplicate Clip");
    page.apply(&form, json!({ "category": ["30"] })).unwrap();
    assert!(page.label().starts_with("a030_009000"));
}

#[test]
fn states_are_copied_joined_and_made_new() {
    let page = Page::new();
    let state = page.above("Clips", "a000_002001_Clip", "Move");
    page.apply(&json!({ "kind": "CloneState", "state": state }), json!({ "name": ["Walk"] })).unwrap();
    assert_eq!(page.label(), "Walk  [id 3]");

    let form = json!({ "kind": "AddTransition", "machine": null, "from": state, "to": null });
    let shown = page.form(&form, json!({}));
    let field = |key: &str| {
        let items = shown["items"].as_array().unwrap();
        items.iter().find(|item| item["key"] == key).unwrap_or_else(|| panic!("{key}")).clone()
    };
    assert_eq!(field("from")["value"], state.to_string());
    assert_eq!(field("from")["input"]["options"].as_array().unwrap().len(), 5);
    assert_eq!(field("event")["input"]["of"], "Events");
    let names: Vec<Value> = page.0.call("behavior/form/names", json!({ "view": 0, "names": "Events" })).unwrap();
    assert_eq!(names[3], json!({ "value": "3", "label": "3: W_Move" }));
    // Without an event
    assert_eq!(page.apply(&form, json!({})).unwrap_err().code, ErrorCode::Refused);
    let count = page.list("Events", json!({})).len();
    page.apply(&form, json!({ "new-event": ["1"], "event-name": ["W_Stop"], "from": ["-1"] })).unwrap();
    assert!(page.label().starts_with("Locomotion_SM"), "{}", page.label());
    let added = page.list("Events", json!({ "text": "W_Stop" }));
    assert_eq!(added[0]["cells"], json!([count.to_string(), "W_Stop", "→ Locomotion_SM › Idle", "", ""]));

    let selector = page.object("Selectors", "Attack3050_CMSG");
    let form = json!({ "kind": "NewAction", "object": selector });
    assert!(lines(&page.form(&form, json!({}))).contains(&"Name of the event = W_Attack3050_New".to_owned()));
    // The name of the event follows that of the state
    let named = json!({ "state": ["Roar"], "animation": ["3070"] });
    let shown = lines(&page.form(&form, named.clone()));
    assert!(shown.contains(&"Name of the event = W_Roar".to_owned()), "{shown:?}");
    assert!(shown.iter().any(|line| line.starts_with("a020_003070")));
    page.apply(&form, named).unwrap();
    assert_eq!(page.label(), "Attack3050_CMSG_New  [anim 3070]");
    assert_eq!(page.list("Events", json!({ "text": "W_Roar" })).len(), 1);
    page.undo();
    assert!(page.list("Events", json!({ "text": "W_Roar" })).is_empty());

    let machine = page.object("StateMachines", "Root_SM");
    let shown = page.form(&json!({ "kind": "CloneState", "state": machine }), json!({}));
    assert_eq!(shown["canApply"], false);
}

#[test]
fn a_deletion_says_what_it_takes_away() {
    let page = Page::new();
    page.pick("Selectors", "Attack3050_CMSG", "Replace");
    page.pick("Selectors", "Attack3007_CMSG", "Toggle");
    let picked = page.selected()["picked"].clone();
    assert_eq!(picked.as_array().unwrap().len(), 2);
    let form = json!({ "kind": "Delete", "objects": picked });
    let shown = page.form(&form, json!({}));
    assert_eq!((&shown["title"], &shown["isDeletion"]), (&json!("Delete 2 Selected"), &json!(true)));
    let note = "  State Attack3050  [id 30] is deleted from Attack_SM, with 1 transition(s) into it";
    assert!(lines(&shown).contains(&note.to_owned()), "{:?}", lines(&shown));
    let count = page.list("Selectors", json!({})).len();
    page.apply(&form, json!({})).unwrap();
    assert_eq!(page.list("Selectors", json!({})).len(), count - 2);
    let gone = json!({ "view": 0, "form": form, "values": {} });
    assert!(page.0.call::<Value>("behavior/form", gone).is_err());
    page.undo();
    assert_eq!(page.list("Selectors", json!({})).len(), count);
}

#[test]
fn events_and_variables_come_and_go() {
    let page = Page::new();
    let form = json!({ "kind": "AddEvent" });
    assert_eq!(page.apply(&form, json!({})).unwrap_err().code, ErrorCode::Refused);
    page.apply(&form, json!({ "name": ["W_Test"] })).unwrap();
    assert_eq!((page.label().as_str(), &page.info()["contents"]), ("24: W_Test", &json!("Events")));

    page.pick("Events", "3", "Replace");
    page.pick("Events", "24", "Toggle");
    let form = json!({ "kind": "DeleteEvents", "events": page.selected()["picked"] });
    let shown = page.form(&form, json!({}));
    assert_eq!(shown["title"], "Delete 2 Events");
    page.apply(&form, json!({})).unwrap();
    let left = page.cells("Events", json!({}), 1);
    assert!(!left.contains(&"W_Move".to_owned()) && !left.contains(&"W_Test".to_owned()), "{left:?}");

    page.contents("Variables");
    let count = page.list("Variables", json!({})).len();
    let form = json!({ "kind": "AddVariable" });
    let values = json!({ "name": ["Speed"], "type": ["VARIABLE_TYPE_REAL"], "initial": ["1.5"] });
    assert!(lines(&page.form(&form, values.clone())).contains(&"Initial value = 1.5".to_owned()));
    let vector = page.form(&form, json!({ "type": ["VARIABLE_TYPE_VECTOR4"] }));
    assert!(vector["items"].as_array().unwrap().iter().all(|item| item["key"] != "initial"));
    page.apply(&form, values).unwrap();
    assert_eq!(page.label(), format!("{count}: Speed"));
    let added = page.selected()["picked"][0].clone();
    page.apply(&json!({ "kind": "DuplicateVariable", "variable": added }), json!({})).unwrap();
    assert_eq!(page.label(), format!("{}: Speed_Copy", count + 1));

    let form = json!({ "kind": "DeleteVariable", "variable": added });
    assert_eq!(page.form(&form, json!({}))["isDeletion"], true);
    page.apply(&form, json!({})).unwrap();
    assert_eq!(page.list("Variables", json!({})).len(), count + 1);
}

#[test]
fn a_field_is_bound_to_a_variable() {
    let page = Page::new();
    let clip = page.object("Clips", "a020_009000");
    let form = json!({ "kind": "BindVariable", "object": clip });
    let shown = page.form(&form, json!({}));
    assert_eq!(shown["items"][1]["value"], "startTime");
    assert_eq!(page.apply(&form, json!({})).unwrap_err().code, ErrorCode::Refused);
    page.apply(&form, json!({ "variable": ["0"] })).unwrap();
    let again = lines(&page.form(&form, json!({ "variable": ["0"] })));
    let actions: Value = page.0.call("behavior/actions", json!({ "view": 0, "object": clip })).unwrap();
    let bindings = actions["bindings"].as_array().unwrap();
    assert_eq!(bindings.len(), 1, "{again:?}");
    assert!(bindings[0]["label"].as_str().unwrap().starts_with("startTime"));
    let remove = json!({ "kind": "RemoveBinding", "object": clip, "binding": bindings[0]["object"] });
    page.act(remove).unwrap();
    let actions: Value = page.0.call("behavior/actions", json!({ "view": 0, "object": clip })).unwrap();
    assert_eq!(actions["bindings"], json!([]));
}

#[test]
fn a_use_is_taken_away() {
    let page = Page::new();
    page.object("Clips", "a020_009000");
    assert_eq!(page.uses().len(), 1);
    page.act(json!({ "kind": "Unlink", "row": 1 })).unwrap();
    assert!(page.uses().is_empty());
    page.undo();

    // A transition and a field on events
    page.object("Events", "1");
    let transition = page.uses().iter().position(|cells| cells[3] == "1").unwrap() + 1;
    page.act(json!({ "kind": "Unlink", "row": transition })).unwrap();
    assert_eq!(page.uses().len(), 1);
    page.object("Events", "11");
    let count = page.uses().len();
    let field = page.uses().iter().position(|cells| cells[3] != "1").unwrap() + 1;
    page.act(json!({ "kind": "Unlink", "row": field })).unwrap();
    assert_eq!(page.uses().len(), count - 1);
    assert!(page.act(json!({ "kind": "Unlink", "row": 999 })).is_err());
}

#[test]
fn modifiers_are_switched_copied_and_added() {
    let page = Page::new();
    let twist = page.object("Modifiers", "Twist");
    page.act(json!({ "kind": "EnableModifier", "object": twist, "enabled": false })).unwrap();
    page.act(json!({ "kind": "DuplicateModifier", "object": twist })).unwrap();
    let count = page.list("Modifiers", json!({})).len();
    assert_eq!(page.info()["contents"], "Modifiers");
    let copy = page.selected()["picked"][0].clone();
    assert_ne!(copy, twist);
    page.act(json!({ "kind": "DeleteModifier", "object": copy })).unwrap();
    assert_eq!(page.list("Modifiers", json!({})).len(), count - 1);

    let list = page.object("Modifiers", "Modifiers");
    let actions: Value = page.0.call("behavior/actions", json!({ "view": 0, "object": list })).unwrap();
    let templates = actions["modifiers"].as_array().unwrap();
    let template = templates.iter().find(|template| template["class"] == "hkbTwistModifier").unwrap();
    page.act(json!({ "kind": "AddModifier", "list": list, "template": template["object"] })).unwrap();
    assert_eq!(page.list("Modifiers", json!({})).len(), count);
    // A list is held by a generator
    assert_eq!(page.act(json!({ "kind": "DeleteModifier", "object": list })).unwrap_err().code, ErrorCode::Refused);
}

#[test]
fn what_is_copied_can_be_pasted_in_another_file() {
    let page = Page::new();
    let paste = |target: &Value| page.0.task::<Value>("behavior/paste", json!({ "view": 0, "target": target }));
    assert_eq!(paste(&Value::Null).unwrap_err().code, ErrorCode::Refused);
    let copy =
        |objects: &Value| -> usize { page.0.call("behavior/copy", json!({ "view": 0, "objects": objects })).unwrap() };
    let selector = page.object("Selectors", "Attack3050_CMSG");
    assert_eq!(copy(&json!([selector])), 1);
    let count = page.list("Selectors", json!({})).len();
    assert_eq!(paste(&selector).unwrap(), "Done");
    assert_eq!(page.list("Selectors", json!({})).len(), count + 1);
    assert_ne!(page.selected()["picked"][0], selector);

    let variable = page.object("Variables", "0");
    let variables = page.list("Variables", json!({})).len();
    assert_eq!(copy(&json!([variable])), 1);
    assert_eq!(paste(&Value::Null).unwrap(), "Done");
    assert_eq!(page.list("Variables", json!({})).len(), variables + 1);

    // The original of the project's file has no such event
    let clip = page.object("Clips", "a020_003000");
    let machine = page.object("StateMachines", "Attack_SM");
    assert_eq!(copy(&json!([clip, machine])), 2);
    page.0.navigate("behavior", &["select", "c0000", "c0000.hkx"]).unwrap();
    page.0.follow("behavior").unwrap();
    let target = page.object("StateMachines", "Attack_SM");
    let count = page.list("Clips", json!({})).len();
    assert_eq!(paste(&target).unwrap(), "Asks");
    let form = json!({ "kind": "Paste", "target": target });
    let shown = page.form(&form, json!({}));
    assert_eq!(shown["canApply"], true);
    page.apply(&form, json!({})).unwrap();
    assert!(page.list("Clips", json!({})).len() > count);
}

#[test]
fn clips_are_registered_for_animations_of_a_time_act() {
    let page = Page::new();
    let info =
        |all: bool| -> Value { page.0.call("behavior/registration/info", json!({ "view": 0, "all": all })).unwrap() };
    assert!(info(false).is_null());
    let missing = page.0.navigate("behavior", &["register", "c9999", "3050"]).unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
    page.0.navigate("behavior", &["register", "c2010", "3050,21003050,21009000,x,3050,77777777"]).unwrap();
    page.0.follow("behavior").unwrap();
    assert_eq!(page.info()["isRegistering"], true);
    let about = info(false);
    assert_eq!((&about["character"], &about["animations"]), (&json!("c2010"), &json!(4)));
    assert_eq!(about["files"].as_array().unwrap().len(), 1);

    let list = json!({ "view": 0, "all": false, "registered": true, "noSelector": true });
    let rows = page.0.rows("behavior/registration", list);
    assert_eq!(rows.len(), 4);
    let status: Vec<_> = rows.iter().map(|row| row["cells"][2].as_str().unwrap()).collect();
    assert_eq!(status, ["Registered", "Add", "Add", "No_Selector"]);
    let few = json!({ "view": 0, "all": false, "registered": false, "noSelector": false });
    assert_eq!(page.0.rows("behavior/registration", few).len(), 2);

    let include = json!({ "view": 0, "row": rows[2]["id"], "included": false });
    page.0.call::<()>("behavior/registration/include", include).unwrap();
    assert_eq!(info(false)["clips"], 1);
    page.0.task::<()>("behavior/registration/apply", json!({ "view": 0, "all": false })).unwrap();
    assert_eq!(page.info()["isRegistering"], false);
    assert_eq!(page.list("Clips", json!({ "text": "a021_003050" })).len(), 1);
    assert!(page.list("Clips", json!({ "text": "a021_009000" })).is_empty());

    page.0.navigate("behavior", &["register", "c2010", "3050"]).unwrap();
    page.0.follow("behavior").unwrap();
    let nothing = page.0.task::<()>("behavior/registration/apply", json!({ "view": 0, "all": false }));
    assert_eq!(nothing.unwrap_err().code, ErrorCode::Refused);
    page.0.call::<()>("behavior/registration/close", json!({ "view": 0 })).unwrap();
    assert!(info(false).is_null());
}
