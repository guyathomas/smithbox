//! The same edited animation in the graph, the viewport and a capture.
mod common;
#[path = "../../sb-render/tests/common/editor.rs"]
mod gpu;

use common::{files_of, fixture, World};
use ed_tae::viewport;
use sb_containers::{unwrap_dcx, Bnd4};
use sb_contract::ProjectType;
use sb_io::SoulsFile;
use sb_render::presenter::ViewportId;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

/// Keep the time acts from the C# fixture. Replace its placeholder
/// animation bytes with the generated skeleton and clips used by Model.
fn files() -> BTreeMap<String, Vec<u8>> {
    let key = "project/chr/c3000.anibnd.dcx";
    let data = files_of(&fixture("tae_data/er")).remove(key).unwrap();
    let (plain, _) = unwrap_dcx(&data, &Default::default()).unwrap();
    let mut binder = Bnd4::from_bytes(&plain).unwrap();
    binder.files.retain(|f| f.name.as_ref().is_some_and(|s| s.ends_with(".tae")));
    // The version marker in this fixture applies only to a000.
    // With all three acts in the main binder, use one ID range.
    for (i, f) in binder.files.iter_mut().enumerate() {
        f.id = 3_000_000 + i as i32;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("../sb-resources/tests/fixtures/animation_data/anibnds/er/chr");
    let model = root.join("../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx");
    BTreeMap::from([
        (key.to_string(), binder.to_bytes().unwrap()),
        ("game/chr/c3000.chrbnd.dcx".to_string(), fs::read(model).unwrap()),
        ("game/chr/c3000_div00.anibnd.dcx".to_string(), fs::read(dir.join("c2000.anibnd.dcx")).unwrap()),
        ("game/chr/c3000_div01.anibnd.dcx".to_string(), fs::read(dir.join("c2000_div00.anibnd.dcx")).unwrap()),
    ])
}

#[test]
fn project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/playback/ui_project");
    for (name, bytes) in files() {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &bytes).unwrap();
        }
        assert!(fs::read(&path).unwrap() == bytes, "{} needs UPDATE_FIXTURES=1", path.display())
    }
}

#[test]
fn the_graph_shares_playback_and_capture_restores_only_its_own_seek() {
    let world = World::new(ProjectType::ER, &files()).opened();
    let uid = world.source("c3000");
    let animation = world.read(|_, banks| banks.source(uid).unwrap().find_animation(3000).unwrap().1.uid);
    world.call("tae/view/select-source", json!({"view":0,"source":uid})).unwrap();
    world.call("tae/view/select-animation", json!({"view":0,"animation":animation})).unwrap();
    if !gpu::with_card(&world.host) {
        return;
    }
    let id: ViewportId = serde_json::from_value(world.task("tae/viewport/open", json!({"view":0})).unwrap()).unwrap();
    let picture = world.task("tae/viewport/sync", json!({"viewport":id,"reload":false})).unwrap();
    assert_eq!(picture["model"], "c3000");
    assert_eq!(picture["loaded"], true, "{picture}");
    assert_eq!(picture["hasClip"], true, "{picture}");
    assert_eq!(picture["status"]["animation"], animation);
    let body = |on| {
        world.host.shared.update(|s: &mut sb_settings::Settings| {
            s.model_editor.ModelEditor_ModelLoad_Characters = on;
        })
    };
    body(false);
    let rig = world.task("tae/viewport/sync", json!({"viewport":id,"reload":false})).unwrap();
    assert_eq!(rig["loaded"], true, "{rig}");
    assert_eq!(rig["hasClip"], true);
    assert_eq!(rig["status"]["animation"], animation);
    assert!(viewport::synchronize(&world.cx(), 0).unwrap().is_none());
    body(true);
    assert!(viewport::synchronize(&world.cx(), 0).unwrap().is_some());
    let duration = picture["status"]["duration"].as_f64().unwrap();
    let step = picture["status"]["frameDuration"].as_f64().unwrap();
    let graph = world.call("tae/graph", json!({"view":0})).unwrap();
    assert!((graph["length"].as_f64().unwrap() - duration / step).abs() < 0.01);
    gpu::draw(&world.host, id);
    let send = |action: Value| {
        world.call("tae/viewport/control", json!({"viewport":id,"animation":animation,"action":action})).unwrap()
    };
    let status = || world.call("tae/viewport/status", json!(id)).unwrap();
    send(json!({"kind":"Loop","enabled":false}));
    send(json!({"kind":"Speed","value":1.5}));
    assert_eq!(send(json!({"kind":"Play","playing":true}))["playing"], true);
    assert_eq!(send(json!({"kind":"Silence"}))["playing"], true);
    let stopped = send(json!({"kind":"Seek","seconds":0.1*step}));
    assert_eq!(stopped["playing"], false);
    let next = send(json!({"kind":"Step","frames":1}));
    assert_eq!(next["looping"], false);
    assert_eq!(next["speed"], 1.5);
    assert_eq!(next["time"], step.min(duration));
    assert_eq!(send(json!({"kind":"Silence"}))["time"], next["time"]);
    assert!(viewport::synchronize(&world.cx(), 0).unwrap().is_some());
    let pause = || world.read(|project, _| viewport::pause(project, 0, Some(0.)).unwrap());
    let before = pause();
    assert!(world.read(|p, _| before.current(p)));
    assert_eq!(status()["time"], 0.);
    send(json!({"kind":"Meshes","visible":false}));
    send(json!({"kind":"Loop","enabled":true}));
    send(json!({"kind":"Speed","value":2.}));
    world.read(|project, _| before.restore(project)).unwrap();
    assert_eq!(status()["time"], next["time"]);
    assert_eq!(status()["speed"], 2.);
    assert_eq!(status()["looping"], true);
    assert_eq!(status()["meshes"], false);
    let before = pause();
    send(json!({"kind":"Stop"}));
    assert!(!world.read(|p, _| before.current(p)));
    world.read(|project, _| before.restore(project)).unwrap();
    assert_eq!(status()["time"], 0.);
    let stale = json!({"viewport":id,"animation":null,"action":{"kind":"Stop"}});
    assert!(world.call("tae/viewport/control", stale).is_err());
    gpu::release(&world.host, id, || world.call("viewport/release", json!(id)).unwrap());
    assert!(world.call("tae/viewport/status", json!(id)).is_err());
}

/// Two steps can select the very same animation. The second must restart,
/// not advance the first clock again or fall back to auto-play.
#[test]
fn repeated_combo_step_bake_and_single_undo() {
    use ed_tae::tae_edit::history;
    use sb_edit::Edit;
    let world = World::new(ProjectType::ER, &files()).opened();
    let source = world.source("c3000");
    let animation = world.read(|_, banks| banks.source(source).unwrap().find_animation(3000).unwrap().1.uid);
    world.call("tae/view/select-source", json!({"view":0,"source":source})).unwrap();
    world.call("tae/view/select-animation", json!({"view":0,"animation":animation})).unwrap();
    let plan = || world.call("tae/combo/page", json!({"view":0})).unwrap();
    let add = || world.call("tae/combo/add", json!({"view":0,"animation":animation})).unwrap();
    let set = |id: &Value, end| {
        world.call("tae/combo/edit", json!({"id":id,"action":{"kind":"Set","index":0,"start":0,"end":end,"cancel":-1}}))
    };
    assert_eq!(plan()["steps"], json!([]));
    add();
    let old = plan();
    add();
    assert!(set(&old["id"], 0).is_err());
    assert_eq!(plan()["steps"].as_array().unwrap().len(), 2);
    set(&plan()["id"], 0).unwrap();
    let first = plan();
    assert!(world.call("tae/combo/name", json!({"id":first["id"],"number":"3000","replace":null})).is_err());
    // 3000 + 2^32 wraps to an occupied key if cast to i32.
    assert!(world.call("tae/combo/name", json!({"id":first["id"],"number":"4294970296","replace":null})).is_err());
    assert_eq!(
        world.call("tae/combo/name", json!({"id":first["id"],"number":"4599","replace":null})).unwrap(),
        "a000_004599"
    );
    if !gpu::with_card(&world.host) {
        return;
    }
    let id: ViewportId = serde_json::from_value(world.task("tae/viewport/open", json!({"view":0})).unwrap()).unwrap();
    let sync = || world.task("tae/viewport/sync", json!({"viewport":id,"reload":false})).unwrap();
    let status = || world.call("tae/viewport/status", json!(id)).unwrap();
    let advance = |ticket: &Value| world.call("tae/combo/advance", json!({"viewport":id,"ticket":ticket})).unwrap();
    assert_eq!(sync()["hasClip"], true);
    world
        .call(
            "tae/viewport/control",
            json!({"viewport":id,"animation":animation,"action":{"kind":"Loop","enabled":true}}),
        )
        .unwrap();
    world.call("tae/combo/start", json!({"id":first["id"],"index":0})).unwrap();
    let picture = sync();
    let held = &picture["status"];
    assert_eq!(held["combo"], 0);
    assert_eq!(held["playing"], true);
    assert_eq!(held["looping"], false);
    assert!(held["next"].is_number());
    let clear = json!({"id":first["id"],"action":{"kind":"Clear"}});
    assert!(world.call("tae/combo/edit", clear).is_err());
    let previous = world.read(|p, _| viewport::pause(p, 0, Some(0.)).unwrap());
    assert_eq!(status()["next"], Value::Null, "MCP cannot advance the live animation");
    world.read(|p, _| previous.restore(p)).unwrap();
    advance(&held["next"]);
    let waiting = status();
    assert_eq!(waiting["combo"], 1);
    assert_eq!(waiting["pending"], true, "the repeated clip is still being selected");
    let next = sync();
    assert_eq!(next["status"]["combo"], 1);
    assert_eq!(next["status"]["pending"], false);
    assert_eq!(next["status"]["playing"], true);
    advance(&held["next"]);
    assert_eq!(status()["combo"], 1, "a stale ticket is not consumed");
    world.call("tae/combo/stop", first["id"].clone()).unwrap();
    assert_eq!(status()["combo"], Value::Null);
    assert_eq!(status()["looping"], true);
    // Finish a zero-length last step without a draw between start and advance.
    let end_last = |end| {
        world
            .call(
                "tae/combo/edit",
                json!({"id":plan()["id"],"action":{"kind":"Set","index":1,"start":0,"end":end,"cancel":-1}}),
            )
            .unwrap()
    };
    end_last(0);
    world.call("tae/combo/start", json!({"id":plan()["id"],"index":1})).unwrap();
    let last = sync();
    advance(&last["status"]["next"]);
    assert_eq!(status()["combo"], Value::Null);
    assert_eq!(status()["playing"], false);
    assert_eq!(status()["looping"], true);
    end_last(-1);
    set(&plan()["id"], -1).unwrap();
    let bake = |id: &Value| world.task("tae/combo/bake", json!({"id":id,"number":"4599","replace":null}));
    assert!(bake(&first["id"]).is_err());
    let added = bake(&plan()["id"]).unwrap();
    assert_eq!(added["kind"], "Added");
    let verify = |added: bool| {
        world.read(|_, banks| {
            let slot = banks.source(source).unwrap();
            assert_eq!(slot.find_animation(4599).is_some(), added);
            assert_eq!(slot.pending().contains_key(&4599), added);
        })
    };
    verify(true);
    world.call("tae/view/select-animation", json!({"view":0,"animation":added["animation"]})).unwrap();
    let rendered = sync();
    assert_eq!(rendered["hasClip"], true, "pending HKX must be playable before save");
    assert!(rendered["status"]["duration"].as_f64().unwrap() > picture["status"]["duration"].as_f64().unwrap());
    assert!(world.edit(|p| p.undo(history(0))).is_some());
    verify(false);
    assert!(world.edit(|p| p.redo(history(0))).is_some());
    verify(true);
    gpu::release(&world.host, id, || world.call("viewport/release", json!(id)).unwrap());
    world.check_new_clip_conflict(source, 4599);
}
