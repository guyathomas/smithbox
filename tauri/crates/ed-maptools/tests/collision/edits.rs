use super::*;

#[test]
fn cleanup_rechecks_parts_and_selected_high_layer_before_writing() {
    let w = world();
    let page = display(&w, "Cleanup", "Off");
    let map = page["maps"][0]["id"].as_u64().unwrap();
    let scan = || w.call("map/collision/scan", json!({"view":0,"map":map}));
    let cleanup = |names: Value, selected: Option<u32>| json!({"kind":"Cleanup","cleanup":{"map":map,"names":names,"selected":selected}});
    let idle = scan();
    assert_eq!(idle["unused"], json!(["h10_00_00_00_000300.hkx.dcx", "l10_00_00_00_000300.hkx.dcx"]));
    refuse(&w, cleanup(json!(["h10_00_00_00_000100.hkx.dcx"]), None));
    action(&w, cleanup(idle["unused"].clone(), None));
    assert_eq!(scan()["unused"], json!([]));
    let first = select(&w, &["h000100_0000"])[0];
    let high = scan()["high"].clone();
    assert_eq!(high["shared"].as_array().unwrap().len(), 1);
    assert_eq!(high["file"], "h10_00_00_00_000100.hkx.dcx");
    select(&w, &["h000200_0001"]);
    refuse(&w, cleanup(json!([high["file"]]), Some(first)));
    select(&w, &["h000100_0000"]);
    display(&w, "Cleanup", "Off");
    action(&w, cleanup(json!([high["file"]]), Some(first)));
    assert!(scan()["high"]["file"].is_null());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(scan()["high"]["file"], high["file"]);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(scan()["unused"], idle["unused"]);
}

#[test]
fn a_cut_needs_real_intersections_and_cannot_delete_an_entire_body() {
    let w = world();
    let face = paint(&w)["selected"].clone();
    let position = face["position"].clone();
    let cutter = |size: f32| {
        json!({"kind":"SetBox","cutter":{
        "position":position,"size":[size,size,size],"angles":[7.,-11.,3.],"layers":["Low"],"gizmo":true}})
    };
    let preview = || w.call("map/collision/subtract", json!({"view":0}));
    display(&w, "Subtract", "Off");
    refuse(&w, cutter(0.));
    action(&w, cutter(99.));
    let full = preview();
    assert!(full["targets"][0]["removed"].as_u64().unwrap() > 0);
    refuse(&w, json!({"kind":"Subtract"}));
    action(&w, cutter(0.1));
    let cut = preview();
    assert_eq!(cut["targets"][0]["shared"], 1);
    assert!(cut["targets"][0]["cut"].as_u64().unwrap() > 0);
    action(&w, json!({"kind":"Subtract"}));
    let changed = paint(&w);
    assert_ne!(changed["selected"], face);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(paint(&w)["selected"], face);
}

#[test]
fn a_prepared_removal_refuses_a_newer_archive_revision() {
    let w = world();
    let id = sb_contract::DocId(page(&w)["maps"][0]["id"].as_u64().unwrap() as u32);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let names = vec!["h10_00_00_00_000300.hkx.dcx".to_string()];
    let prepared = ed_map::havok_banks::prepare_removal(&cx, id, &names).unwrap();
    let other = vec!["h10_00_00_00_000200.hkx.dcx".to_string()];
    ed_map::havok_banks::remove_collisions(&cx, id, &other).unwrap();
    cx.edit(|project| prepared.run(project)).unwrap_err();
    let scan = w.call("map/collision/scan", json!({"view":0,"map":id.0}));
    assert_eq!(scan["unused"][0], names[0]);
}
