use std::sync::atomic::Ordering::SeqCst;

use sb_contract::services::thumbnails::{PictureOf, Thumbnails};
use sb_contract::{Answer, TaskContext};
use serde_json::{json, Value};

use super::{until, World};

const FILES: &[(&str, &str)] = &[
    ("asset/aeg/aeg099/aeg099_001.geombnd.dcx", "models/0_20014.dcx"),
    ("asset/aeg/aeg099/aeg099_002.geombnd.dcx", "models/0_2001A.dcx"),
    ("chr/c20014.chrbnd.dcx", "models/0_20014.dcx"),
];

fn character(id: &str) -> Value {
    json!({ "id": id, "kind": "Character" })
}

#[test]
fn assets_are_searched() {
    let Some(world) = World::new(FILES) else { return };
    let find = |filter: &str, exact: bool| {
        let rows = world.call("preview/assets", true, json!({ "filter": filter, "exact": exact }));
        rows.as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    // All that the game is known to have, whether it is there or not
    let all = find("", false);
    assert!(all.len() > 1000 && all.is_sorted());
    assert_eq!(find("AEG099_001", false), ["aeg099_001"]);
    assert!(find("aeg099", false).len() > 100);
    assert_eq!(find("aeg099_001", true), ["aeg099_001"]);
    assert!(find("aeg099_00", true).is_empty());
}

#[test]
fn browsers_get_their_pictures() {
    let Some(world) = World::new(FILES) else { return };
    let show = |browser: &str, models: Value| {
        world.finish("preview/models/show", json!({ "browser": browser, "models": models }))
    };
    let picture = |model: Value| match world.answer("preview/models/picture", true, model).unwrap() {
        Answer::Bytes(bytes) => bytes,
        _ => panic!("no bytes"),
    };
    // Nobody has asked for anything
    assert_eq!(show("a", json!([])), json!([]));
    assert!(picture(character("c20014")).is_empty());

    let models = json!([character("c20014"), character("c9999")]);
    // The random model of the file can be drawn or have no size, but it comes to an end
    until("both are done", || {
        show("a", models.clone()).as_array().unwrap().iter().all(|preview| preview["state"] != "pending")
    });
    assert!(world.events[0].load(SeqCst) >= 2);
    let shown = show("a", models.clone());
    assert_eq!(shown[1]["state"], "unavailable");
    assert!(shown[1]["reason"].as_str().unwrap().contains("c9999"));
    assert_eq!(shown[0]["state"], "ready", "{shown}");
    assert!(picture(character("c20014")).starts_with(b"\x89PNG"));
    assert!(picture(character("c9999")).is_empty());

    // Another one beside it takes nothing away
    show("b", json!([character("c0001")]));
    assert_eq!(show("a", models.clone()), shown);
    world.call("preview/models/clear", true, Value::Null);
    until("all are drawn again", || show("a", models.clone())[0]["state"] == "ready");
    assert_ne!(show("a", models)[0]["number"], shown[0]["number"]);
    show("b", json!([]));
}

#[test]
fn files_have_small_pictures() {
    let Some(world) = World::new(FILES) else { return };
    let all = world.host.shared.services::<dyn Thumbnails>();
    let cx = TaskContext::detached(&world.host, Some(world.project));
    let picture = |path: &str, size| {
        let subject = PictureOf::Model { path: path.to_owned() };
        all[0].picture(&cx, &subject, size)
    };
    let small = picture("/chr/c20014.chrbnd.dcx", 64).unwrap().unwrap();
    assert_eq!((small.width, small.height, small.rgba.len()), (64, 64, 64 * 64 * 4));
    let whole = picture("/chr/c20014.chrbnd.dcx", 1000).unwrap().unwrap();
    assert_eq!([whole.width, whole.height], [256, 256]);
    assert!(picture("/chr/c1234.chrbnd.dcx", 64).is_err());
    assert!(picture("/menu/hi.tpf.dcx", 64).unwrap().is_none());
    assert!(all[0]
        .picture(&cx, &PictureOf::Texture { path: "/chr/c20014.chrbnd.dcx".to_owned(), name: None }, 64)
        .unwrap()
        .is_none());
}
