//! Reuse the generated map of behavior objects, a tiny generated FLVER,
//! and the shared ER character animation package used by the Model Editor.
mod common;
#[path = "../../sb-render/tests/common/editor.rs"]
mod gpu;
use common::{elden_ring, page::Page};
use ed_havok::viewport;
use sb_contract::TaskContext;
use serde_json::{json, Value};
use std::{fs, path::Path};

fn editor() -> Page {
    let mut files = elden_ring();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let binder = root.join("../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx");
    files.insert("project/chr/c2010.chrbnd.dcx".into(), fs::read(binder).unwrap());
    let clips = root.join("../sb-resources/tests/fixtures/animation_data/anibnds/er/chr");
    for file in ["c2000.anibnd.dcx", "c2000_div00.anibnd.dcx"] {
        files.insert(format!("game/chr/{file}"), fs::read(clips.join(file)).unwrap());
    }
    Page::with(&files)
}

#[test]
fn selected_generators_and_the_catalog_share_a_pose_and_hold_when_requested() {
    let page = editor();
    let world = &page.0;
    let names: Value = world.call("behavior/viewport/characters", Value::Null).unwrap();
    assert!(names.as_array().unwrap().iter().any(|row| row["name"] == "c2010"));
    if !gpu::with_card(&world.host) {
        return;
    }
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let id = viewport::open_capture(&cx, 0).unwrap();
    let sync = || world.task::<Value>("behavior/viewport/sync", json!({"viewport":id,"reload":false})).unwrap();
    let action = |choice: Value| world.call::<()>("behavior/viewport/choose", json!({"viewport":id,"choice":choice}));
    let shown = sync();
    assert_eq!(shown["character"], "c2010", "{shown}");
    assert_eq!(shown["loaded"], true, "{shown}");
    page.pick("Clips", "a000_002001_Clip", "Replace");
    let first = sync();
    assert_eq!(first["clips"].as_array().unwrap().len(), 1, "{first}");
    let animation = first["clips"][0]["animation"].clone();
    assert_eq!(first["requested"], animation);
    assert_eq!(first["missing"], true, "{first}");
    assert!(action(json!({"kind":"Play","animation":"not a reference"})).is_err());
    world.set(|options| options.behavior_editor.BehaviorEditor_Viewport_Play_On_Select = false);
    page.pick("Clips", "a000_000000", "Replace");
    let second = sync();
    assert_ne!(second["clips"], first["clips"]);
    assert_eq!(second["requested"], animation);
    action(json!({"kind":"Play","animation":second["clips"][0]["animation"]})).unwrap();
    let next = sync();
    assert_eq!(next["requested"], next["clips"][0]["animation"]);
    let status = || world.call::<Value>("preview/animation/status", json!(id)).unwrap();
    let selected = json!({"viewport":id,"target":status()["target"]});
    let catalog = world.task::<Value>("preview/animation/list", selected.clone()).unwrap();
    assert_eq!(catalog["source"], "c2000");
    world.task::<()>("preview/animation/play", json!({"selected":selected,"index":0,"hold":false})).unwrap();
    assert_eq!(status()["active"][0]["playing"], true);
    let paused = viewport::pause(&cx, 0, None, Some(r"N:\chr\c2010\A000_003000.hkx".into()), Some(0.025)).unwrap();
    assert!(paused.bounds.is_some());
    assert_eq!(paused.time, Some(0.025));
    assert!(world.host.read_project(world.id, |p| Ok(paused.current(p))).unwrap());
    assert_eq!(status()["active"][0]["playing"], false);
    assert!(viewport::pause(&cx, 0, None, None, None).is_err());
    gpu::draw(&world.host, id);
    world.host.read_project(world.id, |project| paused.restore(project)).unwrap();
    assert_eq!(status()["active"][0]["playing"], true);

    // A new manual seek supersedes an outstanding capture, even if its
    // character and animation still have the same identity.
    let previous = viewport::pause(&cx, 0, None, None, Some(0.0)).unwrap();
    world
        .call::<()>("preview/animation/control", json!({"selected":selected,"action":{"kind":"seek","value":0.02}}))
        .unwrap();
    assert!(!world.host.read_project(world.id, |p| Ok(previous.current(p))).unwrap());
    world.host.read_project(world.id, |p| previous.restore(p)).unwrap();
    assert_eq!(status()["active"][0]["playing"], false);
    action(json!({"kind":"Character","name":null})).unwrap();
    assert_eq!(sync()["character"], Value::Null);
    assert_eq!(sync()["character"], Value::Null);
    assert!(status()["active"].as_array().unwrap().is_empty());
    world.set(|options| options.behavior_editor.BehaviorEditor_Viewport_Auto_Load_Character = false);
    sync();
    world.set(|options| options.behavior_editor.BehaviorEditor_Viewport_Auto_Load_Character = true);
    assert_eq!(sync()["character"], "c2010");
    gpu::release(&world.host, id, || world.call::<()>("viewport/release", json!(id)).unwrap());
}
