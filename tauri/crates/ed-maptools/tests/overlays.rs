//! Ruler versions and overlays survive a scene reload, but never enter the map history.
mod support;

#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;

use ed_map::session::MapSession;
use sb_settings::Settings;
use serde_json::{json, Value};
use support::{World, MAP, OTHER};

#[test]
fn the_selection_can_place_a_ruler_before_opening_the_viewport() {
    let w = World::new();
    w.open(&[MAP, OTHER]);
    let id = w
        .host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
            Ok(map.entries().find(|(_, _, o)| o.name() == "c1000_9000").unwrap().0)
        })
        .unwrap();
    w.call("map/select", json!({"view":0,"objects":[id],"mode":"Replace"}));
    let page = || w.call("map/ruler/page", json!(0));
    let overview = || w.call("map/overlays/page", json!(0));
    let request = |action: Value| {
        let old = page();
        json!({"view":0,"action":action,"version":old["version"],"instance":old["instance"]})
    };
    let act = |action: Value| w.call("map/ruler/change", request(action));
    assert_eq!(page()["selection"], true);
    let stale = request(json!("Clear"));
    act(json!({"FromSelection":"Start"}));
    assert!(w.try_call("map/ruler/change", stale).is_err());
    let start: [f32; 3] = serde_json::from_value(page()["start"].clone()).unwrap();
    let end = [start[0] + 3., start[1] + 4., start[2]];
    act(json!({"Set":["End",end]}));
    assert_eq!(overview()["ruler"]["distance"], 5.);
    act(json!({"Gizmo":"End"}));
    assert_eq!(page()["selected"], "End");
    act(json!("Measure"));
    assert_eq!(page()["placing"], "Start");
    act(json!("Cancel"));
    assert!(page()["placing"].is_null());
    assert_eq!(overview()["ruler"]["distance"], 5.);
    w.host.shared.update::<Settings, _>(|cfg| {
        cfg.map_editor.QuickView_DisplayTooltip = true;
        cfg.map_editor.QuickView_TargetProperties =
            vec!["Name".into(), "Missing".into(), String::new(), "ModelName".into()];
        cfg.map_editor.MapEditor_Display_Tile_Outlines = true;
    });
    let tooltip = w.call("map/overlays/quick", json!(0));
    assert_eq!(tooltip, json!([["Name", "c1000_9000"], ["ModelName", "c1000"]]));
    w.call("map/overlays/action", json!({"view":0,"action":{"Patrol":null}}));
    assert_eq!(overview()["patrol"], true);
    let viewport = if editor::with_card(&w.host) {
        let id: sb_render::presenter::ViewportId =
            serde_json::from_value(w.call("map/viewport/open", json!({"view":0}))).unwrap();
        let sync = |reload| w.call("map/viewport/sync", json!({"viewport":id,"reload":reload}));
        for reload in [false, true] {
            sync(reload);
            w.call("map/overlays/draw", json!(0));
            let picture = sync(false);
            let labels = picture["labels"].as_array().unwrap();
            assert!(labels.iter().any(|l| l["text"].as_str().unwrap().contains(OTHER)), "{labels:?}");
            let _ = editor::draw(&w.host, id);
            assert_eq!(overview()["ruler"]["distance"], 5.);
        }
        Some(id)
    } else {
        None
    };
    act(json!("Clear"));
    assert_eq!(page()["active"], false);
    assert!(overview()["ruler"].is_null());
    assert_eq!(overview()["patrol"], true);
    if let Some(id) = viewport {
        editor::release(&w.host, id, || w.host.edit_project(w.id, |p| sb_render::editor::release(p, id))).unwrap();
    }
}

#[test]
fn closing_a_view_retires_its_grab_even_if_the_slot_is_reused() {
    use ed_map::session::MapViews;
    let w = World::new();
    let view = w.host.edit_project(w.id, MapViews::open).unwrap();
    let page = |index| w.call("map/ruler/page", json!(index));
    let start = |index| {
        let initial = page(index);
        let request =
            json!({"view":index,"instance":initial["instance"],"version":initial["version"],"action":"Measure"});
        w.call("map/ruler/change", request.clone());
        assert_eq!(page(index)["placing"], "Start");
        request
    };
    start(0);
    let request = start(view);
    w.host.edit_project(w.id, |p| MapViews::close(p, view)).unwrap();
    let next = w.host.edit_project(w.id, MapViews::open).unwrap();
    assert_eq!(view, next);
    assert_ne!(page(next)["instance"], request["instance"]);
    assert!(w.try_call("map/ruler/change", request).is_err());
    assert!(page(next)["placing"].is_null());
    assert_eq!(page(0)["placing"], "Start");
    w.host
        .read_project(w.id, |p| {
            assert!(ed_maptools::capture::current(p, next).is_none());
            assert!(ed_maptools::capture::current(p, 0).is_some());
            Ok(())
        })
        .unwrap();
}
