#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/query", ed_maptools::query::register);
}

mod support;

use serde_json::{json, Value};
use std::fs;
use support::{World, MAP, MSB, OTHER};

fn find(world: &World, scope: &str) -> Value {
    world.call(
        "map/mass/find",
        json!({"view":0,"scope":scope,"filter":{"type":"Enemy","exact":true,
        "conditions":[{"field":"ModelName","value":"c1000","comparison":"Equals"}]}}),
    )
}

fn preview(world: &World, search: &Value, value: &str) -> Value {
    world.call(
        "map/mass/preview",
        json!({"view":0,"search":search["search"],
        "steps":[{"field":"NPCParamID","operator":"Set","value":value,"value2":""}]}),
    )
}

fn apply(search: &Value, preview: &Value) -> Value {
    json!({"view":0,"search":search["search"],"preview":preview["preview"],"write":preview["unopened"],"clearReferences":true})
}

fn query(world: &World, value: &str) -> Value {
    world.call(
        "map/query/find",
        json!({"view":0,"global":false,"limit":100,
        "query":{"field":"NPCParamID","comparison":"Equals","value":value,"exact":true}}),
    )
}

#[test]
fn mass_edit_of_open_maps_is_one_history_step_and_the_query_sees_unsaved_edits() {
    let world = World::new();
    world.open(&[MAP, OTHER]);
    let search = find(&world, "LoadedMaps");
    assert_eq!(search["count"], 2);
    let edit = preview(&world, &search, "6423");
    assert_eq!(edit["changed"], 2);
    assert_eq!(edit["unopened"], json!([]));
    let args = apply(&search, &edit);
    assert_eq!(world.call("map/mass/apply", args.clone())["applied"], 2);
    assert!(world.try_call("map/mass/apply", args).is_err());
    let hits = query(&world, "6423");
    assert_eq!(hits["hits"].as_array().unwrap().len(), 2);
    assert_eq!(hits["hits"][0]["map"], MAP);
    world
        .host
        .edit_project(world.id, |p| {
            ed_map::session::navigate(p, &["propsearch", "NPCParamID", "6423", "selectFirstResult"])
        })
        .unwrap();
    assert_eq!(world.call("map/selection", json!({"view":0}))["objects"][0], hits["hits"][0]["object"]);
    world.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(query(&world, "6423")["hits"], json!([]));
    world.call("edit/redo", json!({"editor":"map","view":0}));
    assert_eq!(query(&world, "6423")["hits"].as_array().unwrap().len(), 2);
}

#[test]
fn changing_the_selection_or_replacing_the_preview_invalidates_the_old_operation() {
    let world = World::new();
    world.open(&[MAP]);
    let initial = find(&world, "SelectedMap");
    let args = |which: &Value| json!({"view":0,"search":which["search"],"start":0,"count":10,"filter":"c1000"});
    let id = world.call("map/mass/matches", args(&initial))["hits"][0]["object"].clone();
    world.call("map/select", json!({"view":0,"objects":[id],"mode":"Replace"}));
    let search = find(&world, "SelectedObjects");
    let first = preview(&world, &search, "461");
    let second = preview(&world, &search, "462");
    assert!(world.try_call("map/mass/apply", apply(&search, &first)).is_err());
    world.call("map/select", json!({"view":0,"objects":[],"mode":"Replace"}));
    assert!(world.try_call("map/mass/apply", apply(&search, &second)).is_err());
    assert_eq!(query(&world, "462")["hits"], json!([]));
}

#[test]
fn only_the_closed_maps_explicitly_reviewed_are_written_and_can_be_reloaded() {
    let world = World::new();
    world.open(&[MAP]);
    let search = find(&world, "AllMaps");
    assert_eq!(search["count"], 2);
    let plan = preview(&world, &search, "42317");
    assert_eq!(plan["unopened"], json!([OTHER]));
    let path = |map: &str| world.folder.join(format!("project/map/mapstudio/{map}.msb.dcx"));
    let mut refused = apply(&search, &plan);
    refused["write"] = json!([]);
    assert!(world.try_call("map/mass/apply", refused).is_err());
    assert_eq!(fs::read(path(OTHER)).unwrap(), MSB);
    let result = world.call("map/mass/apply", apply(&search, &plan));
    assert_eq!(result["failed"], json!([]));
    assert_eq!(result["applied"], 2);
    assert_eq!(result["written"], json!([OTHER]));
    assert_ne!(fs::read(path(OTHER)).unwrap(), MSB);
    assert_eq!(fs::read(path(MAP)).unwrap(), MSB);
    world.call("edit/undo", json!({"editor":"map","view":0}));
    world.open(&[OTHER]);
    let hits = query(&world, "42317");
    assert_eq!(hits["hits"].as_array().unwrap().len(), 1);
    assert_eq!(hits["hits"][0]["map"], OTHER);
}

fn first(world: &World, search: &Value) -> Value {
    let answer =
        world.call("map/mass/matches", json!({"view":0,"search":search["search"],"filter":"","start":0,"count":1}));
    answer["hits"][0]["object"].clone()
}

#[test]
fn renamed_and_replaced_entities_cannot_be_deleted_or_edited_by_a_stale_preview() {
    let world = World::new();
    world.open(&[MAP]);
    let search = find(&world, "LoadedMaps");
    let id = first(&world, &search);
    let removal = world.call("map/mass/preview", json!({"view":0,"search":search["search"],"steps":null}));
    world.call("map/object/rename", json!({"objects":[id],"name":"c1000_7999"}));
    let result = world.call("map/mass/apply", apply(&search, &removal));
    assert_eq!(result["stale"], 1);
    assert_eq!(result["applied"], 0);
    world.call("edit/undo", json!({"editor":"map","view":0}));
    let search = find(&world, "LoadedMaps");
    let change = preview(&world, &search, "98876");
    world.call("map/object/duplicate", json!({"objects":[id],"map":null,"node":null,"group":false}));
    let copy = world.call("map/selection", json!({"view":0}))["objects"][0].clone();
    assert_ne!(id, copy);
    world.call("map/object/delete", json!({"objects":[id],"clearReferences":true}));
    world.call("map/object/rename", json!({"objects":[copy],"name":"c1000_9000"}));
    let result = world.call("map/mass/apply", apply(&search, &change));
    assert_eq!(result["stale"], 1);
    assert_eq!(result["applied"], 0);
    assert_eq!(query(&world, "98876")["hits"], json!([]));
}

#[test]
fn random_preview_is_the_value_applied_and_a_later_manual_edit_takes_precedence() {
    let world = World::new();
    world.open(&[MAP]);
    let search = find(&world, "LoadedMaps");
    let change = world.call(
        "map/mass/preview",
        json!({"view":0,"search":search["search"],
        "steps":[{"field":"NPCParamID","operator":"SetRandom","value":"32","value2":"81"}]}),
    );
    let rows = world.call(
        "map/mass/changes",
        json!({"view":0,"search":search["search"],"preview":change["preview"],"start":0,"count":50,"skipped":false}),
    );
    let value = rows[0]["new"].as_str().unwrap();
    assert!((32..=81).contains(&value.parse::<u32>().unwrap()));
    assert_eq!(world.call("map/mass/apply", apply(&search, &change))["applied"], 1);
    assert_eq!(query(&world, value)["hits"].as_array().unwrap().len(), 1);
    let search = find(&world, "LoadedMaps");
    let change = preview(&world, &search, "623");
    let target = first(&world, &search);
    let map = world.call("map/data/info", json!({"view":0}))["map"].clone();
    world.call("map/data/set", json!({"view":0,"map":map,"objects":[target],"path":"NPCParamID","text":"742"}));
    assert_eq!(world.call("map/mass/apply", apply(&search, &change))["stale"], 1);
    assert_eq!(query(&world, "742")["hits"][0]["object"], target);
}
