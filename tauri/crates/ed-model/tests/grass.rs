//! Building sidecars from the same synthetic asset the browser opens.
mod world;
use ed_model::{
    grass,
    model_core::{history, ModelBank},
};
use sb_containers::binder::Bnd4;
use sb_contract::{DocId, ProjectType, Result, SaveScope};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_mapfiles::grass::Grass;
use serde_json::{json, Value};
use world::{binder, model, World};

const MODEL: &str = "aeg001_003";
const FILE: &str = "asset/aeg/aeg001/aeg001_003.geombnd.dcx";
const ASSET: &[u8] = include_bytes!("fixtures/ui_asset/game/asset/aeg/aeg001/aeg001_003.geombnd.dcx");

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-model/grass", grass::register)
}

fn loaded() -> (World, DocId) {
    let w = World::of(ProjectType::ER, &[(FILE, ASSET.to_vec())], &[]);
    let doc = w.show(0, MODEL).unwrap().unwrap();
    (w, doc)
}

fn page(w: &World, doc: DocId) -> Value {
    w.task("model/grass/inspect", json!({"view":0,"id":doc,"angle":180})).unwrap()
}

fn args(p: &Value, density: f32) -> Value {
    let meshes: Vec<_> = p["meshes"].as_array().unwrap().iter().rev().map(|m| &m["object"]).collect();
    json!({"request":{"view":0,"id":p["id"],"angle":p["angle"]},"meshes":meshes,"version":p["version"],"densities":[0.0,density,0.0,0.0,0.0,0.0]})
}

fn build(w: &World, value: Value) -> Result<Value> {
    w.task("model/grass/build", value)
}

fn file(w: &World, id: DocId) -> Option<(u32, Grass)> {
    w.read(|p| {
        let grass = p.parts.get::<ModelBank>().ok()?.open(id).ok()?.grass()?;
        Some((grass.object, grass.data.as_ref().clone()))
    })
}

#[test]
fn build_undo_publish_and_rebuild_keep_object_identity() {
    let (w, id) = loaded();
    let p = page(&w, id);
    assert_eq!(p["meshes"].as_array().unwrap().len(), 2);
    assert!(p["existing"].is_null());
    let made = build(&w, args(&p, 0.75)).unwrap();
    assert_eq!(made["faces"], 2);
    let (object, first) = file(&w, id).unwrap();
    grass::build::check(&first).unwrap();
    assert!(first.vertices.iter().all(|v| v.grass_densities[1] == 0.75));
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert!(file(&w, id).is_none());
    assert!(w.edit(|p| p.redo(history(0))).is_some());
    assert_eq!(file(&w, id).unwrap().0, object);
    assert_eq!(page(&w, id)["created"], true);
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
    let [model, side] = binder.files.as_slice() else { panic!("unexpected binder contents") };
    assert_eq!(model.bytes, Bnd4::from_bytes(&external).unwrap().files[0].bytes);
    assert_eq!(side.id, model.id + 1000);
    assert!(side.name.as_ref().unwrap().ends_with("aeg001_003.grass"));
    assert_eq!(Grass::from_bytes(&side.bytes).unwrap(), first);
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert_eq!(file(&w, id).unwrap(), (object, first.clone()), "undo must not remove a published file");
    let mut request = args(&page(&w, id), 1.5);
    request["meshes"].as_array_mut().unwrap().pop();
    assert_eq!(build(&w, request).unwrap()["faces"], 1);
    assert_eq!(file(&w, id).unwrap().0, object);
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert_eq!(file(&w, id).unwrap(), (object, first));
}

#[test]
fn a_held_grass_addition_is_recorded_on_retry_and_can_be_edited_again() {
    let (w, id) = loaded();
    build(&w, args(&page(&w, id), 0.75)).unwrap();
    w.expect_held_save(FILE);
    assert!(w.is_unsaved(id));
    assert_eq!(page(&w, id)["created"], true);
    assert!(!w.folder.join("project").join(FILE).exists());

    assert_eq!(w.save(SaveScope::All).saved, [FILE]);
    assert!(!w.is_unsaved(id));
    assert_eq!(page(&w, id)["created"], false);
    build(&w, args(&page(&w, id), 1.5)).unwrap();
    assert_eq!(w.save(SaveScope::All).saved, [FILE]);
    let binder = Bnd4::from_bytes(&w.saved(FILE)).unwrap();
    assert_eq!(binder.files.len(), 2);
    let saved = Grass::from_bytes(&binder.files[1].bytes).unwrap();
    assert_eq!(saved, file(&w, id).unwrap().1);
    assert!(saved.vertices.iter().all(|v| v.grass_densities[1] == 1.5));
}

#[test]
fn invalid_and_stale_builds_do_not_dirty_the_model() {
    let (w, id) = loaded();
    let p = page(&w, id);
    let mut request = args(&p, 1.);
    assert!(build(&w, args(&p, 0.)).is_err());
    request["meshes"] = json!([p["meshes"][0]["object"], u32::MAX]);
    assert!(build(&w, request).is_err());
    let mut request = args(&p, 1.);
    request["request"]["angle"] = json!(181);
    assert!(build(&w, request).is_err());
    assert!(!w.is_unsaved(id));
    let request = args(&p, 1.);
    build(&w, request).unwrap();
    let before = file(&w, id);
    assert!(build(&w, args(&p, 0.4)).is_err());
    assert_eq!(file(&w, id), before);
}

#[test]
fn sekiro_objects_cannot_receive_grass() {
    let w = World::of(ProjectType::SDT, &[("obj/o000100.objbnd.dcx", binder(&[("o000100", model())]))], &[]);
    let id = w.show(0, "o000100").unwrap().unwrap();
    let p = page(&w, id);
    assert!(p["unavailable"].is_string());
    assert!(build(&w, args(&p, 1.)).is_err());
    assert!(!w.is_unsaved(id));
}
