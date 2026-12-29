//! Exercise the properties panel through the same C# placement fixtures
//! as the authoring and preview engines.
use super::*;
use sb_contract::list::SelectMode;
use serde_json::Value as Json;

fn section(world: &World, object: u32) -> Json {
    world.edit(|project| select(project, 0, &[object], SelectMode::Replace));
    world.call("map/properties/related", json!({ "view": 0, "object": object })).unwrap()
}

fn change(world: &World, info: &Json, edit: Json) -> Result<Json> {
    world.call("map/properties/connection", json!({ "stamp": info["stamp"], "change": edit }))
}

#[test]
fn property_connects_show_limits_and_reject_a_stale_fit() {
    let world = World::new(ProjectType::ER, &[(CONNECTED, &msb("connects"))], &[]);
    world.open(CONNECTED);
    let collision = world.object(CONNECTED, "h000000_0000");
    let connect = world.object(CONNECTED, "h000000_0001");
    let details = section(&world, connect);
    let row = &details["connection"];
    assert_eq!(row["collision"], collision);
    assert_eq!(row["destination"]["name"], "m60_30_38_00");
    assert_eq!(row["destination"]["exists"], false);
    assert_eq!(row["groups"], 54);
    assert_eq!(row["loadLevel"], 23);
    assert_eq!(row["loadProblem"], true);
    assert_eq!(row["maxAreas"], 4);
    assert_eq!(row["maxTargets"], 16);
    assert_eq!(row["mismatch"], true);
    let owner = section(&world, collision);
    assert!(change(&world, &details, json!({"kind":"Match"})).is_err());
    let rows = owner["collision"]["connections"].as_array().unwrap();
    assert!(rows.iter().any(|c| c["object"] == connect && c["mismatch"] == true));
    change(&world, &owner, json!({"kind":"MatchAll"})).unwrap();
    let fitted = section(&world, collision);
    assert!(fitted["collision"]["connections"].as_array().unwrap().iter().all(|c| c["mismatch"] == false));
    // Even when the property target hasn't changed, a save, edit or undo
    // can invalidate a list of matches or a new connect's name.
    world.edit(|project| project.undo(history(0)));
    assert!(change(&world, &fitted, json!({"kind":"MatchAll"})).is_err());
    let details = section(&world, connect);
    assert_eq!(details["connection"]["mismatch"], true);
    change(&world, &details, json!({"kind":"Match"})).unwrap();
    assert_eq!(section(&world, connect)["connection"]["mismatch"], false);
}

#[test]
fn property_connect_creation_and_loaded_map_identity() {
    let target = "m60_41_38_00";
    let world = World::new(ProjectType::ER, &[(CONNECTED, &msb("connects")), (target, &msb("connects"))], &[]);
    world.open(CONNECTED);
    let owner = section(&world, world.object(CONNECTED, "h000000_0000"));
    let check = |name| {
        world.call("map/properties/connection-target", json!({ "stamp": owner["stamp"], "name": name })).unwrap()
    };
    assert!(check("m60_X")["problem"].is_string());
    assert!(change(&world, &owner, json!({"kind":"Create", "name":"m60_X"})).is_err());
    assert_eq!(check(target)["destination"]["exists"], true);
    let made = change(&world, &owner, json!({"kind":"Create", "name":target})).unwrap();
    let object = u32::try_from(made["object"].as_u64().unwrap()).unwrap();
    let info = section(&world, object);
    assert_eq!(info["connection"]["destination"]["name"], target);
    assert!(info["connection"]["reciprocal"].is_null());
    change(&world, &info, json!({"kind":"Load"})).unwrap();
    world.finish_loads();
    assert!(change(&world, &info, json!({"kind":"Match"})).is_err());
    let loaded = section(&world, object);
    assert_eq!(loaded["connection"]["destination"]["loaded"], 0);
    // Rendering has not loaded a collision mesh. A synthetic candidate
    // from marker bounds would copy the wrong draw groups.
    assert!(loaded["connection"]["reciprocal"].is_object());
    assert!(loaded["connection"]["reciprocal"]["candidates"].is_null());
    let bogus = world.object(target, "h000000_0000");
    for kind in ["Copy", "Return"] {
        assert!(change(&world, &loaded, json!({"kind":kind,"collision":bogus})).is_err());
    }
}

#[test]
fn property_small_bases_group_variations_and_preview_without_editing() {
    let cases: BaseCases = fixture("small_bases");
    let world = world_with_bases(&cases);
    world.open(TILE);
    world.open(SMALL);
    let region = world.object(TILE, "attach/0");
    let info = section(&world, region);
    let groups = info["bases"].as_array().unwrap();
    assert_eq!(groups[0], json!({"base":"m44_01_00_00","alias":"Camp","variation":1,"patterns":3,"placed":false}));
    assert_eq!(groups.iter().filter(|group| group["base"] == SMALL).count(), 3);
    let apply = |stamp: &Json, variation, reset| {
        world.call(
            "map/properties/base",
            json!({ "stamp": stamp, "base": SMALL, "variation": variation, "reset": reset }),
        )
    };
    assert!(apply(&info["stamp"], 19, false).is_err());
    apply(&info["stamp"], 2, false).unwrap();
    let opened = section(&world, region);
    let placed = opened["bases"].as_array().unwrap().iter().filter(|group| group["base"] == SMALL);
    assert!(placed.clone().all(|entry| entry["placed"] == true));
    assert!(apply(&info["stamp"], 2, false).is_err());
    let options = world.read(|project| Ok(ed_map::visibility::info(project, 0)?.options));
    assert!(options.enabled);
    assert_eq!(options.variations[SMALL], 2);
    apply(&opened["stamp"], 2, true).unwrap();
    assert!(world.read(|project| Ok(placed_bases(project)?.is_empty())));
}
