//! A capture may have no mounted webview. Exercise selection, temporary
//! playback, metadata, read-only operation and release through MCP itself.
use super::super::support::{from_base64, Session};
use super::*;
use sb_servers::mcp_host::{data, scripts};
mod playback;

fn capture(s: &Session, name: &str, mut args: Value) -> Value {
    // Internal host failures are intentionally hidden from MCP clients. Keep
    // the local diagnostic on a failed assertion so a CI failure is actionable.
    let log = sb_core::app_host::log::lines;
    sb_core::app_host::log::init();
    let before = log(0).last().map_or(0, |line| line.number);
    args["width"] = 152.into();
    args["height"] = 96.into();
    let reply = s.request("tools/call", json!({"name":name,"arguments":args}));
    let content = &reply["result"]["content"];
    assert_eq!(content[0]["mimeType"], "image/png", "{name}: {reply:?}, host log: {:?}", log(before));
    let image = from_base64(content[0]["data"].as_str().unwrap());
    assert!(image.starts_with(b"\x89PNG"));
    let info: Value = serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap();
    info["info"]["target"].clone()
}

fn released(w: &World, name: &str) {
    w.host
        .read_project(w.project(), |p| {
            assert!(sb_render::editor::lookup(p, name, 0).is_err());
            Ok(())
        })
        .unwrap();
}

#[test]
fn cutscene_capture_selects_a_cut_and_uses_its_own_camera_unless_given_an_orbit() {
    let w = World::game(ProjectType::ER, |r| {
        sb_render::register(r);
        ed_preview::register(r);
        ed_cutscene::register(r);
        scripts::register(r);
        scene::register(r);
    });
    let file = "cutscene/s10_00_0010.cutscenebnd.dcx";
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ed-cutscene/tests/fixtures/ui_project/game");
    fs::create_dir_all(w.folder.0.join("game/cutscene")).unwrap();
    fs::copy(root.join(file), w.folder.0.join("game").join(file)).unwrap();
    w.set(json!({"Mcp_Allow_Edits":false, "CutsceneEditor_Load_Models":false, "CutsceneEditor_Load_Map":false}));
    w.open();
    let client = w.session();
    assert!(client.tool("render_cutscene", json!({"cut":-1})).1);
    assert!(client.tool("render_cutscene", json!({"file":"s10_00_0010","cut":800})).1);
    if !editor::with_card(&w.host) {
        return;
    }
    let first = capture(&client, "render_cutscene", json!({"file":"s10_00_0010","cut":0,"frame":999}));
    assert_eq!(first["file"], "s10_00_0010");
    assert_eq!(first["cut"], 0);
    assert_eq!(first["frame"].as_f64(), Some(27.));
    assert_eq!(first["throughCutsceneCamera"], true);
    released(&w, "cutscene");
    let second = capture(&client, "render_cutscene", json!({"yaw":25,"frame":1.5}));
    assert_eq!(second["frame"].as_f64(), Some(1.5));
    assert_eq!(second["throughCutsceneCamera"], false);
    released(&w, "cutscene");
}

#[test]
fn graphics_param_capture_uses_the_selected_file_and_restores_the_lighting_override() {
    let w = World::with(|r| {
        sb_render::register(r);
        r.module("ed-map/scene", ed_map::scene::register);
        ed_gparam::register(r);
        data::register(r);
        scene::register(r);
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let bank: Value =
        serde_json::from_slice(&fs::read(root.join("ed-model/tests/fixtures/model_core/bank/sdt.json")).unwrap())
            .unwrap();
    for (path, bytes) in bank["Files"].as_object().unwrap() {
        if path.ends_with(".msb.dcx") || path.ends_with(".mapbnd.dcx") {
            let dest = w.folder.0.join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::write(dest, from_base64(bytes.as_str().unwrap())).unwrap();
        }
    }
    let file = "game/param/drawparam/m11_00_0000.gparam.dcx";
    fs::create_dir_all(w.folder.0.join("game/param/drawparam")).unwrap();
    fs::copy(root.join("ed-gparam/tests/fixtures/ui_project").join(file), w.folder.0.join(file)).unwrap();
    w.set(json!({"Mcp_Allow_Edits":false,"Viewport_Map_Lighting_Hours":11.0}));
    w.open();
    let client = w.session();
    let invalid = client.tool("render_gparam", json!({"mode":"unknown"}));
    assert!(invalid.1 && invalid.0.contains("Unknown mode"), "{invalid:?}");
    assert!(client.tool("render_gparam", json!({"file":"missing"})).1);
    if !editor::with_card(&w.host) {
        return;
    }
    let shot = capture(
        &client,
        "render_gparam",
        json!({"file":" M11_00_0000.gparam.dcx ","map":"m11_00_00_00","mode":" EDITOR ","hours":2.5}),
    );
    assert_eq!(shot["file"], "m11_00_0000");
    assert_eq!(shot["map"], "m11_00_00_00");
    assert_eq!(shot["hours"].as_f64(), Some(2.5));
    assert_eq!(shot["mode"], "editor");
    released(&w, "gparam");
    let normal = capture(&client, "render_gparam", json!({"map":"m11_00_00_00"}));
    assert_eq!(normal["file"], shot["file"]);
    assert_eq!(normal["mode"], "game");
    assert_eq!(normal["hours"].as_f64(), Some(11.));
    released(&w, "gparam");
}

#[test]
fn facegen_framing_presets_use_the_shown_face_without_a_write_permission() {
    let w = World::game(ProjectType::ER, |r| {
        sb_render::register(r);
        ed_preview::register(r);
        ed_facegen::register(r);
        scene::register(r);
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ed-facegen/tests/fixtures/ui_project");
    for file in ["game/regulation.bin", "project/regulation.bin", "game/parts/fg_a_0120.partsbnd.dcx"] {
        let dest = w.folder.0.join(file);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(root.join(file), dest).unwrap();
    }
    w.set(json!({"Mcp_Allow_Edits":false}));
    w.open();
    let client = w.session();
    let invalid = client.tool("render_facegen", json!({"shot":"other"}));
    assert!(invalid.1 && invalid.0.contains("Unknown shot"), "{invalid:?}");
    assert!(client.tool("render_facegen", json!({"id":9999999})).1);
    if !editor::with_card(&w.host) {
        return;
    }
    let face = capture(&client, "render_facegen", json!({"param":"FaceParam","id":0}));
    assert_eq!(face["shot"], "face");
    assert_eq!(face["id"], 0);
    assert_eq!(face["param"], "FaceParam");
    released(&w, "facegen");
    let body = capture(&client, "render_facegen", json!({"shot":"body"}));
    assert_eq!(body["shot"], "body");
    assert_eq!(body["id"], 0);
    released(&w, "facegen");
}

#[test]
fn projectile_capture_restores_the_simulator_after_sampling_the_trajectory() {
    use ed_projectile::projectile_sim::Simulator;
    let w = World::with(|r| {
        sb_render::register(r);
        ed_projectile::register(r);
        scene::register(r);
    });
    w.set(json!({"Mcp_Allow_Edits":false,"ProjectileEditor_Auto_Play_On_Select":true}));
    w.open();
    let client = w.session();
    assert!(client.tool("render_projectile", json!({"param":"missing","id":101})).1);
    if !editor::with_card(&w.host) {
        return;
    }
    let shot = capture(&client, "render_projectile", json!({"param":"Bullet","id":101,"time":12345}));
    assert_eq!(shot["id"], 101);
    assert_eq!(shot["param"], "Bullet");
    assert_eq!(shot["time"], shot["duration"]);
    released(&w, "projectile");
    w.host
        .read_project(w.project(), |p| {
            let shown = p.parts.get::<Simulator>()?.shown(p)?;
            assert_eq!(shown.time, shown.result.unwrap().duration);
            assert!(shown.playing);
            Ok(())
        })
        .unwrap();
}

#[test]
fn effect_capture_indexes_the_binder_and_matches_nearby_ids_for_a_missing_effect() {
    use sb_containers::{binder::FileFlags, BinderFile, Bnd4, DcxType};
    let w = World::game(ProjectType::ER, |r| {
        sb_render::register(r);
        ed_fx::register(r);
        scripts::register(r);
        scene::register(r);
    });
    let bytes = include_bytes!("../../../sb-fxmodel/tests/fixtures/fx_runtime/emitters_ER.fxr");
    let name = r"N:\GR\data\INTERROOT_win64\sfx\effect\f000001007.fxr";
    let binder = Bnd4 {
        files: vec![BinderFile::new(FileFlags::FLAG1, 1007, Some(name.to_owned()), bytes.to_vec())],
        version: "07D7R6".to_owned(),
        ..Default::default()
    };
    let folder = w.folder.0.join("game/sfx");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("sfxbnd_commoneffects.ffxbnd.dcx"),
        sb_containers::write_file(&binder, DcxType::None).unwrap(),
    )
    .unwrap();
    w.set(json!({"Mcp_Allow_Edits":false}));
    w.open();
    let client = w.session();
    let missing = client.tool("render_fx", json!({"id":1008}));
    assert!(missing.1 && missing.0.contains("Nearby IDs: 1007"), "{missing:?}");
    if !editor::with_card(&w.host) {
        return;
    }
    let shot = capture(&client, "render_fx", json!({"id":1007,"time":0.125}));
    assert_eq!(shot["id"], 1007);
    assert_eq!(shot["time"], 0.125);
    assert!(shot["particles"].as_u64().is_some());
    released(&w, "fx");
}
