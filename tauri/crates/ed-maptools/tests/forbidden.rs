mod support;

use sb_contract::ProjectType;
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::mfr::{Entry, Mfr};
use serde_json::{json, Value};
use support::{World, MAP};

fn get(w: &World) -> Value {
    w.call("map/forbidden/page", json!(0))
}

fn args(page: &Value, action: Value) -> Value {
    json!({"view":0,"revision":page["revision"],"action":action})
}

fn edit(w: &World, page: &Value, action: Value) -> Value {
    w.call("map/forbidden/edit", args(page, action))
}

#[test]
fn an_absent_companion_can_be_created_then_undone() {
    let w = World::new();
    w.open(&[MAP]);
    let page = get(&w);
    assert!(page["document"].is_null());
    let new = edit(&w, &page, json!({"kind":"Create"}));
    assert_eq!(new["document"]["entries"], json!([]));
    assert!(w.try_call("map/forbidden/edit", args(&new, json!({"kind":"Select","index":0}))).is_err());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert!(get(&w)["document"].is_null());
}

#[test]
fn guarded_fields_grid_fit_copy_delete_and_preserved_mirror() {
    let w = World::with_project(ProjectType::ER, |root| {
        let folder = root.join(format!("map/m10/{MAP}"));
        std::fs::create_dir_all(&folder).unwrap();
        let entry = Entry { axis_z: -Vector3::UNIT_Z, ..Default::default() };
        let doc = Mfr { entries: vec![entry], ..Default::default() };
        std::fs::write(folder.join(format!("{MAP}.mfr.dcx")), doc.to_bytes().unwrap()).unwrap();
    });
    w.open(&[MAP]);
    let selected = edit(&w, &get(&w), json!({"kind":"Select","index":0}));
    let point = edit(&w, &selected, json!({"kind":"Center","point":[301,5,2]}));
    assert_eq!(point["document"]["entries"][0]["outside"], true);
    assert!(w.try_call("map/forbidden/edit", args(&selected, json!({"kind":"Delete"}))).is_err());
    let sized = edit(&w, &point, json!({"kind":"Size","point":[6,4,3]}));
    let rotated = edit(&w, &sized, json!({"kind":"Rotate","point":[0,90,0]}));
    assert_eq!(rotated["document"]["entries"][0]["mirrored"], true);
    let copied = edit(&w, &rotated, json!({"kind":"Duplicate"}));
    assert_eq!(copied["selected"], 1);
    let typed = edit(&w, &copied, json!({"kind":"Type","multi":true}));
    let fitted = edit(&w, &typed, json!({"kind":"FitGrid"}));
    assert_eq!(fitted["document"]["entries"][1]["kind"], 2);
    for e in fitted["document"]["entries"].as_array().unwrap() {
        assert_eq!(e["outside"], false);
    }
    let reset = edit(&w, &fitted, json!({"kind":"Reset"}));
    assert_eq!(reset["document"]["entries"][1]["mirrored"], false);
    let deleted = edit(&w, &reset, json!({"kind":"Delete"}));
    assert_eq!(deleted["selected"], 0);
    assert_eq!(deleted["document"]["entries"].as_array().unwrap().len(), 1);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(get(&w)["document"], reset["document"]);
}
