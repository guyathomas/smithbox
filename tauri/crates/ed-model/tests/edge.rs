//! Sekiro object EDGE authoring, using the production commands, history
//! and binder writer. Map placement data comes from the C# bank fixture.
mod world;
use ed_model::{
    edge,
    model_core::{history, ModelViews, ObjectKind},
};
use sb_containers::binder::Bnd4;
use sb_contract::{list::SelectMode, DocId, ErrorCode, ProjectType, Result, SaveScope};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_mapfiles::edge::Edge;
use serde_json::{json, Value};
use world::{binder, model, World};

const MODEL: &str = "o000100";
const FILE: &str = "obj/o000100.objbnd.dcx";

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-model/edge", edge::register)
}

fn object() -> (World, DocId) {
    let w = World::of(ProjectType::SDT, &[(FILE, binder(&[(MODEL, model())]))], &[]);
    let id = w.show(0, MODEL).unwrap().unwrap();
    (w, id)
}

fn page(w: &World, id: DocId) -> Value {
    w.call("model/edge/page", json!({"view":0,"id":id})).unwrap()
}

fn request(w: &World, before: &Value, action: Value) -> Result<Value> {
    w.call("model/edge/action", json!({"stamp":before["stamp"],"action":action}))
}

fn act(w: &World, p: &mut Value, action: Value) {
    *p = request(w, p, action).unwrap()
}

fn count(p: &Value) -> usize {
    p["entries"].as_array().unwrap().len()
}

fn property_eye(w: &World, id: DocId, index: usize) -> Value {
    let objects = w.objects(id, ObjectKind::Edge);
    w.edit(|p| ModelViews::select(p, 0, &objects, SelectMode::Replace));
    w.set(|settings| settings.ModelEditor_Properties_Auto_Open_Tree = false);
    let target = json!({"source":"model/objects","objects":objects,"view":0});
    let rows: Value = w.call("props/rows", json!({"target":target,"open":["Edges"]})).unwrap();
    let path = format!("Edges[{index}]");
    let entry = rows["rows"].as_array().unwrap().iter().find(|r| r["path"] == path).unwrap();
    let decoration = entry["decorations"].as_array().unwrap().iter().find(|d| d["name"] == "model/frame-edge").unwrap();
    assert_eq!(decoration["data"]["index"], index);
    decoration["data"].clone()
}

#[test]
fn property_eye_frames_a_read_only_map_entry_without_an_existing_edge_session() {
    let (w, id) = World::with_map_edge(&[]);
    let eye = property_eye(&w, id, 0);
    w.call::<()>("model/edge/frame-entry", eye.clone()).unwrap();
    let selected = page(&w, id);
    assert_eq!(selected["selected"], 0);
    assert_eq!(selected["mode"], "Off");
    assert_eq!(selected["editable"], false);
    assert!(!w.is_unsaved(id));
    w.edit(|p| ModelViews::select(p, 0, &[], SelectMode::Replace));
    let stale = w.call::<()>("model/edge/frame-entry", eye).unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    assert_eq!(page(&w, id)["stamp"], selected["stamp"]);
}

#[test]
fn property_eye_rejects_a_reordered_edge_list_and_preserves_the_current_drawing_mode() {
    let (w, id) = object();
    let mut p = page(&w, id);
    act(&w, &mut p, json!({"kind":"Mode","mode":"DrawHang"}));
    for x in [0, 1, 2] {
        act(&w, &mut p, json!({"kind":"Place","position":[x,0,0]}));
    }
    let eye = property_eye(&w, id, 0);
    w.call::<()>("model/edge/frame-entry", eye.clone()).unwrap();
    p = page(&w, id);
    assert_eq!(p["mode"], "DrawHang");
    assert_eq!(p["selected"], 0);
    assert_eq!(p["drawing"], false);
    act(&w, &mut p, json!({"kind":"Delete"}));
    assert_eq!(count(&p), 1);
    // The old index now names the surviving segment.
    let stale = w.call::<()>("model/edge/frame-entry", eye).unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    assert_eq!(page(&w, id)["stamp"], p["stamp"]);
}

#[test]
fn draw_extend_and_move_a_shared_vertex_as_one_edit() {
    let (w, id) = object();
    let mut p = page(&w, id);
    assert_eq!(p["editable"], true);
    assert!(p["id"].is_null());
    act(&w, &mut p, json!({"kind":"Mode","mode":"DrawHang"}));
    for x in [0., 0.00001] {
        act(&w, &mut p, json!({"kind":"Place","position":[x,0,0]}));
        assert_eq!(p["first"], true);
        assert_eq!(count(&p), 0);
        assert!(!w.is_unsaved(id));
    }
    for x in [1, 2] {
        act(&w, &mut p, json!({"kind":"Place","position":[x,0,0]}));
    }
    assert_eq!(p["id"], 100);
    assert_eq!(p["file"], "e000100.edge");
    assert_eq!(p["created"], true);
    assert_eq!(p["drawing"], true);
    assert_eq!(count(&p), 2);
    assert_eq!(p["entries"][0]["group"], p["entries"][1]["group"]);
    assert_eq!(p["entries"][0]["variation"], 0);
    act(&w, &mut p, json!({"kind":"Finish"}));
    act(&w, &mut p, json!({"kind":"Select","index":0,"point":2}));
    assert_eq!(p["picked"], json!(["Vertex", 2, 2]));
    let captured = p.clone();
    let moved = json!([1.0, 1.0, 0.0]);
    act(&w, &mut p, json!({"kind":"Move","position":moved}));
    assert_eq!(p["entries"][0]["b"], moved);
    assert_eq!(p["entries"][1]["a"], moved);
    assert!(request(&w, &captured, json!({"kind":"DeletePoint"})).is_err());
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert!(request(&w, &p, json!({"kind":"DeletePoint"})).is_err());
    p = page(&w, id);
    assert!(p["picked"].is_null());
    assert_eq!(p["entries"], captured["entries"]);
    act(&w, &mut p, json!({"kind":"Split","at":0.5}));
    assert_eq!(count(&p), 3);
    act(&w, &mut p, json!({"kind":"DeleteChain"}));
    assert_eq!(count(&p), 0);
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert_eq!(count(&page(&w, id)), 3);
}

#[test]
fn grapple_defaults_and_repairs_survive_the_binder_round_trip() {
    let (w, id) = object();
    let mut p = page(&w, id);
    act(&w, &mut p, json!({"kind":"Mode","mode":"AddGrapple"}));
    act(&w, &mut p, json!({"kind":"Place","position":[1,2,3]}));
    let first = &p["entries"][0];
    assert_eq!(first["variation"], 1);
    assert_eq!(first["kind"], "Grapple");
    assert_eq!(first["pull_flag"], 1.0);
    assert_eq!(p["picked"][0], "Grapple");
    assert!(first["pull"][1].as_f64().unwrap() > 2.);
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert!(page(&w, id)["id"].is_null());
    assert!(w.edit(|p| p.redo(history(0))).is_some());
    p = page(&w, id);
    act(&w, &mut p, json!({"kind":"Select","index":0,"point":null}));
    act(&w, &mut p, json!({"kind":"Duplicate"}));
    assert_eq!(p["issues"][0]["kind"], "Duplicate");
    act(&w, &mut p, json!({"kind":"Fix","issue":0}));
    assert_eq!(count(&p), 1);
    let mut row = p["entries"][0].clone();
    row["b"] = row["a"].clone();
    row["pull_flag"] = json!(0.);
    act(&w, &mut p, json!({"kind":"Set","row":row}));
    assert_eq!(p["issues"].as_array().unwrap().len(), 2);
    act(&w, &mut p, json!({"kind":"FixAll"}));
    assert_eq!(p["issues"], json!([]));
    let path = w.folder.join("project").join(FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut other = model();
    other.materials[0].name = "Later material edit".into();
    let external = binder(&[(MODEL, other)]);
    std::fs::write(&path, &external).unwrap();
    let report = w.save(SaveScope::All);
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(page(&w, id)["created"], false);
    let binder = Bnd4::from_bytes(&w.saved(FILE)).unwrap();
    assert_eq!(binder.files.len(), 2);
    assert_eq!(binder.files[0].bytes, Bnd4::from_bytes(&external).unwrap().files[0].bytes);
    let entry = &binder.files[1];
    assert_eq!(entry.id, 1300);
    assert!(entry.name.as_ref().unwrap().ends_with("e000100.edge"));
    assert_eq!(Edge::from_bytes(&entry.bytes).unwrap(), w.doc(id, |doc| doc.edge().unwrap().data.as_ref().clone()));
    let again = World::of(ProjectType::SDT, &[(FILE, w.saved(FILE))], &[]);
    let id = again.show(0, MODEL).unwrap().unwrap();
    assert_eq!(page(&again, id)["entries"], p["entries"]);
}

#[test]
fn stale_or_invalid_commands_do_not_change_the_file() {
    let (w, id) = object();
    let p = page(&w, id);
    for request_body in [
        json!({"kind":"Move","position":[1,0,0]}),
        json!({"kind":"Place","position":[1,0,0]}),
        json!({"kind":"Select","index":4,"point":2}),
        json!({"kind":"Delete"}),
    ] {
        assert!(request(&w, &p, request_body).is_err());
    }
    w.call::<()>("model/edge/hide", json!({"view":0})).unwrap();
    let mut open = page(&w, id);
    assert!(request(&w, &p, json!({"kind":"Create"})).is_err());
    assert!(!w.is_unsaved(id));
    act(&w, &mut open, json!({"kind":"Create"}));
    assert_eq!(open["created"], true);
    assert!(request(&w, &open, json!({"kind":"Create"})).is_err());
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert!(page(&w, id)["id"].is_null());
}

#[test]
fn a_placed_map_file_is_visible_and_read_only() {
    let (w, id) = World::with_map_edge(&[]);
    let mut p = page(&w, id);
    assert_eq!(p["collision"], "h000003");
    assert_eq!(p["editable"], false);
    assert!(count(&p) > 0);
    act(&w, &mut p, json!({"kind":"Select","index":0,"point":null}));
    act(&w, &mut p, json!({"kind":"Frame"}));
    for body in [json!({"kind":"Delete"}), json!({"kind":"FixAll"}), json!({"kind":"Mode","mode":"DrawHug"})] {
        assert!(request(&w, &p, body).is_err());
    }
    assert!(!w.is_unsaved(id));
}

#[test]
fn object_browser_fixture() {
    use std::{fs, path::Path};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_edge/game").join(FILE);
    let mut object = model();
    // The Sekiro loader requires this bit for version 0x2001A. Browser
    // saves run through the same game file check as the desktop.
    object.header.unk68 = 4;
    let bytes = binder(&[(MODEL, object)]);
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &bytes).unwrap();
    }
    assert!(fs::read(&path).unwrap() == bytes, "{} is stale: UPDATE_FIXTURES=1", path.display());
}
