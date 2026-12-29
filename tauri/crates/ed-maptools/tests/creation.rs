//! Creation commands use the editor's actual project, map and undo history.
mod support;

#[allow(dead_code)] // This fixture only needs the camera and the project lease.
#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;

use ed_map::session::MapSession;
use sb_contract::ProjectType;
use sb_fields::Value as Field;
use sb_io::Vector3;
use serde_json::{json, Value};
use std::fs;
use support::{World, MAP};

fn world() -> World {
    let w = World::with_project(ProjectType::ER, |root| {
        for id in ["c9981", "c9982", "c9983", "c9984", "c9985", "c9985_l"] {
            let path = root.join(format!("chr/{id}.chrbnd.dcx"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
        for id in ["aeg992_824", "aeg992_825", "aeg992_825_l"] {
            let path = root.join(format!("asset/aeg/aeg992/{id}.geombnd.dcx"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
    });
    w.open(&[MAP]);
    w
}

fn target(w: &World) -> Value {
    w.call("map/create/maps", json!(0))[0]["target"].clone()
}

fn targets(w: &World) -> Vec<Value> {
    w.call("map/create/targets", target(w)).as_array().unwrap().clone()
}

fn step(w: &World, editor: &str) {
    w.call("edit/undo", json!({"editor":editor,"view":0}));
}

fn position(w: &World, name: &str, field: &str) -> Option<Vector3> {
    w.host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
            let Some((id, _, _)) = map.entries().find(|(_, _, entry)| entry.name() == name) else { return Ok(None) };
            let Field::Vector3(point) = map.value(id, field)? else { panic!("Expected a vector") };
            Ok(Some(point))
        })
        .unwrap()
}

fn grid(w: &World, source: &str, filter: &str, category: Option<&str>) -> Value {
    let query = json!({"target":target(w),"source":source,"category":category,"filter":filter,"exact":false});
    let page = w.call("map/create/catalog", query.clone());
    let expected: Vec<_> = page["matches"].as_array().unwrap().iter().map(|v| json!([v["id"], v["model"]])).collect();
    json!({"query":query,"expected":expected,"grid":{"columns":2,"rows":2,"x":5,"z":3,"gap":10}})
}

#[test]
fn one_step_per_grid_with_category_filtering_unique_numbers_and_stale_preview_rejection() {
    let w = world();
    let filter = "c9981|c9982|c9983|c9984|c9985";
    let request = grid(&w, "Characters", filter, None);
    assert_eq!(request["expected"].as_array().unwrap().len(), 5);
    let mut fake = request.clone();
    fake["expected"][0][1] = json!("unsaved");
    assert!(w.try_call("map/create/grid", fake).is_err());
    assert_eq!(w.call("map/create/grid", request.clone()).as_array().unwrap().len(), 5);
    assert!(w.try_call("map/create/grid", request).is_err());
    for (name, x, z) in [("c9981", 0., 0.), ("c9982", 5., 0.), ("c9983", 0., 3.), ("c9984", 5., 3.), ("c9985", 15., 0.)]
    {
        assert_eq!(position(&w, &format!("{name}_9000"), "Position"), Some(Vector3::new(x, 0., z)));
    }
    w.call("map/create/grid", grid(&w, "Characters", filter, None));
    assert!(position(&w, "c9981_9001", "Position").is_some());
    step(&w, "map");
    assert!(position(&w, "c9981_9001", "Position").is_none());
    assert!(position(&w, "c9985_9000", "Position").is_some());
    let assets = grid(&w, "Assets", "aeg992_824|aeg992_825", Some("AEG992"));
    assert_eq!(assets["expected"].as_array().unwrap().len(), 2);
    w.call("map/create/grid", assets);
    assert_eq!(position(&w, "AEG992_825_9000", "Position"), Some(Vector3::new(5., 0., 0.)));
    step(&w, "map");
    step(&w, "map");
    assert!(position(&w, "c9985_9000", "Position").is_none());
}

fn template(w: &World, kind: &str, class: &str, copy: Option<u32>) -> Value {
    w.call("map/create/template", json!({"target":target(w),"kind":kind,"class":class,"copy":copy}))
}

fn status(w: &World) -> Value {
    w.call("map/create/template-status", json!(0))
}

fn action(w: &World, op: Value) -> Value {
    let state = status(w);
    json!({"target":target(w),"id":state["id"],"revision":state["placement"]["revision"],"action":op})
}

fn edit(w: &World, id: &Value, path: &str, text: &[&str]) -> Value {
    json!({"target":{"source":"map/template","view":0,"objects":[id]},
        "history":status(w)["history"],"edit":{"kind":"Set","path":path,"text":text}})
}

fn point(w: &World, op: Value) {
    w.call("map/create/point", action(w, op));
}

#[test]
fn replacing_the_desktop_page_disarms_point_placement_only_for_the_last_panel() {
    use sb_render::editor::{check_open, release, release_page};
    use sb_render::presenter::ViewportId;
    let w = world();
    if !editor::with_card(&w.host) {
        return;
    }
    let open = || serde_json::from_value::<ViewportId>(w.call("map/viewport/open", json!({"view":0}))).unwrap();
    let retire = |through| {
        w.host
            .edit_project(w.id, |p| {
                release_page(p, through, ed_map::scene::retire_viewport);
                Ok(())
            })
            .unwrap();
    };
    let old = open();
    let through = w.host.shared.tasks().last_issued();
    let current = open();
    let id = template(&w, "Part", "Enemy", None);
    point(&w, json!({"kind":"Arm"}));
    point(&w, json!({"kind":"At","point":[1,2,3]}));
    let stale = action(&w, json!({"kind":"Place"}));
    editor::release(&w.host, old, || retire(through));
    assert_eq!(status(&w)["placement"]["armed"], true);
    let cx = sb_contract::TaskContext::detached(&w.host, Some(w.id));
    let detached = ed_map::scene::open_capture(&cx, 0).unwrap();
    editor::release(&w.host, current, || retire(w.host.shared.tasks().last_issued()));
    editor::release(&w.host, detached, || {
        cx.edit(|p| {
            assert!(check_open(p, old).is_err());
            assert!(check_open(p, current).is_err());
            assert!(ed_maptools::capture::current(p, 0).is_none());
            check_open(p, detached)?;
            release(p, detached)
        })
    })
    .unwrap();
    let next = open();
    let page = status(&w);
    assert_eq!(page["id"], id);
    assert_eq!(page["placement"]["armed"], false);
    assert!(page["placement"]["point"].is_null());
    assert!(w.try_call("map/create/point", stale).is_err());
    editor::release(&w.host, next, || cx.edit(|p| release(p, next))).unwrap();
}

#[test]
fn template_history_is_independent_and_a_second_point_cannot_inherit_a_stale_click() {
    let w = world();
    let id = template(&w, "Part", "Enemy", None);
    let name = edit(&w, &id, "ModelName", &["c9982"]);
    w.call("props/edit", name.clone());
    w.call("props/edit", edit(&w, &id, "ModelName", &["c9984"]));
    w.call("edit/undo", status(&w)["history"].clone());
    assert!(w.try_call("props/edit", edit(&w, &id, "Position", &["9", "2", "1"])).is_err());
    w.call("props/edit", edit(&w, &id, "Rotation", &["0", "120", "0"]));
    point(
        &w,
        json!({"kind":"Configure","options":{"height":2.5,"keep":false,"auto_name":true,"angles":[null,[90,90],null]}}),
    );
    point(&w, json!({"kind":"Arm"}));
    point(&w, json!({"kind":"At","point":[1,2,3]}));
    let first = action(&w, json!({"kind":"Place"}));
    point(&w, json!({"kind":"At","point":[4,5,6]}));
    assert!(w.try_call("map/create/point", first).is_err());
    point(&w, json!({"kind":"Place"}));
    assert_eq!(position(&w, "c9982_9000", "Position"), Some(Vector3::new(4., 7.5, 6.)));
    assert_eq!(position(&w, "c9982_9000", "Rotation"), Some(Vector3::new(0., -150., 0.)));
    assert_eq!(status(&w)["placement"]["armed"], false);
    let selected = status(&w)["selection"].as_u64().unwrap() as u32;
    point(&w, json!({"kind":"Arm"}));
    point(&w, json!({"kind":"At","point":[1,2,3]}));
    let next = template(&w, "Part", "Enemy", Some(selected));
    assert_ne!(id, next);
    w.call("map/create/hide", json!({"view":0,"id":id}));
    assert_eq!(status(&w)["id"], next);
    assert_eq!(status(&w)["placement"]["armed"], true);
    assert_eq!(status(&w)["placement"]["options"]["keep"], false);
    assert!(w.try_call("props/edit", name).is_err());
    point(&w, json!({"kind":"Place"}));
    assert_eq!(position(&w, "c9982_9001", "Position"), Some(Vector3::new(1., 4.5, 3.)));
    assert_eq!(position(&w, "c9982_9001", "Rotation"), Some(Vector3::new(0., -60., 0.)));
    step(&w, "map");
    assert!(position(&w, "c9982_9001", "Position").is_none());
    assert!(position(&w, "c9982_9000", "Position").is_some());
}

#[test]
fn a_blank_region_a_template_shape_and_a_wrong_parent() {
    let w = world();
    let d = targets(&w).into_iter().find(|choice| choice["kind"] == "Region").unwrap();
    let mut wrong = d.clone();
    wrong["parent"] = json!(1);
    assert!(w.try_call("map/create/blank", json!({"target":target(&w),"destination":wrong})).is_err());
    let id = template(&w, "Region", d["class"].as_str().unwrap(), None);
    let old = status(&w)["shape"].clone();
    let shape = if old == "Box" { "Sphere" } else { "Box" };
    w.call("map/create/shape", json!({"view":0,"id":id,"shape":shape}));
    assert_eq!(status(&w)["shape"], shape);
    w.call("edit/undo", status(&w)["history"].clone());
    assert_eq!(status(&w)["shape"], old);
    w.call("map/create/blank", json!({"target":target(&w),"destination":d}));
    assert!(status(&w)["selection"].is_number());
    step(&w, "map");
    w.call("map/create/hide", json!({"view":0,"id":id}));
    assert!(status(&w).is_null());
}
