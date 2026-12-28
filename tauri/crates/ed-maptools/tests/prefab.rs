//! Project library, portable map fragments and one-step placement.
mod support;

use ed_map::session::MapSession;
use sb_settings::Settings;
use serde_json::{json, Value};
use std::fs;
use support::{World, MAP};

fn world() -> World {
    let w = World::new();
    w.host.shared.update::<Settings, _>(|s| {
        s.map_editor.Prefab_PlaceAtPlacementOrb = false;
        s.map_editor.Prefab_ApplyUniqueInstanceID = false;
    });
    w.open(&[MAP]);
    w
}

fn page(w: &World) -> Value {
    w.call("map/prefab/view", json!(0))
}

fn export(w: &World, with_collision: bool) -> Value {
    let map = page(w)["active"].clone();
    let mut commands = vec!["name:c1000_9000"];
    if with_collision {
        commands.push("name:h000100")
    }
    w.call("map/selection/expand", json!({"view":0,"map":map,"by":"Commands","commands":commands,"any":true}));
    json!({"selection":page(w)["selection"],"name":"Gate","tags":"guard, castle"})
}

fn apply(w: &World, stamp: &Value) -> Value {
    let data = page(w);
    json!({"view":0,"instance":data["selection"]["instance"],"target":data["maps"][0],"stamp":stamp})
}

fn refs(w: &World) -> Vec<(String, String)> {
    w.host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
            Ok(map
                .entries()
                .filter_map(|(id, _, entry)| {
                    let name = entry.name();
                    if !name.starts_with("Gatec1000") {
                        return None;
                    }
                    let field = map.value(id, "CollisionPartName").unwrap();
                    Some((name.to_owned(), field.as_str().unwrap_or_default().to_owned()))
                })
                .collect())
        })
        .unwrap()
}

#[test]
fn export_and_import_twice_renames_each_reference_and_undo_keeps_the_file() {
    let w = world();
    let request = export(&w, true);
    assert_eq!(w.call("map/prefab/export", request.clone()), 2);
    assert!(w.try_call("map/prefab/export", request).is_err());
    let data = w.call("map/prefab/list", Value::Null);
    assert_eq!(data["items"][0]["tags"], json!(["guard", " castle"]));
    let stamp = &data["items"][0]["stamp"];
    let preview = w.call("map/prefab/inspect", stamp["source"].clone());
    assert_eq!(preview["objects"].as_array().unwrap().len(), 2);
    let first = apply(&w, stamp);
    assert_eq!(w.call("map/prefab/import", first.clone()), json!({"added":2,"renamed":0}));
    assert_eq!(refs(&w), [("Gatec1000_9000".into(), "Gateh000100".into())]);
    assert!(w.try_call("map/prefab/import", first).is_err());
    assert_eq!(w.call("map/prefab/import", apply(&w, stamp))["renamed"], 2);
    let names = refs(&w);
    assert_eq!(names.len(), 2);
    assert_ne!(names[0].0, names[1].0);
    assert_ne!(names[0].1, names[1].1);
    assert!(names[1].1.starts_with("Gateh"));
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(refs(&w).len(), 1);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert!(refs(&w).is_empty());
    assert_eq!(w.call("map/prefab/list", Value::Null)["items"], data["items"]);
}

#[test]
fn stale_selection_replaced_file_and_external_paths_never_change_the_map_or_library() {
    let w = world();
    let stale = export(&w, true);
    let one = export(&w, false);
    assert!(w.try_call("map/prefab/export", stale).is_err());
    assert_eq!(w.call("map/prefab/export", one), 1);
    let file = w.folder.join("project/.smithbox/MSB/Prefabs/Gate.json");
    let bytes = fs::read(&file).unwrap();
    let stamp = w.call("map/prefab/list", Value::Null)["items"][0]["stamp"].clone();
    fs::write(&file, b"not a prefab").unwrap();
    assert!(w.try_call("map/prefab/import", apply(&w, &stamp)).is_err());
    assert!(w.try_call("map/prefab/remove", stamp.clone()).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"not a prefab");
    assert!(refs(&w).is_empty());
    fs::write(&file, &bytes).unwrap();
    let external = w.call("map/prefab/inspect", json!({"kind":"External","path":file}))["item"]["stamp"].clone();
    assert!(w.try_call("map/prefab/remove", external.clone()).is_err());
    assert_eq!(w.call("map/prefab/import", apply(&w, &external))["added"], 1);
    assert_eq!(refs(&w), [("Gatec1000_9000".into(), String::new())]);
    let backup = w.call("map/prefab/remove", stamp);
    assert_eq!(fs::read(backup.as_str().unwrap()).unwrap(), bytes);
    assert!(!file.exists());
}

#[test]
fn references_do_not_cross_maps_with_matching_names() {
    use ed_map::session::select;
    use sb_contract::list::SelectMode;
    use support::OTHER;
    let w = world();
    w.open(&[OTHER]);
    w.host
        .edit_project(w.id, |p| {
            let maps = p.parts.get::<MapSession>()?;
            let object = |map: &str, name: &str| {
                maps.find(map).unwrap().entries().find(|(_, _, entry)| entry.name() == name).unwrap().0
            };
            let objects = [object(MAP, "c1000_9000"), object(OTHER, "c1000_9000"), object(OTHER, "h000100")];
            select(p, 0, &objects, SelectMode::Replace)
        })
        .unwrap();
    let pick = page(&w)["selection"].clone();
    assert_eq!(pick["sources"].as_array().unwrap().len(), 2);
    assert_eq!(w.call("map/prefab/export", json!({"selection":pick,"name":"Gate","tags":""})), 3);
    let stamp = &w.call("map/prefab/list", Value::Null)["items"][0]["stamp"];
    assert_eq!(w.call("map/prefab/import", apply(&w, stamp))["added"], 3);
    let mut names = refs(&w);
    names.sort();
    assert_eq!(names, [("Gatec1000_9000".into(), String::new()), ("Gatec1000_9001".into(), "Gateh000100".into())]);
}

#[cfg(unix)]
#[test]
fn linked_folders_are_skipped_and_cannot_be_used_to_move_an_external_file() {
    use std::os::unix::fs::symlink;
    let w = world();
    assert_eq!(w.call("map/prefab/export", export(&w, true)), 2);
    let library = w.folder.join("project/.smithbox/MSB/Prefabs");
    let mut stamp = w.call("map/prefab/list", Value::Null)["items"][0]["stamp"].clone();
    let original = fs::read(library.join("Gate.json")).unwrap();
    let external = w.folder.join("game");
    fs::write(external.join("Gate.json"), &original).unwrap();
    symlink(&external, library.join("Elsewhere")).unwrap();
    symlink(&library, library.join("Loop")).unwrap();
    let result = w.call("map/prefab/list", Value::Null);
    assert_eq!(result["items"].as_array().unwrap().len(), 1);
    assert_eq!(result["errors"].as_array().unwrap().len(), 2);
    stamp["source"]["file"] = json!("elsewhere/Gate.json");
    assert!(w.try_call("map/prefab/remove", stamp).is_err());
    assert_eq!(fs::read(external.join("Gate.json")).unwrap(), original);
}
