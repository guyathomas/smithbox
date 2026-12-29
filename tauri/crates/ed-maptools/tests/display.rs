//! View masks, inheritance, stale edits and grouped collision-based history.
mod support;

use sb_contract::ProjectType;
use serde_json::{json, Value};
use std::fs;
use support::{World, MAP};

fn page(w: &World) -> Value {
    w.call("map/display/page", json!(0))
}
fn send(w: &World, action: Value) -> Value {
    w.call("map/display/action", json!({"view":0,"action":action,"stamp":page(w)["stamp"]}))
}
fn pick(w: &World, name: &str) {
    let map = w.call("map/selection/groups", json!({"view":0}))["map"].clone();
    w.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":[format!("name:{name}")]}));
}

#[test]
fn inherited_groups_edit_the_owner_once_and_undo_as_one_step() {
    let w = World::new();
    w.open(&[MAP]);
    pick(&w, "c1000_9000");
    let initial = page(&w);
    let row = &initial["selected"][0];
    assert_eq!(row["inherited"], true, "{row}");
    assert!(row["owner"].as_str().unwrap().starts_with("h000100"));
    let on = row["draw"][0].as_u64().unwrap() & (1 << 31) == 0;
    let paint = json!({"kind":"Set","bits":[31,35],"column":0,"enabled":on});
    assert_eq!(send(&w, paint.clone())["changed"], true);
    let modified = page(&w);
    assert_ne!(row["draw"], modified["selected"][0]["draw"]);
    assert_eq!(send(&w, paint.clone())["changed"], false);
    assert!(w.try_call("map/display/action", json!({"view":0,"stamp":initial["stamp"],"action":paint})).is_err());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(page(&w)["selected"][0]["draw"], row["draw"]);
    w.call("edit/redo", json!({"editor":"map","view":0}));
    assert_eq!(page(&w)["selected"][0]["draw"], modified["selected"][0]["draw"]);
    send(&w, json!({"kind":"ViewFrom","connect":false}));
    assert_eq!(page(&w)["scope"]["collision"], row["owner"]);
    send(&w, json!({"kind":"ShowAll","enabled":false}));
    assert!(page(&w)["scope"].is_null());
    send(&w, json!({"kind":"Selection","replace":true}));
    assert_eq!(page(&w)["shown"], modified["selected"][0]["draw"]);
}

#[test]
fn a_reused_view_slot_never_resurrects_filters_or_pending_operations() {
    let w = World::new();
    let view = w.call("map/open-view", Value::Null);
    let stale = w.call("map/display/page", view.clone())["stamp"].clone();
    let command = json!({"view":view,"stamp":stale,"action":{"kind":"ShowAll","enabled":false}});
    w.call("map/display/action", command.clone());
    let hidden = w.call("map/display/page", view.clone());
    assert_eq!(hidden["shown"][0], 0);
    w.call("map/close-view", json!({"view":view,"answer":null}));
    assert_eq!(w.call("map/open-view", Value::Null), view);
    let fresh = w.call("map/display/page", view);
    assert_eq!(fresh["shown"][0], u32::MAX);
    assert_ne!(fresh["stamp"], stale);
    assert!(w.try_call("map/display/action", command).is_err());
}

#[test]
fn named_masks_survive_reload_but_stale_presets_cannot_overwrite_newer_ones() {
    let w = World::new();
    w.open(&[MAP]);
    let saved = || w.call("map/display/presets", Value::Null);
    let before = saved();
    let store = json!({"kind":"Preset","previous":before,"op":{"kind":"Store","name":"Walkway"}});
    send(&w, json!({"kind":"ShowAll","enabled":false}));
    send(&w, store.clone());
    assert_eq!(saved()["LastUsed"], "Walkway");
    send(&w, json!({"kind":"ShowAll","enabled":true}));
    assert!(w.try_call("map/display/action", json!({"view":0,"action":store,"stamp":null})).is_err());
    send(&w, json!({"kind":"Preset","previous":null,"op":{"kind":"Last"}}));
    assert_eq!(page(&w)["shown"][0], 0);
    send(&w, json!({"kind":"Preset","previous":saved(),"op":{"kind":"Remove","name":"walkway"}}));
    assert_eq!(saved()["Presets"], json!([]));
}

#[test]
fn automatic_assignment_uses_the_collision_world_and_is_undoable() {
    let w = World::with_project(ProjectType::ER, |root| {
        let folder = root.join(format!("map/m10/{MAP}"));
        fs::create_dir_all(&folder).unwrap();
        for file in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/walk")).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), folder.join(file.file_name())).unwrap();
        }
    });
    w.open(&[MAP]);
    pick(&w, "h000100");
    let before = page(&w);
    let task = json!({"stamp":before["stamp"],"map":before["maps"][0][0],"settings":{
        "fill":false,"max_samples":32,"eye_height":2.5,"include_neighbours":true,"max_distance":0,"alternate":true
    }});
    let result = w.call("map/display/auto", task.clone());
    assert_eq!(result["counts"]["samplers"], 1);
    assert_eq!(result["changed"], true);
    assert!(w.try_call("map/display/auto", task).is_err());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(page(&w)["selected"], before["selected"]);
}
