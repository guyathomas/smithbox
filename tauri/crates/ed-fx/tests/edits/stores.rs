//! What is kept with the project: notes, templates, favorites, and the project check.

use super::*;
use ed_fx::edits::{build_starters, check_project};
use sb_settings::json;

fn world() -> World {
    world_of(ProjectType::ER, &[(300, &sample("rich_ER.fxr")), (301, &sample("small_ER.fxr"))])
}

fn stored(world: &World, name: &str) -> Value {
    json::from_str(&json::decode(&world.file(&format!("project/.smithbox/Project/FX/{name}")))).unwrap()
}

fn path_of(world: &World, name: &str) -> std::path::PathBuf {
    world.folder.join("project/.smithbox/Project/FX").join(name)
}

#[test]
fn a_note_stays_with_its_node() {
    let world = world();
    let doc = world.main(300);
    let first = node_at(&effect(&world, doc), "0").id;
    let notes = || call::<Value>(&world, "fx/notes/list", json!({ "doc": doc })).unwrap();
    let set = |text: &str| {
        call::<()>(&world, "fx/notes/set", json!({ "doc": doc, "node": first, "text": text })).unwrap();
    };
    assert_eq!(notes(), json!([]));
    set(" The flame ");
    let kept = json!([{ "node": first, "text": "The flame" }]);
    assert_eq!(notes(), kept);
    assert_eq!(stored(&world, "Notes/f000000300.json"), json!({ "0": "The flame" }));

    // The paths are those of the saved effect
    let copy = edit(&world, doc, &TreeEdit::Duplicate { item: first }).unwrap().unwrap();
    edit(&world, doc, &TreeEdit::Move { item: first, step: 1 }).unwrap();
    assert_eq!(notes(), kept);
    set("Another");
    assert_eq!(stored(&world, "Notes/f000000300.json"), json!({ "0": "The flame" }));
    world.save_all();
    assert_eq!(stored(&world, "Notes/f000000300.json"), json!({ "1": "Another" }));

    // A deleted node takes its note with it, and brings it back
    edit(&world, doc, &TreeEdit::Delete { item: first }).unwrap();
    assert_eq!(notes(), json!([]));
    world.undo();
    assert_eq!(notes(), json!([{ "node": first, "text": "Another" }]));
    assert_ne!(copy, first);

    world.save_all();
    set("");
    assert!(!path_of(&world, "Notes/f000000300.json").exists());
    let archived = std::fs::read_dir(path_of(&world, "Notes/.archive")).unwrap().count();
    assert_eq!(archived, 1, "nothing is deleted");
}

#[test]
fn templates_go_into_other_effects() {
    let world = world();
    let (from, to) = (world.main(300), world.main(301));
    let node = node_at(&effect(&world, from), "0").id;
    let names = || call::<Vec<String>>(&world, "fx/templates/list", json!(null)).unwrap();
    let save =
        |name: &str| call::<String>(&world, "fx/templates/save", json!({ "doc": from, "node": node, "name": name }));
    assert_eq!(names(), [""; 0]);
    assert_eq!(save(" Fire/ice? ").unwrap(), "Fire_ice_");
    assert!(save("  ").is_err());
    assert_eq!(names(), ["Fire_ice_"]);
    assert!(call::<bool>(&world, "fx/templates/exists", json!({ "name": "Fire/ice?" })).unwrap());

    let root = node_at(&effect(&world, to), "").id;
    let add = TreeEdit::AddTemplate { node: root, name: "Fire_ice_".to_owned() };
    let before = bytes(&world, to);
    let new = edit(&world, to, &add).unwrap().unwrap();
    let after = effect(&world, to);
    assert_eq!(fxr(&after).node_ids().children.last().unwrap().id, new);
    let (new, old) = (fxr(&after).node(new).unwrap().r#type, fxr(&effect(&world, from)).node(node).unwrap().r#type);
    assert_eq!(new, old);
    world.undo();
    assert_eq!(bytes(&world, to), before);

    call::<()>(&world, "fx/templates/remove", json!({ "name": "Fire_ice_" })).unwrap();
    assert_eq!(names(), [""; 0]);
    assert!(path_of(&world, "Templates/ER/.archive/Fire_ice_.fxr").exists());
    assert!(edit(&world, to, &add).is_err());
    assert_eq!(bytes(&world, to), before);
}

#[test]
fn starters_are_the_plainest_of_each_kind() {
    let case: Value = serde_json::from_str(include_str!("../fixtures/edits/er.json")).unwrap();
    let data = world::from_base64(case["Target"].as_str().unwrap());
    let world = world_of(ProjectType::ER, &[(200, &data), (201, &sample("small_ER.fxr"))]);
    // Only effects with one state count
    let doc = world.main(200);
    let last = effect(&world, doc).states()[1].id;
    let before = build_starters(&world.cx()).unwrap();
    edit(&world, doc, &TreeEdit::Delete { item: last }).unwrap();
    let count = build_starters(&world.cx()).unwrap();
    assert!(count > before);
    let names = call::<Vec<String>>(&world, "fx/templates/list", json!(null)).unwrap();
    assert_eq!(names.len(), count);
    assert!(names.contains(&"Starter - Node Emitter".to_owned()), "{names:?}");
}

#[test]
fn favorites_are_a_list_of_ids() {
    let world = world();
    let list = || call::<Value>(&world, "fx/favorites/list", json!(null)).unwrap();
    let set = |ids: Value, on: bool| {
        call::<()>(&world, "fx/favorites/set", json!({ "ids": ids, "isFavorite": on })).unwrap();
    };
    set(json!([301, 300, 7]), true);
    set(json!([7]), false);
    for id in [300, 301, 300] {
        call::<()>(&world, "fx/favorites/visit", json!({ "id": id })).unwrap();
    }
    assert_eq!(list(), json!({ "favorites": [300, 301], "recent": [300, 301] }));
    assert_eq!(world.file("project/.smithbox/Project/FX/Favorites.json"), b"[300,301]");
}

#[test]
fn the_project_check_looks_at_what_changed() {
    let world = world();
    assert_eq!(check_project(&world.cx()).unwrap().checked, 0);
    let doc = world.main(301);
    let root = node_at(&effect(&world, doc), "").id;
    // A Proxy node for an effect that is gone afterwards
    let node = node_at(&effect(&world, doc), "0").id;
    edit(&world, doc, &TreeEdit::Extract { node, id: 400 }).unwrap();
    let check = check_project(&world.cx()).unwrap();
    assert_eq!(check.checked, 2);
    world.execute(world::Presence { main: world.main(400), add: false });
    let check = check_project(&world.cx()).unwrap();
    assert_eq!(check.checked, 1);
    let missing: Vec<_> = check.problems.iter().filter(|problem| problem.text.contains("f000000400")).collect();
    assert_eq!(missing.len(), 1, "{check:?}");
    assert_eq!((missing[0].doc, missing[0].effect), (doc, 301));
    assert_eq!(fxr(&effect(&world, doc)).node_ids().id, root);
    assert_eq!(call::<Value>(&world, "fx/check/result", json!(null)).unwrap()["checked"], 1);
}

#[test]
fn an_effect_is_compared_with_another_and_with_the_games_own() {
    let world = world();
    let doc = world.main(301);
    let compare = |a: Value, b: Value| call::<Value>(&world, "fx/compare", json!({ "a": a, "b": b })).unwrap();
    let vanilla = json!({ "doc": doc, "isVanilla": true });
    assert_eq!(compare(json!({ "doc": doc }), vanilla.clone()), json!([]));
    assert_ne!(compare(json!({ "doc": doc }), json!({ "doc": world.main(300) })), json!([]));
    edit(&world, doc, &TreeEdit::AddState { near: None }).unwrap();
    assert_ne!(compare(json!({ "doc": doc }), vanilla), json!([]));
}

#[test]
fn an_extracted_node_is_known_to_be_used() {
    let world = world();
    let doc = world.main(301);
    let node = node_at(&effect(&world, doc), "0").id;
    edit(&world, doc, &TreeEdit::Extract { node, id: 400 }).unwrap();
    let used = |id| call::<Value>(&world, "fx/lookups/used-by", json!({ "doc": world.main(id) })).unwrap();
    assert_eq!(used(301)["starts"][0]["id"], 400);
    assert_eq!(used(400)["startedBy"][0]["id"], 301);
    assert_eq!(used(400)["params"], Value::Null);
    // The id is taken now
    let node = node_at(&effect(&world, doc), "0").id;
    assert_eq!(edit(&world, doc, &TreeEdit::Extract { node, id: 400 }).unwrap_err().code, ErrorCode::Refused);
    world.save_all();
    let names = world.names_in(&format!("project/{BINDER}"));
    assert!(names.contains(&"f000000400.fxr".to_owned()), "{names:?}");
}
