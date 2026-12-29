//! A complete cut with the linked MQB/HKT fixture, a real character
//! binder and an isolated software or hardware Vulkan stage.
#[path = "../../sb-render/tests/common/editor.rs"]
mod gpu;
mod world;

use ed_cutscene::{core::bank::CutsceneEditor, viewport};
use sb_contract::{Editor, ErrorCode};
use sb_render::{
    capture::{capture, CaptureRequest},
    editor,
};
use sb_settings::Settings;
use serde_json::{json, Value};
use world::{fixture, from_base64, game_of, list, text, World};

#[test]
fn a_live_cut_can_be_posed_captured_edited_and_undone() {
    let case = &fixture("files.json")[0];
    let source = format!("game/{}", text(&case["Path"]));
    let world = World::new(
        game_of(text(&case["Game"])),
        &[
            (&source, &from_base64(text(&case["Data"]))),
            (
                "game/chr/c0000.chrbnd.dcx",
                include_bytes!("../../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx"),
            ),
        ],
    );
    if !gpu::with_card(&world.host) {
        return;
    }
    world.host.shared.update(|s: &mut Settings| {
        let options = &mut s.cutscene_editor;
        options.CutsceneEditor_Load_Models = true;
        options.CutsceneEditor_Load_Map = false;
        options.CutsceneEditor_Look_Through_Camera = false;
        options.CutsceneEditor_Display_Camera = true;
        options.CutsceneEditor_Display_Markers = true;
        options.CutsceneEditor_Diagnostics_Log = true;
    });
    world
        .project(|p| {
            p.parts.insert(ed_preview::composition::CharacterFiles::default());
            Ok(())
        })
        .unwrap();
    let cx = world.cx();
    let id = viewport::open_capture(&cx, 0).unwrap();
    let sync = || world.task("cutscene/viewport/sync", json!({"viewport":id,"reload":false}));
    let choose = |picture: &Value, choice: Value| {
        world.try_call(
            "cutscene/viewport/choose",
            json!({
                "viewport":id,"ticket":picture["ticket"],"choice":choice
            }),
        )
    };
    let empty = sync();
    assert!(empty["cut"].is_null());
    assert_eq!(empty["composite"], true);
    let mut outfit = empty["outfit"].clone();
    outfit["individual"] = json!(true);
    outfit["female"] = json!(true);
    choose(&empty, json!({"kind":"Clothes","outfit":outfit})).unwrap();
    assert_eq!(sync()["outfit"], outfit);
    let doc = world.open("s10_00_0010");
    world.project(|p| CutsceneEditor.navigate(p, &["select", "s10_00_0010", "0"])).unwrap();
    let shown = sync();
    assert_eq!(shown["doc"], json!(doc));
    assert_eq!(shown["outfit"], outfit);
    let player = list(&shown["actors"]).iter().find(|row| row["name"] == "c0000_0000").unwrap();
    assert!(player["state"]["Loaded"]["nodes"].as_u64().is_some_and(|n| n > 0), "{shown}");
    let seek = |frame: f32| {
        world.call(
            "cutscene/viewport/pose",
            json!({
                "viewport":id,"ticket":shown["ticket"],"cut":shown["cut"],"frame":frame,"scale":1.0,"playing":false
            }),
        )
    };
    let overlay = || world.call("cutscene/viewport/overlay", json!(id));
    let snapshot = || {
        capture(&cx, id, CaptureRequest { size: [320, 240], hide_helpers: false, ..Default::default() }).unwrap().pixels
    };
    seek(4.5);
    assert_eq!(snapshot().rgba.len(), 320 * 240 * 4);
    assert_eq!(overlay()["frame"], 4.5);
    // A delayed click can reach the host before the next draw has picked up the setting.
    world.host.shared.update(|s: &mut Settings| s.cutscene_editor.CutsceneEditor_Look_Through_Camera = true);
    assert_eq!(choose(&shown, json!({"kind":"Frame"})).unwrap_err().code, ErrorCode::Conflict);
    world.host.shared.update(|s: &mut Settings| s.cutscene_editor.CutsceneEditor_Look_Through_Camera = false);
    choose(&shown, json!({"kind":"Frame"})).unwrap();
    gpu::draw(&world.host, id);
    let handle = world.host.shared.get::<sb_render::viewport_host::ViewportHandles>().get(id).unwrap();
    let free = handle.camera();
    let previous = viewport::pause(&cx, 0, Some(1000.), true).unwrap();
    assert_eq!(previous.frame, 27.);
    assert_eq!((&*previous.file, previous.cut), ("s10_00_0010", 0));
    assert!(viewport::pause(&cx, 0, None, true).is_err());
    assert!(world.read(|p, _| previous.current(p)));
    snapshot();
    assert_eq!(overlay()["through"], true);
    assert_eq!(overlay()["frame"], 27.0);
    assert_eq!(choose(&shown, json!({"kind":"Frame"})).unwrap_err().code, ErrorCode::Conflict);
    world.project(|p| previous.restore(p)).unwrap();
    snapshot();
    assert_eq!(overlay()["through"], false);
    assert_eq!(overlay()["frame"], 4.5);
    gpu::draw(&world.host, id);
    assert_eq!(handle.camera().transform, free.transform);
    assert_eq!(handle.camera().fov_override, free.fov_override);
    let held = viewport::pause(&cx, 0, None, true).unwrap();
    world.host.shared.update(|s: &mut Settings| s.cutscene_editor.CutsceneEditor_Load_Models = false);
    assert!(!world.read(|p, _| held.current(p)), "the model dependency changed during readback");
    world.project(|p| held.restore(p)).unwrap();
    world.host.shared.update(|s: &mut Settings| s.cutscene_editor.CutsceneEditor_Load_Models = true);
    assert!(world.unsaved().is_empty());
    let timeline = world.call("cutscene/timeline", json!({"view":0}));
    let event = list(&timeline["events"]).iter().find(|e| e["number"] == 3).unwrap()["id"].clone();
    world.call("cutscene/view/select-event", json!({"view":0,"event":event}));
    let camera = || world.call("cutscene/camera", json!({"view":0}));
    let resource = camera()["camera"].clone();
    world.call("cutscene/camera/convert", json!({"view":0,"camera":resource,"every":10}));
    let keyed = sync();
    assert_ne!(keyed["ticket"], shown["ticket"]);
    let action = json!({"kind":"Key","camera":resource,"frame":5});
    assert_eq!(choose(&shown, action.clone()).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(list(&camera()["keys"]).len(), 4);
    choose(&keyed, action).unwrap();
    assert_eq!(camera()["key"], 5);
    assert_eq!(list(&camera()["keys"]).len(), 5);
    assert!(world.undo());
    assert_eq!(list(&camera()["keys"]).len(), 4);
    assert!(world.undo());
    assert!(world.unsaved().is_empty());
    gpu::release(&world.host, id, || {
        world.task("cutscene/viewport/finish", json!(id));
        world.project(|p| editor::release(p, id)).unwrap();
    });
    assert!(viewport::pause(&cx, 0, None, true).is_err());
}
