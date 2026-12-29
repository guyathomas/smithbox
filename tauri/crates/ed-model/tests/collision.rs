//! Collision commands against real Havok graphs, FLVER meshes and model
//! binders. Fixtures are the same C#-authored files as the shape tests.
mod world;
use ed_model::{collision, model_core::history};
use sb_containers::{
    binder::{Bnd4, FileFlags},
    BinderFile,
};
use sb_contract::{DocId, ProjectType, Result, SaveScope};
use sb_edit::Edit;
use sb_io::SoulsFile;
use serde_json::{json, Value};
use world::{binder, model, World};

const OBJECT: &str = "obj/o000100.objbnd.dcx";
const ASSET: &str = "asset/aeg/aeg001/aeg001_003.geombnd.dcx";
const HIGH: &str = "asset/aeg/aeg001/aeg001_003_h.geomhkxbnd.dcx";
const LOW: &str = "asset/aeg/aeg001/aeg001_003_l.geomhkxbnd.dcx";
const MODEL: &str = "aeg001_003";
const ER: &[u8] = include_bytes!("../../sb-collision/tests/fixtures/shapes/er_new.hkx");
const DS3: &[u8] = include_bytes!("../../sb-collision/tests/fixtures/shapes/ds3_new.hkx");

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-model/collision", collision::register)
}

fn entry(name: &str, hkx: &[u8]) -> BinderFile {
    BinderFile::new(FileFlags::FLAG1, 300, Some(format!(r"N:\assets\{name}.hkx")), hkx.to_vec())
}
fn asset_layer(suffix: &str) -> Vec<u8> {
    let files = vec![
        entry(&format!("{MODEL}_{suffix}"), ER),
        BinderFile::new(FileFlags::FLAG1, 301, Some("sibling.bin".into()), vec![39, 91]),
    ];
    Bnd4 { version: "07D7R6".into(), files, ..Bnd4::default() }.to_bytes().unwrap()
}
fn object() -> (World, DocId) {
    let mut files = Bnd4::from_bytes(&binder(&[("o000100", model())])).unwrap();
    files.files.push(entry("o000100", DS3));
    let world = World::of(ProjectType::DS3, &[(OBJECT, files.to_bytes().unwrap())], &[]);
    let id = world.show(0, "o000100").unwrap().unwrap();
    open(&world, id);
    (world, id)
}
fn open(w: &World, id: DocId) {
    w.task::<Value>("model/collision/open", json!({"view":0,"id":id,"layer":"Low"})).unwrap();
}
fn page(w: &World) -> Value {
    w.call("model/collision/page", json!({"view":0})).unwrap()
}
fn run(w: &World, action: Value) -> Result<Value> {
    w.task("model/collision/action", json!({"view":0,"version":page(w)["version"],"action":action}))
}
fn save(w: &World) -> Vec<String> {
    let report = w.save(SaveScope::Current { view: 0 });
    assert!(report.failed.is_empty(), "{report:?}");
    report.saved
}

#[test]
fn pending_face_edits_stale_commit_and_reversible_write() {
    let (w, id) = object();
    let p = page(&w);
    let first = &p["layers"][0];
    assert_eq!(first["exists"], true, "{first}");
    let old = first["counts"][0]["material"].as_u64().unwrap();
    let pick = json!({"layer":"Low","body":0,"triangle":0});
    run(&w, json!({"kind":"Select","pick":pick})).unwrap();
    run(&w, json!({"kind":"Assign","pick":pick,"material":42})).unwrap();
    let q = page(&w);
    assert_eq!(q["selected"]["material"], 42);
    assert_eq!(q["layers"][0]["painted"], 1);
    assert!(!w.is_unsaved(id));
    assert!(run(&w, json!({"kind":"Remap","from":old,"to":3,"layers":["Low"]})).is_err());
    assert!(w
        .task::<Value>("model/collision/action", json!({"view":0,"version":p["version"],"action":{"kind":"Commit"}}))
        .is_err());
    run(&w, json!({"kind":"Commit"})).unwrap();
    assert!(w.is_unsaved(id));
    assert_eq!(page(&w)["changed"], false);
    assert_eq!(save(&w), [OBJECT]);
    assert_eq!(page(&w)["layers"][0]["dirty"], false);
    let updated = Bnd4::from_bytes(&w.saved(OBJECT)).unwrap();
    assert_ne!(updated.files[1].bytes.as_slice(), DS3);
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    assert!(page(&w).is_null());
    open(&w, id);
    assert_eq!(page(&w)["layers"][0]["counts"], first["counts"]);
    assert_eq!(save(&w), [OBJECT]);
    assert!(w.edit(|p| p.redo(history(0))).is_some());
    open(&w, id);
    assert_eq!(page(&w)["layers"][0]["counts"], q["layers"][0]["counts"]);
}

#[test]
fn missing_layer_from_model_and_remap_either_layer() {
    let w = World::of(ProjectType::ER, &[(ASSET, binder(&[(MODEL, model())])), (LOW, asset_layer("l"))], &[]);
    let id = w.show(0, MODEL).unwrap().unwrap();
    open(&w, id);
    let p = page(&w);
    assert_eq!(p["layers"][0]["exists"], false);
    assert_eq!(p["layers"][1]["exists"], true, "{p}");
    run(
        &w,
        json!({"kind":"Display","display":{"layer":"Low","mode":"Off","materials":false,"hidden":[],"create":true}}),
    )
    .unwrap();
    run(&w, json!({"kind":"Source"})).unwrap();
    let options = json!({"meshes":[0,1],"material":76,"simplify":null});
    let targets = json!([{"layer":"High","body":0,"shape":"CompressedMesh"}]);
    run(&w, json!({"kind":"Preview","options":options,"kinds":["CompressedMesh","Box"]})).unwrap();
    assert_eq!(page(&w)["preview"]["triangles"], 2);
    run(&w, json!({"kind":"Preview","options":{"meshes":[],"material":76,"simplify":null},"kinds":["Box"]})).unwrap();
    assert!(page(&w)["preview"].is_null());
    run(&w, json!({"kind":"Create","options":options,"targets":targets,"allowDynamic":false})).unwrap();
    assert_eq!(page(&w)["layers"][0]["exists"], true);
    save(&w);
    assert!(!w.folder.join("project").join(ASSET).exists(), "a new layer must not copy the FLVER binder");
    let high = Bnd4::from_bytes(&w.saved(HIGH)).unwrap();
    assert_eq!(high.files.len(), 1);
    assert!(high.files[0].name.as_ref().unwrap().ends_with("aeg001_003_h.hkx"));
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    open(&w, id);
    assert_eq!(page(&w)["layers"][0]["exists"], true, "a published layer stays present after undo");
    let changed = run(&w, json!({"kind":"Remap","from":76,"to":12,"layers":["High"]})).unwrap();
    assert_eq!(changed["faces"], 2);
    save(&w);
    assert!(!w.folder.join("project").join(ASSET).exists(), "an edited layer must not copy the FLVER binder");
    let reopened = World::of(
        ProjectType::ER,
        &[(ASSET, binder(&[(MODEL, model())])), (LOW, asset_layer("l"))],
        &[(HIGH, w.saved(HIGH))],
    );
    let id = reopened.show(0, MODEL).unwrap().unwrap();
    open(&reopened, id);
    assert_eq!(
        page(&reopened)["layers"][0]["counts"],
        json!([{"material":12,"faces":2,"color":sb_collision::brush::material_color(12)}])
    );
}

#[test]
fn a_held_collision_layer_refreshes_its_digest_on_retry_and_undo() {
    let w = World::of(
        ProjectType::ER,
        &[(ASSET, binder(&[(MODEL, model())])), (LOW, asset_layer("l")), (HIGH, asset_layer("h"))],
        &[],
    );
    let id = w.show(0, MODEL).unwrap().unwrap();
    open(&w, id);
    let before = page(&w)["layers"][0]["counts"].clone();
    run(&w, json!({"kind":"Remap","from":before[0]["material"],"to":85,"layers":["High"]})).unwrap();
    w.expect_held_save(HIGH);
    assert!(w.is_unsaved(id));
    assert!(!w.folder.join("project").join(HIGH).exists());
    save(&w);
    assert!(!w.is_unsaved(id));
    let edited = w.saved(HIGH);
    assert_ne!(Bnd4::from_bytes(&edited).unwrap().files[0].bytes.as_slice(), ER);

    assert!(w.edit(|p| p.undo(history(0))).is_some());
    save(&w);
    assert_ne!(w.saved(HIGH), edited);
    assert!(!w.folder.join("project").join(LOW).exists());
    let reopened = World::of(
        ProjectType::ER,
        &[(ASSET, binder(&[(MODEL, model())])), (LOW, asset_layer("l"))],
        &[(HIGH, w.saved(HIGH))],
    );
    let id = reopened.show(0, MODEL).unwrap().unwrap();
    open(&reopened, id);
    assert_eq!(page(&reopened)["layers"][0]["counts"], before);
}

#[test]
fn a_modified_embedded_file_is_never_overwritten() {
    let (w, id) = object();
    let material = page(&w)["layers"][0]["counts"][0]["material"].clone();
    run(&w, json!({"kind":"Remap","from":material,"to":61,"layers":["Low"]})).unwrap();
    let mut external = Bnd4::from_bytes(&binder(&[("o000100", model())])).unwrap();
    external.files.push(entry("o000100", b"externally edited"));
    let path = w.folder.join("project").join(OBJECT);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let expected = external.to_bytes().unwrap();
    std::fs::write(&path, &expected).unwrap();
    assert!(!w.save(SaveScope::All).failed.is_empty());
    assert_eq!(w.saved(OBJECT), expected);
    assert!(w.is_unsaved(id))
}

#[test]
fn turntable_brush_publish_discard_commit_and_undo() {
    use collision::{
        brush::{Brush, Gesture, Options},
        files::Layer,
    };
    use sb_collision::brush::Placement;
    use sb_io::{Matrix4x4, Vector3};
    use sb_viewport::Ray;

    let (w, id) = object();
    let mut draft = w.read(|p| collision::current(p, 0).unwrap().as_ref().clone());
    let layer = draft.work.layer_mut(Layer::Low).unwrap();
    let world = Matrix4x4::from_rotation_y(0.3) * Matrix4x4::from_translation(Vector3::new(2., 5., -4.));
    let body = &layer.bodies[0];
    let baseline = body.vertices().to_vec();
    let place = Placement::new(body, &world).unwrap();
    let [a, b, c] = body.triangle(0).unwrap();
    let center = ((a + b + c) / 3.).transform(place.world());
    let normal = place.normal(body, 0).unwrap();
    let ray = Ray::new(center + normal * 0.1, -normal);
    let options = Options { brush: Brush::Paint, radius: 0., step: 0.2, strength: 0.3, material: 79, limit: 90. };
    let mut stroke = Gesture::new(options, world);
    assert!(stroke.sample(layer, ray).unwrap());
    assert!(!stroke.sample(layer, ray).unwrap(), "a stationary paint stroke is idempotent");
    let mut raise = Gesture::new(Options { brush: Brush::Raise, ..options }, world);
    assert!(raise.sample(layer, ray).unwrap());
    assert_eq!(layer.moved(), 1);
    let movement = layer.bodies[0]
        .vertices()
        .iter()
        .zip(layer.bodies[0].original_vertices())
        .find_map(|(current, original)| {
            (current != original).then_some((*current - *original).transform_normal(place.world()))
        })
        .unwrap();
    assert!((movement - Vector3::UNIT_Y * options.step).length() < 0.0001);
    assert_eq!(page(&w)["changed"], false);
    w.edit(|p| collision::publish(p, 0, draft.clone(), None));
    assert_eq!(page(&w)["layers"][0]["painted"], 1);
    assert_eq!(page(&w)["layers"][0]["moved"], 1);
    w.edit(|p| {
        assert!(collision::publish(p, 0, draft, None).is_err());
        Ok(())
    });
    run(&w, json!({"kind":"Discard"})).unwrap();
    assert_eq!(page(&w)["changed"], false);
    assert!(!w.is_unsaved(id));
    let mut draft = w.read(|p| collision::current(p, 0).unwrap().as_ref().clone());
    assert!(raise.sample(draft.work.layer_mut(Layer::Low).unwrap(), ray).unwrap());
    w.edit(|p| collision::publish(p, 0, draft, None));
    run(&w, json!({"kind":"Commit"})).unwrap();
    assert!(w.is_unsaved(id));
    assert!(w.edit(|p| p.undo(history(0))).is_some());
    open(&w, id);
    let restored =
        w.read(|p| collision::current(p, 0).unwrap().work.layer(Layer::Low).unwrap().bodies[0].vertices().to_vec());
    assert_eq!(restored, baseline);
    assert_eq!(page(&w)["layers"][0]["dirty"], false);
    assert_eq!(page(&w)["changed"], false);
}

#[test]
fn edited_siblings_are_preserved_and_stale_two_layer_save_is_atomic() {
    let w = World::of(
        ProjectType::ER,
        &[(ASSET, binder(&[(MODEL, model())])), (LOW, asset_layer("l")), (HIGH, asset_layer("h"))],
        &[],
    );
    let id = w.show(0, MODEL).unwrap().unwrap();
    open(&w, id);
    let material = page(&w)["layers"][0]["counts"][0]["material"].clone();
    run(&w, json!({"kind":"Remap","from":material,"to":85,"layers":["Low","High"]})).unwrap();
    let path = w.folder.join("project").join(LOW);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut low = Bnd4::from_bytes(&asset_layer("l")).unwrap();
    low.files[0].bytes.push(3);
    let conflict = low.to_bytes().unwrap();
    std::fs::write(&path, &conflict).unwrap();
    assert!(!w.save(SaveScope::All).failed.is_empty());
    assert_eq!(w.saved(LOW), conflict);
    assert!(!w.folder.join("project").join(HIGH).exists());
    assert!(w.is_unsaved(id));
    low.files[0].bytes.pop();
    low.files[1].bytes.push(55);
    std::fs::write(path, low.to_bytes().unwrap()).unwrap();
    save(&w);
    let updated = Bnd4::from_bytes(&w.saved(LOW)).unwrap();
    assert_eq!(updated.files[1].bytes, low.files[1].bytes);
    assert_ne!(updated.files[0].bytes.as_slice(), ER);
    assert_ne!(Bnd4::from_bytes(&w.saved(HIGH)).unwrap().files[0].bytes.as_slice(), ER);
}

/// Model Editor project for the asset-layer and grass browser tests.
#[test]
fn asset_browser_fixture() {
    use std::{fs, path::Path};
    let mut flver = model();
    flver.header.unk68 = 4;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_asset/game");
    for (name, bytes) in [(ASSET, binder(&[(MODEL, flver)])), (LOW, asset_layer("l"))] {
        let path = root.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &bytes).unwrap();
        }
        assert!(fs::read(&path).unwrap() == bytes, "{} is stale: UPDATE_FIXTURES=1", path.display());
    }
}

#[test]
fn embedded_edit_preserves_newer_flver_bytes_and_tracks_subsequent_writes() {
    use ed_model::model_core::ObjectKind;
    use ed_model::model_edits::{EditFields, FieldEdit};
    let (w, id) = object();
    let path = w.folder.join("project").join(OBJECT);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut disk = Bnd4::from_bytes(&binder(&[("o000100", model())])).unwrap();
    disk.files.push(entry("o000100", DS3));
    let mut external = model();
    external.materials[0].name = "External".into();
    let kept = external.to_bytes().unwrap();
    disk.files[0].bytes.clone_from(&kept);
    std::fs::write(&path, disk.to_bytes().unwrap()).unwrap();
    let material = page(&w)["layers"][0]["counts"][0]["material"].clone();
    run(&w, json!({"kind":"Remap","from":material,"to":62,"layers":["Low"]})).unwrap();
    save(&w);
    let saved = Bnd4::from_bytes(&w.saved(OBJECT)).unwrap();
    assert_eq!(saved.files[0].bytes, kept);
    assert_ne!(saved.files[1].bytes.as_slice(), DS3);
    // A real FLVER edit still writes and establishes a new clean revision.
    w.edit(|p| {
        let material = world::bank(p).open(id)?.objects(ObjectKind::Material)[0];
        let edit = FieldEdit::set_field(material, "Name", "Model edit".to_owned());
        let action = EditFields::new(p, id, vec![edit])?.unwrap();
        p.execute(history(0), Box::new(action))
    });
    save(&w);
    let mut newer = Bnd4::from_bytes(&w.saved(OBJECT)).unwrap();
    let actual = sb_assets::flver::flver2::Flver2::from_bytes(&newer.files[0].bytes).unwrap();
    assert_eq!(actual.materials[0].name, "Model edit");
    newer.files[0].bytes.clone_from(&kept);
    std::fs::write(&path, newer.to_bytes().unwrap()).unwrap();
    run(&w, json!({"kind":"Remap","from":62,"to":67,"layers":["Low"]})).unwrap();
    save(&w);
    assert_eq!(Bnd4::from_bytes(&w.saved(OBJECT)).unwrap().files[0].bytes, kept);
}
