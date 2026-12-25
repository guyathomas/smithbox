//! The lists of the page, the operations on a whole clip, and what the page is told about the time act and the export.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use ed_animation::bank::{edit_clip, navigate, HISTORY};
use ed_animation::page::batch;
use sb_contract::ErrorCode;
use serde_json::{json, Value as Json};

fn world(name: &str, character: &str) -> World {
    let world = World::of(&session(name));
    world.open(character);
    world
}

fn list(world: &World, source: &str, args: &Json) -> (Json, Vec<Json>) {
    let list = world.get("list/open", json!({ "source": source, "args": args }))["list"].clone();
    let window = world.get("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
    (list, window["rows"].as_array().unwrap().clone())
}

fn clips(world: &World, args: Json) -> (Json, Vec<Json>) {
    let mut all = json!({ "filter": "", "exact": false, "usedOnly": false, "grouped": false });
    all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    list(world, "animation/clip-list", &all)
}

/// The first cell of each row.
fn firsts(rows: &[Json]) -> Vec<&str> {
    rows.iter().map(|row| row["cells"][0].as_str().unwrap()).collect()
}

fn select(world: &World, list: &Json, id: u32, mode: &str) {
    let rows = json!({ "kind": "One", "id": id });
    world.get("list/select", json!({ "list": list, "rows": rows, "mode": mode }));
}

fn undo(world: &World) {
    world.get("edit/undo", serde_json::to_value(HISTORY).unwrap());
}

fn operate(world: &World, clip: u32, operation: Json) -> sb_contract::Result<Json> {
    world.call("animation/clip/operate", json!({ "clip": clip, "operation": operation }))
}

fn details(world: &World, clip: u32) -> Json {
    let mut details = world.get("animation/clip/details", json!({ "clip": clip }));
    details.as_object_mut().unwrap().remove("version");
    details
}

#[test]
fn the_models_are_found_by_name_and_the_open_one_is_marked() {
    let world = World::of(&session("ds3"));
    let args = |filter: &str| json!({ "kind": "Character", "filter": filter, "exact": false });
    assert_eq!(world.get("animation/model-row", Json::Null), Json::Null);
    let (_, rows) = list(&world, "animation/models", &args(""));
    assert!(rows.iter().all(|row| row["selected"] == false));
    assert_eq!(rows[0]["cells"][0], "c0000");

    world.open("c2050");
    let (_, rows) = list(&world, "animation/models", &args("c205"));
    assert_eq!(firsts(&rows), ["c2050"]);
    assert_eq!((&rows[0]["selected"], &rows[0]["id"]), (&json!(true), &world.get("animation/model-row", Json::Null)));
    let (_, assets) = list(&world, "animation/models", &json!({ "kind": "Asset", "filter": "", "exact": false }));
    assert!(assets.is_empty());
}

#[test]
fn what_a_link_asks_for_can_be_refused() {
    let world = World::of(&session("ds3"));
    let wanted = || world.get("animation/state", Json::Null)["wanted"].clone();
    world.edit(|project| navigate(project, &["open", "c2050", "a000_003001"]));
    assert_eq!(wanted(), json!({ "name": "c2050", "clip": "a000_003001" }));
    world.get("animation/wanted/dismiss", json!({ "name": "c5000" }));
    assert_ne!(wanted(), Json::Null);
    world.get("animation/wanted/dismiss", json!({ "name": "c2050" }));
    assert_eq!(wanted(), Json::Null);

    // A click asks for one in the same way
    let (list, rows) =
        list(&world, "animation/models", &json!({ "kind": "Character", "filter": "c5000", "exact": false }));
    select(&world, &list, rows[0]["id"].as_u64().unwrap() as u32, "Replace");
    assert_eq!(wanted(), json!({ "name": "c5000", "clip": null }));
    // It isn't lost when another one that was being read is there
    world.open("c2050");
    assert_eq!(wanted()["name"], "c5000");
}

#[test]
fn the_objects_are_listed_once_they_are_found() {
    let session = session("object");
    let world = World::of(&session);
    let args = json!({ "kind": "Asset", "filter": "", "exact": false });
    assert!(list(&world, "animation/models", &args).1.is_empty());
    world.get("animation/assets/scan", Json::Null);
    assert_eq!(firsts(&list(&world, "animation/models", &args).1), session.assets);
}

#[test]
fn clips_are_filtered_and_put_in_categories() {
    let world = world("ds3", "c2050");
    let (_, rows) = clips(&world, json!({}));
    assert_eq!(firsts(&rows), world.names());
    assert_eq!(firsts(&clips(&world, json!({ "filter": "3001" })).1), ["a000_003001"]);

    let clip = world.clip("a000_003001");
    world.get("animation/clip/duplicate", json!({ "clip": clip, "name": "a010_003001" }));
    let (_, rows) = clips(&world, json!({ "grouped": true }));
    assert_eq!(firsts(&rows), ["a000", "a000_000000", "a000_003000", "a000_003001", "a010", "a010_003001"]);
    assert_eq!((&rows[0]["cells"][1], &rows[0]["open"], &rows[1]["depth"]), (&json!("3"), &json!(true), &json!(1)));
    let made = rows[5]["cells"].as_array().unwrap();
    assert_eq!((&made[2], &made[3], &made[6], &made[7]), (&json!("1"), &json!("*"), &json!("10003001"), &json!("")));
    assert_eq!(rows[1]["cells"][7], "1");

    world.get("animation/category/open", json!({ "row": rows[0]["id"], "open": false }));
    assert_eq!(firsts(&clips(&world, json!({ "grouped": true })).1), ["a000", "a010", "a010_003001"]);
    world.get("animation/category/open-all", json!({ "open": false }));
    let (list, rows) = clips(&world, json!({ "grouped": true }));
    assert_eq!(firsts(&rows), ["a000", "a010"]);
    // A category isn't a clip
    select(&world, &list, rows[0]["id"].as_u64().unwrap() as u32, "Replace");
    assert_eq!(firsts(&clips(&world, json!({ "grouped": true })).1), ["a000", "a010"]);

    // The row of the clip that is chosen has to be there
    world.get("animation/clip/select", json!({ "clip": clip }));
    assert_eq!(firsts(&clips(&world, json!({ "grouped": true })).1).len(), 5);
    world.get("animation/category/open-all", json!({ "open": true }));
    assert_eq!(firsts(&clips(&world, json!({ "grouped": true })).1).len(), 6);
}

#[test]
fn several_clips_are_the_batch() {
    let world = world("ds3", "c2050");
    let state = |world: &World| world.get("animation/clips/state", Json::Null);
    assert_eq!((&state(&world)["count"], &state(&world)["selected"]), (&json!(3), &Json::Null));
    let (list, rows) = clips(&world, json!({}));
    let ids: Vec<_> = rows.iter().map(|row| row["id"].as_u64().unwrap() as u32).collect();
    let picked = |world: &World| world.read(|project, open| (batch(project), open.selected().map(|clip| clip.id)));

    select(&world, &list, ids[0], "Replace");
    assert_eq!(picked(&world), (vec![], Some(ids[0])));
    select(&world, &list, ids[2], "Toggle");
    assert_eq!(picked(&world), (vec![ids[0], ids[2]], Some(ids[2])));
    select(&world, &list, ids[1], "Add");
    assert_eq!(picked(&world), (ids.clone(), Some(ids[1])));
    let (_, rows) = clips(&world, json!({}));
    assert!(rows.iter().all(|row| row["selected"] == true));
    assert_eq!(rows.iter().filter(|row| row["active"] == true).count(), 1);
    let now = state(&world);
    assert_eq!((&now["batch"], &now["knowsUse"]), (&json!(ids), &json!(true)));
    let selected = &now["selected"];
    assert_eq!((&selected["id"], &selected["name"]), (&json!(ids[1]), &json!("a000_003000")));
    assert_eq!((&selected["state"], &selected["edited"]), (&json!("As in the anibnd"), &json!(false)));
    // What is taken out doesn't play any more
    select(&world, &list, ids[1], "Toggle");
    assert_eq!(picked(&world), (vec![ids[0], ids[2]], Some(ids[2])));
    world.get("animation/clip/delete", json!({ "clip": ids[2] }));
    assert_eq!(picked(&world).0, Vec::<u32>::new());
}

#[test]
fn every_operation_is_one_step() {
    let world = world("ds3", "c2050");
    let clip = world.clip("a000_003001");
    let before = details(&world, clip);
    let last = before["frames"].as_u64().unwrap() - 1;
    let other = world.clip("a000_003001");
    let operations = [
        (json!({ "kind": "Trim", "first": 1, "last": last }), last),
        (json!({ "kind": "Retime", "frames": 9 }), 9),
        (json!({ "kind": "Reverse" }), last + 1),
        (json!({ "kind": "Append", "with": other, "blend": 0 }), 2 * last + 2),
        (json!({ "kind": "RetimeRange", "first": 0, "last": 1, "length": 3 }), last + 3),
        (json!({ "kind": "RemoveFrames", "first": 1, "last": 1 }), last),
        (json!({ "kind": "HoldFrame", "at": 1, "count": 4 }), last + 5),
        (json!({ "kind": "Smooth", "first": 0, "last": last, "radius": 1, "root": true, "bones": null }), last + 1),
        (json!({ "kind": "Smooth", "first": 0, "last": last, "radius": 1, "root": false, "bones": [0] }), last + 1),
    ];
    for (operation, frames) in operations {
        operate(&world, clip, operation.clone()).unwrap_or_else(|error| panic!("{operation}: {error}"));
        assert_eq!(details(&world, clip)["frames"], frames, "{operation}");
        assert!(world.is_unsaved(), "{operation}");
        undo(&world);
        assert_eq!(details(&world, clip), before, "{operation}");
        assert!(!world.is_unsaved(), "{operation}");
    }
    let error = operate(&world, clip, json!({ "kind": "Trim", "first": last, "last": last })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Invalid);
    assert!(!world.is_unsaved());
    let problem = world.get("animation/clip/append-problem", json!({ "clip": clip, "with": other }));
    assert_eq!(problem, Json::Null);
}

#[test]
fn a_new_timing_is_offered_to_the_time_act() {
    let world = world("ds3", "c2050");
    let clip = world.clip("a000_000000");
    let offer = |world: &World| world.get("animation/clip/retime", json!({ "clip": clip }));
    assert_eq!(offer(&world), Json::Null);
    let frames = details(&world, clip)["frames"].as_u64().unwrap();

    operate(&world, clip, json!({ "kind": "Reverse" })).unwrap();
    assert_eq!(offer(&world), Json::Null);
    operate(&world, clip, json!({ "kind": "Retime", "frames": 2 * frames - 1 })).unwrap();
    let first = offer(&world);
    assert_eq!((&first["refusal"], &first["tip"]), (&Json::Null, &Json::Null));
    let link = first["link"].as_str().unwrap().to_owned();
    assert!(link.starts_with("tae/retimemap/c2050/0/"), "{link}");

    // One offer for both steps
    operate(&world, clip, json!({ "kind": "HoldFrame", "at": 1, "count": 2 })).unwrap();
    let both = offer(&world);
    assert_ne!(both["link"], link);
    assert!(both["tip"].as_str().unwrap().contains('→'), "{both}");
    // It was for what the clip was
    undo(&world);
    assert_eq!(offer(&world), Json::Null);
    operate(&world, clip, json!({ "kind": "Trim", "first": 1, "last": 3 })).unwrap();
    assert_ne!(offer(&world), Json::Null);
    world.get("animation/clip/retime/dismiss", json!({ "clip": clip }));
    assert_eq!(offer(&world), Json::Null);
}

#[test]
fn a_clip_leads_to_the_other_editors() {
    let world = world("ds3", "c2050");
    let links = |clip: u32| world.get("animation/clip/links", json!({ "clip": clip }));
    let clip = world.clip("a000_000000");
    let of = links(clip);
    assert_eq!(of["register"], "behavior/register/c2050/0");
    assert_eq!(of["makeEntry"], Json::Null);
    // The project doesn't have the Behavior Editor on
    assert_eq!(of["registerRefusal"], "Needs the Behavior Editor. Enable it in the project settings.");
    assert_eq!((&of["timeAct"], &of["knowsTimeActs"]), (&json!("tae/select/c2050/0"), &json!(true)));

    let copy = world.get("animation/clip/duplicate", json!({ "clip": clip, "name": "a000_009000" }));
    let of = links(copy.as_u64().unwrap() as u32);
    assert_eq!(of["timeAct"], Json::Null);
    let entry = json!({ "link": "tae/copyanim/c2050/0/9000", "template": "a000_000000", "templateHasEntry": true });
    assert_eq!(of["makeEntry"], entry);
}

#[test]
fn an_export_is_checked_before_it_is_made() {
    let world = world("ds3", "c2050");
    let check = || world.get("animation/export/check", Json::Null);
    assert_eq!(check(), json!([]));

    let clip = world.clip("a000_000000");
    world.get("animation/clip/duplicate", json!({ "clip": clip, "name": "a000_009000" }));
    operate(&world, clip, json!({ "kind": "Trim", "first": 1, "last": 2 })).unwrap();
    let lifted = world.clip("a000_003001");
    let rising = rising(&world.content(lifted).unwrap());
    world.edit(|project| edit_clip(project, lifted, rising, "Lift"));
    let found = check();
    let found: Vec<_> = found.as_array().unwrap().iter().collect();
    assert_eq!(found.iter().map(|of| of["name"].as_str().unwrap()).collect::<Vec<_>>(), ["a000_000000", "a000_009000"]);
    assert_eq!(found[0]["clip"], clip);
    assert_eq!(found[0]["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(found[1]["warnings"].as_array().unwrap().len(), 1);
}

/// What `ui/e2e/havok-anim-editor-ui.spec.ts` opens: the character of the tests.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (name, data) in &session("ds3").files {
        let (path, data) = (folder.join(name), from_base64(data));
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}
