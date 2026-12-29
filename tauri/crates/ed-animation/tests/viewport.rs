//! Use an actual character binder alongside the DS3 clips from HavokAnimSession.
mod common;
#[path = "../../sb-render/tests/common/editor.rs"]
mod gpu;

use common::{from_base64, session, World};
use ed_animation::{bank, viewport};
use serde_json::json;

#[test]
fn a_bind_pose_keys_transition_and_exclusive_capture_share_one_stage() {
    let data = session("ds3");
    let world = World::new(data.game);
    for (path, contents) in &data.files {
        world.put(path, &from_base64(contents))
    }
    if !gpu::with_card(&world.host) {
        return;
    }
    world.put(
        "project/chr/c2050.chrbnd.dcx",
        include_bytes!("../../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx"),
    );
    world.reload();
    world.open("c2050");
    assert!(world.read(|_, opened| opened.character.container.is_some()));
    let clip = world.clip("a000_003000");
    world.edit(|p| bank::select_clip(p, None));
    let id = viewport::open_capture(&world.cx()).unwrap();
    let sync = || world.get("animation/viewport/sync", json!({"viewport":id,"reload":false}));
    let bind = sync();
    assert_eq!(bind["loaded"], true, "{bind}");
    assert!(bind["clip"].is_null());
    world.read(|p, _| {
        let previous = viewport::pause(p, None).unwrap();
        assert_eq!((previous.frame, previous.frames), (0, 0));
        assert!(previous.current(p));
        assert!(viewport::pause(p, Some(0)).is_err());
        previous.restore(p).unwrap();
    });
    assert!(viewport::synchronize(&world.cx()).unwrap().is_some());
    world.edit(|p| bank::select_clip(p, Some(clip)));
    let shown = sync();
    assert_eq!(shown["clip"], clip);
    assert_eq!(shown["rigged"], true, "{shown}");
    let frames = shown["frames"].as_i64().unwrap() as i32;
    assert!(frames > 1);
    let pose = |ticket: &serde_json::Value, at: f32| {
        world.get("animation/viewport/pose", json!({"viewport":id,"clip":clip,"at":at,"scale":1.,"ticket":ticket}))
    };
    pose(&shown["ticket"], 1.);
    world.get("animation/viewport/frame", json!(id));
    world.read(|p, _| {
        let previous = viewport::pause(p, Some(frames + 3)).unwrap();
        assert_eq!((previous.frame, previous.frames), (frames - 1, frames));
        previous.restore(p).unwrap();
    });
    gpu::draw(&world.host, id);
    let preview = json!({"clip":clip,"before":clip,"frames":4,"blend":0});
    world.get("animation/viewport/choose", json!({"viewport":id,"choice":{"kind":"Transition","preview":preview}}));
    let chain = sync();
    assert_ne!(shown["ticket"], chain["ticket"]);
    let lead = chain["lead"].as_i64().unwrap() as i32;
    assert!(lead > 0, "{chain}");
    assert_eq!(chain["frames"], frames + lead);
    pose(&chain["ticket"], (lead + 1) as f32);
    pose(&shown["ticket"], 0.);
    world.read(|p, _| {
        let previous = viewport::pause(p, None).unwrap();
        assert_eq!((previous.frame, previous.frames), (1, frames));
        previous.restore(p).unwrap();
    });
    let previous = world.read(|p, _| viewport::pause(p, None).unwrap());
    world.edit(|p| bank::select_clip(p, None));
    assert!(!world.read(|p, _| previous.current(p)));
    world.read(|p, _| previous.restore(p)).unwrap();
    gpu::release(&world.host, id, || world.get("viewport/release", json!(id)));
    assert!(viewport::synchronize(&world.cx()).is_err());
}
