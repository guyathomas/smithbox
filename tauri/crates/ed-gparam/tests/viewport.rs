//! A Sekiro map, its generated two map-piece binders and an editable
//! exposure field with two times of day. No game files required.
#[path = "../../sb-render/tests/common/editor.rs"]
mod gpu;
mod world;

use base64::{prelude::BASE64_STANDARD, Engine};
use ed_gparam::viewport;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::{bindings::assert_bindings, ProjectType, TaskContext};
use sb_io::{SoulsFile, Vector3};
use sb_render::viewport_host::ViewportHandles;
use sb_scripts::gparam::{Field, FieldValues, Gparam, GparamVersion, Param};
use sb_settings::Settings;
use serde_json::{json, Value};
use world::{values, World, MAP};

const SCENE: &str = "m11_00_00_00";

fn project() -> World {
    let bank: Value =
        serde_json::from_str(include_str!("../../ed-model/tests/fixtures/model_core/bank/sdt.json")).unwrap();
    let mut files: Vec<_> = bank["Files"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(path, _)| path.ends_with(".msb.dcx") || path.ends_with(".mapbnd.dcx"))
        .map(|(path, bytes)| (path.clone(), BASE64_STANDARD.decode(bytes.as_str().unwrap()).unwrap()))
        .collect();
    let mut file = Gparam::new(GparamVersion::V5);
    file.wide_strings = true;
    let key = "GS Presents - ToneMap-Exposure";
    let field = Field::new(key, key, FieldValues::Float(values(&[(0, 0., 0.), (0, 8., 2.)])));
    let group = "Tone Map[Yebis]".to_string();
    file.params.push(Param { key: group.clone(), name: group, fields: vec![field], comments: vec![] });
    files.push((format!("project/{MAP}"), file.to_bytes().unwrap()));
    World::with_preview(ProjectType::SDT, &files)
}

#[test]
fn bindings() {
    assert_bindings("ed-gparam/viewport", viewport::register)
}

#[test]
fn bloodborne_preview_uses_the_selected_copy_when_both_files_are_open() {
    let create = |exposure| {
        let mut file = Gparam::new(GparamVersion::V3);
        file.wide_strings = true;
        let key = "Yebis-ToneMapExposure";
        let field = Field::new(key, key, FieldValues::Float(values(&[(0, 0., exposure)])));
        let group = "Tone Map[Yebis]".to_string();
        file.params.push(Param { key: group.clone(), name: group, fields: vec![field], comments: vec![] });
        file.to_bytes().unwrap()
    };
    let binder = Bnd4 {
        files: vec![BinderFile {
            name: Some("m21_00_0000.gparam".to_owned()),
            bytes: create(3.),
            ..Default::default()
        }],
        ..Default::default()
    };
    let w = World::with_preview(
        ProjectType::BB,
        &[
            ("game/param/drawparam/m21_00_0000.gparam.dcx".to_owned(), create(2.)),
            ("game/param/drawparam/m21_00_0000.gparambnd.dcx".to_owned(), binder.to_bytes().unwrap()),
        ],
    );
    if !gpu::with_card(&w.host) {
        return;
    }
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let id = viewport::open_capture(&cx, 0).unwrap();
    for (binder, expected) in [(false, "2.000"), (true, "3.000"), (false, "2.000")] {
        w.settings(|settings| settings.GparamEditor_File_List_Display_BB_BND_Files = binder);
        w.show("m21_00_0000", 0, 0);
        let picture = w.run("gparam/viewport/sync", json!({"viewport": id, "reload": false})).unwrap();
        assert_eq!(picture["file"], "m21_00_0000");
        let info = w.call("map/viewport/rendering", json!(id));
        let row = info["channels"].as_array().unwrap().iter().find(|row| row[0] == "Exposure").unwrap();
        assert_eq!(row[1], expected, "binder={binder}");
    }
    gpu::release(&w.host, id, || w.call("viewport/release", json!(id)));
}

#[test]
fn map_lighting_follows_the_open_field_and_capture_settings_are_temporary() {
    let w = project();
    let read = w.call("gparam/viewport/fields", json!(null));
    assert!(read.as_array().unwrap().contains(&json!(["Tone Map[Yebis]", "GS Presents - ToneMap-Exposure"])));
    let maps = w.call("gparam/viewport/maps", json!({"text":"m11+00_00","exact":false}))["maps"].clone();
    assert!(maps.as_array().unwrap().iter().any(|m| m[0] == SCENE));
    if !gpu::with_card(&w.host) {
        return;
    }
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let id = viewport::open_capture(&cx, 0).unwrap();
    let refresh = |reload: bool| {
        let task = w.call("gparam/viewport/sync", json!({"viewport":id,"reload":reload}));
        let result = w.host.shared.tasks().wait(serde_json::from_value(task).unwrap()).unwrap();
        serde_json::from_str::<Value>(&result.into_json().unwrap()).unwrap()
    };
    let sync = || refresh(false);
    let choose = |action| w.try_call("gparam/viewport/choose", json!({"viewport":id,"action":action}));
    let exposure = || {
        let info = w.call("map/viewport/rendering", json!(id));
        info["channels"].as_array().unwrap().iter().find(|row| row[0] == "Exposure").unwrap()[1]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(sync()["map"].is_null());
    w.settings(|settings| {
        settings.GparamEditor_Viewport_Auto_Load_Map = true;
        settings.GparamEditor_Viewport_Follow_Value_Time = true;
    });
    w.show(MAP, 0, 0);
    w.select("values", 1, "Replace");
    let shown = sync();
    assert_eq!(shown["fileMap"], SCENE, "{shown}");
    assert_eq!(shown["map"], SCENE);
    // Three nondegenerate placements and two zero-scale placements in VisualModelBank.
    assert_eq!(shown["count"], 5);
    assert_eq!(shown["hours"], 8.);
    assert_eq!(shown["lit"], true);
    assert_eq!(exposure(), "4.000");
    w.set(1, "Value", json!(["3"]));
    sync();
    assert_eq!(exposure(), "8.000");
    let saved = w.host.shared.get::<Settings>();
    let override_for_capture = viewport::pause(&cx, 0, None, Some(0.), true).unwrap();
    assert!(override_for_capture.bounds.is_some());
    assert_eq!(override_for_capture.map, SCENE);
    assert_eq!(exposure(), "1.000");
    assert_eq!(w.host.shared.get::<Settings>().viewport.Viewport_Render_Mode, saved.viewport.Viewport_Render_Mode);
    assert!(w.host.read_project(w.id, |p| Ok(override_for_capture.current(p))).unwrap());
    let queued = refresh(true);
    assert_eq!(queued["hours"], 8.);
    assert_eq!(exposure(), "1.000");
    let lease = w.host.shared.get::<sb_render::presenter::Viewports>().get(id).unwrap();
    // VisualModelBank places the third triangle a kilometre from the other
    // two. Fitting the whole map makes every triangle smaller than a pixel.
    // Look down at the unit triangle in the XZ plane at the origin instead.
    let viewport = w.host.shared.get::<ViewportHandles>().get(id).unwrap();
    viewport.move_camera(|order| {
        order.camera.look_at(Vector3::new(0.3, 1.0, -0.3), Vector3::new(0.3, 0.0, 0.3), order.settings);
    });
    let detached = lease
        .capture(sb_render::capture::CaptureRequest { size: [153, 101], stable: true, ..Default::default() })
        .unwrap()
        .wait()
        .unwrap();
    assert!(detached.settled);
    assert_eq!(detached.pixels.rgba.len(), 153 * 101 * 4);
    let pixels = &detached.pixels.rgba;
    assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel != &pixels[..4]), "Missing map geometry");
    gpu::draw(&w.host, id);
    drop(lease);
    w.host.read_project(w.id, |p| override_for_capture.restore(p)).unwrap();
    assert_eq!(exposure(), "8.000");
    assert_eq!(sync()["map"], SCENE);
    let pending = viewport::pause(&cx, 0, None, Some(0.), false).unwrap();
    w.undo();
    assert!(!w.host.read_project(w.id, |p| Ok(pending.current(p))).unwrap());
    w.host.read_project(w.id, |p| pending.restore(p)).unwrap();
    sync();
    assert_eq!(exposure(), "4.000");
    choose(json!({"kind":"Frame"})).unwrap();
    assert!(choose(json!({"kind":"Load","map":"not a map"})).is_err());
    choose(json!({"kind":"Unload"})).unwrap();
    assert!(sync()["map"].is_null());
    w.select("values", 0, "Replace");
    let unlit = sync();
    assert!(unlit["map"].is_null());
    assert_eq!(unlit["hours"], 0.);
    assert_eq!(exposure(), "1.000");
    choose(json!({"kind":"Load","map":SCENE})).unwrap();
    assert_eq!(sync()["map"], SCENE);
    gpu::release(&w.host, id, || w.call("viewport/release", json!(id)));
}
