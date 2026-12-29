mod support;
use serde_json::{json, Value};
use support::{World, MAP};

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/selection", ed_maptools::selection::register);
}

fn groups(world: &World) -> Value {
    world.call("map/selection/groups", json!({"view":0}))
}

#[test]
fn expand_by_property_type_model_and_collision_uses_the_current_view() {
    let world = World::new();
    world.open(&[MAP]);
    let map = groups(&world)["map"].clone();
    let expand = |by: &str, commands: &[&str], any: bool| {
        world.call("map/selection/expand", json!({"view":0,"map":map,"by":by,"commands":commands,"any":any}))
    };
    assert_eq!(expand("Commands", &["name:c1000_9000", "prop:ModelName = C1000"], false), 1);
    assert_eq!(expand("Model", &[], false), 1);
    assert_eq!(expand("ReferencedCollision", &[], false), 1);
    assert_eq!(groups(&world)["selected"].as_array().unwrap().len(), 2);
    assert_eq!(expand("Commands", &["h000100"], false), 1);
    assert_eq!(expand("ReferencingParts", &[], false), 1);
    assert_eq!(expand("Commands", &["!name:c0000", "prop:ModelName ~ c100"], false), 1);
    assert_eq!(expand("Type", &[], false), 2);
    assert_eq!(expand("Commands", &["name:c0000", "name:c1000"], true), 2);
    assert!(world
        .try_call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":["prop:Name ??"]}))
        .is_err());
    assert_eq!(groups(&world)["selected"].as_array().unwrap().len(), 2);
}

#[test]
fn group_membership_rename_and_delete_share_history_and_write_the_csharp_file() {
    let world = World::new();
    world.open(&[MAP]);
    let map = groups(&world)["map"].clone();
    let select = |name: &str| {
        world.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":[name]}));
        groups(&world)["selected"].clone()
    };
    let edit = |action: &str, guid: &str, name: &str, objects: Value| {
        world.call(
            "map/selection/group",
            json!({"view":0,"map":map,"action":action,"guid":guid,"name":name,"objects":objects}),
        )
    };
    let one = select("c1000_9000");
    let two = select("c0000_9000");
    let changed = edit("Create", "", "Guards", one.clone());
    assert_eq!(changed["docs"], json!([map]));
    let initial = groups(&world)["groups"][0].clone();
    assert_eq!(initial["objects"], one);
    let id = initial["guid"].as_str().unwrap();
    edit("Add", id, "", two.clone());
    edit("Add", id, "", two);
    assert_eq!(groups(&world)["groups"][0]["objects"].as_array().unwrap().len(), 2);
    edit("Rename", id, "West", json!([]));
    edit("Remove", id, "", one);
    edit("Delete", id, "", json!([]));
    assert_eq!(groups(&world)["groups"], json!([]));
    for _ in 0..3 {
        world.call("edit/undo", json!({"editor":"map","view":0}));
    }
    assert_eq!(groups(&world)["groups"][0]["name"], "Guards");
    world.call("map/save", json!({"maps":[MAP]}));
    let file = world.folder.join("project/.smithbox/MSB/Map Groups.json");
    let saved: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let saved = &saved["List"][MAP]["Groups"][0];
    assert_eq!(saved["GUID"], id);
    assert_eq!(saved["Objects"], json!(["c1000_9000", "c0000_9000"]));
}

#[test]
fn deleting_a_group_and_its_members_checks_the_reviewed_objects_and_undoes_together() {
    let world = World::new();
    world.open(&[MAP]);
    let map = groups(&world)["map"].clone();
    let select = || {
        world.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":["name:c1000_9000"]}))
    };
    assert_eq!(select(), 1);
    let ids = groups(&world)["selected"].clone();
    world.call(
        "map/selection/group",
        json!({"view":0,"map":map,"action":"Create","guid":"","name":"Town","objects":ids}),
    );
    let id = groups(&world)["groups"][0]["guid"].clone();
    let delete = |objects: Value| json!({"view":0,"map":map,"action":"DeleteWithObjects","guid":id,"name":"","objects":objects,"clear":true});
    assert!(world.try_call("map/selection/group", delete(json!([]))).is_err());
    assert_eq!(groups(&world)["groups"][0]["objects"], ids);
    world.call("map/selection/group", delete(ids.clone()));
    assert_eq!(groups(&world)["groups"], json!([]));
    assert_eq!(select(), 0);
    world.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(groups(&world)["groups"][0]["objects"], ids);
    assert_eq!(select(), 1);
}
