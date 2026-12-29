//! A map, its real FX binder and a software or hardware viewport. No installed game.
#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;
mod support;

use sb_containers::{binder::FileFlags, BinderFile, Bnd4, DcxType};
use sb_contract::{ProjectType, TaskContext};
use sb_fields::ObjectValue;
use sb_io::Vector3;
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use sb_render::presenter::ViewportId;
use sb_settings::Settings;
use serde_json::{json, Value};
use std::fs;
use support::{World, MAP};

fn place(list: &mut dyn MsbParam, kind: &str, name: &str, effect: i32, x: f32) {
    let kind = list.kinds().iter().position(|item| item.name == kind).unwrap();
    let mut item = ObjectValue::new(list.describe_kind(kind).unwrap());
    sb_fields::set(&mut item, "Name", name.to_owned().into()).unwrap();
    sb_fields::set(&mut item, "Position", Vector3::new(x, 0., 0.).into()).unwrap();
    sb_fields::set(&mut item, "EffectID", effect.into()).unwrap();
    list.insert(list.len(), &item).unwrap();
}

fn world() -> World {
    World::with_project(ProjectType::ER, |root| {
        let mut map = MapFile::new(ProjectType::ER).unwrap();
        place(map.regions_mut(), "SFX", "Torch", 1007, 0.);
        place(map.regions_mut(), "WindSFX", "Breeze", 1008, 150.);
        place(map.regions_mut(), "SFX", "Unused", -1, 10.);
        map.rebuild_models(MAP);
        let files = vec![BinderFile::new(
            FileFlags::FLAG1,
            1007,
            Some("f000001007.fxr".to_owned()),
            include_bytes!("../../sb-fxmodel/tests/fixtures/fx_runtime/emitters_ER.fxr").to_vec(),
        )];
        let binder = Bnd4 { files, version: "07D7R6".into(), ..Bnd4::default() };
        let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/live_preview/project");
        for (name, bytes) in [
            (format!("map/mapstudio/{MAP}.msb.dcx"), map.to_bytes().unwrap()),
            ("sfx/sfxbnd_commoneffects.ffxbnd.dcx".into(), sb_containers::write_file(&binder, DcxType::None).unwrap()),
        ] {
            let fixture = sample.join(&name);
            if std::env::var_os("UPDATE_FIXTURES").is_some() {
                fs::create_dir_all(fixture.parent().unwrap()).unwrap();
                fs::write(&fixture, &bytes).unwrap();
            }
            assert!(fs::read(&fixture).unwrap() == bytes);
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    })
}

#[test]
fn a_map_plays_only_the_visible_effects_in_range() {
    let w = world();
    let page = || w.call("map/effects/page", json!(0));
    assert_eq!(page()["available"], false);
    ed_fx::core::load(&TaskContext::detached(&w.host, Some(w.id))).unwrap();
    assert_eq!(page()["available"], true);
    if !editor::with_card(&w.host) {
        return;
    }
    w.open(&[MAP]);
    w.host.shared.update::<Settings, _>(|s| {
        let m = &mut s.map_editor;
        m.MapEditor_Display_Effects = true;
        m.MapEditor_Effects_Sfx = true;
        m.MapEditor_Effects_WindSfx = true;
        m.MapEditor_Effects_Selected_Only = false;
        m.MapEditor_Effects_Max_Count = 2;
        m.MapEditor_Effects_Max_Distance = 1000.;
    });
    let id: ViewportId = serde_json::from_value(w.call("map/viewport/open", json!({"view":0}))).unwrap();
    w.call("map/viewport/sync", json!({"viewport":id,"reload":false}));
    // Extending the visible set must not restart the first effect.
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let (stage, assets) = cx.read(|p| Ok((ed_map::scene::stage(p, 0)?, ed_map::scene::resources(p, 0)?))).unwrap();
    let one = ed_fx::display::Library::load(&cx, &stage, &assets, &[1007]).unwrap();
    let both = ed_fx::display::Library::load(&cx, &stage, &assets, &[1007, 1008]).unwrap();
    assert!(std::sync::Arc::ptr_eq(one.effect(1007).unwrap(), both.effect(1007).unwrap()));
    let refresh = || w.call("map/effects/refresh", json!({"view":0,"viewport":id,"reload":false}));
    let action = |action: Value| w.call("map/effects/action", json!({"view":0,"action":action}));
    refresh();
    let all = page();
    assert_eq!(all["total"], 2, "{all}");
    assert_eq!(all["rows"][0]["name"], "Torch");
    assert_eq!(all["rows"][1]["name"], "Breeze");
    // Check the limit and the range at the initial camera before auto-framing the map.
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_Effects_Max_Count = 1);
    refresh();
    assert_eq!(page()["rows"], json!([all["rows"][0]]));
    w.host.shared.update::<Settings, _>(|s| {
        s.map_editor.MapEditor_Effects_Max_Count = 2;
        s.map_editor.MapEditor_Effects_Max_Distance = 100.;
    });
    refresh();
    assert_eq!(page()["rows"], json!([all["rows"][0]]));
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_Effects_Max_Distance = 1000.);
    refresh();
    editor::draw(&w.host, id);
    let playing = page();
    assert_eq!(playing["playing"], 1, "{playing}");
    assert_eq!(playing["missing"], 1);
    action(json!("Pause"));
    assert_eq!(page()["mode"], "Paused");
    action(json!({"Speed":2.5}));
    assert_eq!(page()["speed"], 2.5);
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_Effects_Max_Distance = 1.);
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_Effects_Selected_Only = true);
    refresh();
    assert_eq!(page()["rows"], json!([]));
    w.call("map/select", json!({"view":0,"objects":[all["rows"][1]["object"]],"mode":"Replace"}));
    refresh();
    assert_eq!(page()["rows"], json!([all["rows"][1]]));
    action(json!("Stop"));
    refresh();
    assert_eq!(page()["rows"], json!([]));
    action(json!("Restart"));
    refresh();
    assert_eq!(page()["rows"], json!([all["rows"][1]]));
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_Effects_WindSfx = false);
    refresh();
    assert_eq!(page()["rows"], json!([]));
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_Display_Effects = false);
    refresh();
    assert_eq!(page()["playing"], 0);
    editor::release(&w.host, id, || cx.edit(|p| sb_render::editor::release(p, id))).unwrap();
}
