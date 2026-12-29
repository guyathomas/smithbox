use super::*;
use ed_map::{
    havok_banks::HavokFiles,
    session::{EntityKind, FileKind, MapSession},
};
use sb_containers::Bnd4;

fn templates(root: &Path) {
    files(root);
    let single = single_body();
    for layer in ["l", "h"] {
        let mut bxf = Bxf4::default();
        for id in [100, 200, 300] {
            let name = format!("data\\{layer}10_00_00_00_{id:06}.hkx.dcx");
            bxf.files.push(BinderFile::new(FileFlags::FLAG1, id, Some(name), single.clone()));
        }
        let (h, d) = bxf.write().unwrap();
        write(root, &format!("map/m10/{MAP}/{layer}10_00_00_00.hkxbhd"), &h);
        write(root, &format!("map/m10/{MAP}/{layer}10_00_00_00.hkxbdt"), &d);
    }
}

fn world() -> World {
    let w = World::with_project(ProjectType::ER, templates);
    w.open(&[MAP]);
    w
}

fn extras(root: &Path) {
    templates(root);
    let path = format!("map/mapstudio/{MAP}.msb.dcx");
    let mut map = MapFile::from_bytes(&fs::read(root.join(&path)).unwrap()).unwrap();
    let mut model = Model::new_of(0);
    model.name = "m000007".into();
    for i in 0..2 {
        let mut part = Part::new_of(0);
        part.name = format!("m000007_{i:04}");
        part.model_name = Some(model.name.clone());
        part.position = Vector3::new(i as f32 * 10., 8., 0.);
        part.scale = Vector3::new(if i == 0 { -2. } else { 1. }, 1., 1.);
        map.parts.entries.push(part);
    }
    map.models.entries.push(model);
    write(root, &path, &map.to_bytes().unwrap());
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-collision/tests/fixtures");
    let mut model = Bnd4 { version: "07D7R6".into(), ..Default::default() };
    model.files.push(BinderFile::new(
        FileFlags::FLAG1,
        0,
        Some(format!("{MAP}_000007.flver")),
        fs::read(fixture.join("collision_geometry/models/flver2_2001A_le.flver")).unwrap(),
    ));
    write(root, &format!("map/m10/{MAP}/{MAP}_000007.mapbnd.dcx"), &model.to_bytes().unwrap());
    let mut bxf = Bxf4::default();
    bxf.files.push(BinderFile::new(
        FileFlags::FLAG1,
        10,
        Some("data\\f10_00_00_00_000100.hkx.dcx".into()),
        fs::read(fixture.join("fall_walls/er.hkx")).unwrap(),
    ));
    let (h, d) = bxf.write().unwrap();
    write(root, &format!("map/m10/{MAP}/f10_00_00_00.hkxbhd"), &h);
    write(root, &format!("map/m10/{MAP}/f10_00_00_00.hkxbdt"), &d);
}

fn target(w: &World) -> Value {
    json!({"view":0,"map":page(w)["maps"][0]["id"]})
}
fn primitive(w: &World, number: &str) -> Value {
    json!({"target":target(w),"number":number,"layers":["High","Low"],
        "shape":{"kind":"Square","width":4.,"length":6.},"material":9,"up":true,"fall":null})
}
fn finish(w: &World, plan: &Value) -> Value {
    json!({"view":0,"token":plan["token"],"version":page(w)["version"],"overwrite":plan["overwrite"]})
}

const PREVIEW: &str = "map/collision/create-preview";
const COMMIT: &str = "map/collision/create";

fn count(w: &World) -> (usize, usize) {
    w.host
        .read_project(w.id, |p| {
            let map = &p.parts.get::<MapSession>()?.maps()[0];
            Ok((
                map.of_kind(EntityKind::Part).count(),
                p.parts.get::<HavokFiles>()?.of(map.id(), FileKind::Collision).count(),
            ))
        })
        .unwrap()
}

fn pair(w: &World, layer: char) -> (Vec<u8>, Vec<u8>) {
    let read = |ext: &str| fs::read(w.folder.join(format!("project/map/m10/{MAP}/{layer}10_00_00_00.{ext}"))).unwrap();
    (read("hkxbhd"), read("hkxbdt"))
}

fn write_low(w: &World, (header, data): (Vec<u8>, Vec<u8>)) {
    let folder = w.folder.join(format!("project/map/m10/{MAP}"));
    fs::write(folder.join("l10_00_00_00.hkxbhd"), header).unwrap();
    fs::write(folder.join("l10_00_00_00.hkxbdt"), data).unwrap();
}

fn replace_low(w: &World, index: usize, bytes: Vec<u8>) {
    let (header, data) = pair(w, 'l');
    let mut binder = Bxf4::read(&header, &data).unwrap();
    binder.files[index].bytes = bytes;
    write_low(w, binder.write().unwrap());
}

#[test]
fn an_outside_addition_blocks_both_new_layers_and_a_mixed_overwrite() {
    for overwrite in [false, true] {
        let w = world();
        display(&w, "Create", "Off");
        if overwrite {
            let mut high = primitive(&w, "000301");
            high["layers"] = json!(["High"]);
            high["shape"]["width"] = json!(12.);
            let first = w.call(PREVIEW, high);
            w.call(COMMIT, finish(&w, &first));
            display(&w, "Create", "Off");
        }
        let plan = w.call(PREVIEW, primitive(&w, "000301"));
        assert_eq!(plan["overwrite"], overwrite);
        let counts = count(&w);
        let (header, data) = pair(&w, 'l');
        let mut outside = Bxf4::read(&header, &data).unwrap();
        outside.files.push(BinderFile::new(
            FileFlags::FLAG1,
            801,
            Some("data\\L10_00_00_00_000301.hkx.dcx".into()),
            single_body(),
        ));
        write_low(&w, outside.write().unwrap());
        let before = (pair(&w, 'h'), pair(&w, 'l'));
        let error = w.try_call(COMMIT, finish(&w, &plan)).unwrap_err();
        assert_eq!(error.code, sb_contract::ErrorCode::Conflict);
        assert_eq!((pair(&w, 'h'), pair(&w, 'l')), before);
        assert_eq!(count(&w), counts);
        w.host
            .read_project(w.id, |p| {
                let map = &p.parts.get::<MapSession>()?.maps()[0];
                assert!(p.parts.get::<HavokFiles>()?.of(map.id(), FileKind::Collision).all(|f| !f.is_unsaved()));
                Ok(())
            })
            .unwrap();
    }
}

#[test]
fn recreating_after_undo_accepts_only_our_own_saved_collision() {
    let w = world();
    display(&w, "Create", "Off");
    let first = w.call(PREVIEW, primitive(&w, "000301"));
    w.call(COMMIT, finish(&w, &first));
    let saved = pair(&w, 'l');
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(count(&w), (3, 6));
    display(&w, "Create", "Off");
    let mut input = primitive(&w, "000301");
    input["shape"]["width"] = json!(12.);
    let plan = w.call(PREVIEW, input.clone());
    replace_low(&w, 3, single_body());
    let before = (pair(&w, 'h'), pair(&w, 'l'));
    assert_ne!(before.1, saved);
    let error = w.try_call(COMMIT, finish(&w, &plan)).unwrap_err();
    assert_eq!(error.code, sb_contract::ErrorCode::Conflict);
    assert_eq!((pair(&w, 'h'), pair(&w, 'l')), before);
    assert_eq!(count(&w), (3, 6));

    write_low(&w, saved);
    let next = w.call(PREVIEW, input);
    w.call(COMMIT, finish(&w, &next));
    assert_eq!(count(&w), (4, 8));
}

#[test]
fn changed_overwrite_target_blocks_all_layers_until_a_new_preview() {
    let w = world();
    display(&w, "Create", "Off");
    let request = primitive(&w, "000100");
    let plan = w.call(PREVIEW, request.clone());
    assert_eq!(plan["overwrite"], true);
    let mut outside = HavokDocument::read(&single_body(), &profile::ER, None).unwrap();
    let body = bodies(&outside.objects).unwrap()[0].at;
    body.record_mut(&mut outside.objects).unwrap().set("name", "outside".to_owned()).unwrap();
    replace_low(&w, 0, outside.write().unwrap());
    let before = (pair(&w, 'h'), pair(&w, 'l'));
    let error = w.try_call(COMMIT, finish(&w, &plan)).unwrap_err();
    assert_eq!(error.code, sb_contract::ErrorCode::Conflict);
    assert_eq!((pair(&w, 'h'), pair(&w, 'l')), before);
    w.host
        .read_project(w.id, |p| {
            let map = &p.parts.get::<MapSession>()?.maps()[0];
            assert!(p.parts.get::<HavokFiles>()?.of(map.id(), FileKind::Collision).all(|f| !f.is_unsaved()));
            Ok(())
        })
        .unwrap();

    // Reviewing again accepts the new target. An unrelated edit after this
    // second preview survives the overwrite and undo restores the reviewed body.
    let next = w.call(PREVIEW, request);
    replace_low(&w, 1, FILE.to_vec());
    let report = w.call(COMMIT, finish(&w, &next));
    assert_eq!(report["files"].as_array().unwrap().len(), 2);
    let (header, data) = pair(&w, 'l');
    assert_eq!(Bxf4::read(&header, &data).unwrap().files[1].bytes, FILE);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    w.host
        .read_project(w.id, |p| {
            let map = &p.parts.get::<MapSession>()?.maps()[0];
            let original = p
                .parts
                .get::<HavokFiles>()?
                .document(map.id(), FileKind::Collision, "l10_00_00_00_000100.hkx.dcx")
                .unwrap();
            let body = bodies(&original.objects).unwrap()[0].at;
            assert_eq!(sb_collision::shapes::body_name(&original.objects, body), Some("outside"));
            Ok(())
        })
        .unwrap();
}

#[test]
fn unsupported_existing_collision_is_rejected_before_overwrite_confirmation() {
    let w = world();
    display(&w, "Create", "Off");
    // The multi-body fixture can be edited with a brush but not replaced by a primitive.
    replace_low(&w, 0, FILE.to_vec());
    let before = pair(&w, 'l');
    let request = primitive(&w, "000100");
    let error = w.try_call(PREVIEW, request.clone()).unwrap_err();
    assert!(error.message.contains("l10_00_00_00_000100.hkx.dcx"), "{error}");
    assert_eq!(pair(&w, 'l'), before);
    replace_low(&w, 0, single_body());
    assert_eq!(w.call(PREVIEW, request)["overwrite"], true);
}

#[test]
fn create_layers_and_part_are_one_step_and_overwrite_reuses_shared_parts() {
    let w = world();
    display(&w, "Create", "Off");
    let options = w.call("map/collision/create-options", target(&w));
    assert_eq!(options["suggestion"], "000301");
    for invalid in ["000301\n", "１２３４５６", "../../"] {
        w.try_call(PREVIEW, primitive(&w, invalid)).unwrap_err();
    }
    let input = primitive(&w, "000301");
    let plan = w.call(PREVIEW, input.clone());
    assert_eq!(plan["overwrite"], false);
    assert_eq!(plan["triangles"], 2);
    assert_eq!(count(&w), (3, 6));
    let request = finish(&w, &plan);
    let report = w.call(COMMIT, request.clone());
    assert_eq!(report["model"], "h000301");
    assert_eq!(report["files"].as_array().unwrap().len(), 2);
    assert_eq!(count(&w), (4, 8));
    assert_eq!(report["object"], select(&w, &["h000301_0000"])[0]);
    w.try_call(COMMIT, request).unwrap_err();
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(count(&w), (3, 6));
    w.call("edit/redo", json!({"editor":"map","view":0}));
    assert_eq!(count(&w), (4, 8));
    display(&w, "Create", "Off");
    let preview = w.call(PREVIEW, primitive(&w, "000100"));
    assert_eq!(preview["parts"], 2);
    assert_eq!(preview["overwrite"], true);
    let mut fake = finish(&w, &preview);
    fake["overwrite"] = json!(false);
    w.try_call(COMMIT, fake).unwrap_err();
    let report = w.call(COMMIT, finish(&w, &preview));
    assert_eq!(report["object"], select(&w, &["h000100_0000"])[0]);
    assert_eq!(count(&w), (4, 8));
}

#[test]
fn pending_edits_superseded_plans_and_interleaved_undo_are_guarded() {
    let w = world();
    paint(&w);
    action(&w, json!({"kind":"Material","material":99}));
    display(&w, "Create", "Off");
    w.try_call(PREVIEW, primitive(&w, "000100")).unwrap_err();
    let plan = w.call(PREVIEW, primitive(&w, "000300"));
    assert_eq!(plan["parts"], 0);
    assert_eq!(plan["overwrite"], true);
    let next = w.call(PREVIEW, primitive(&w, "000301"));
    w.try_call(COMMIT, finish(&w, &plan)).unwrap_err();
    assert_eq!(count(&w), (3, 6));
    w.call(COMMIT, finish(&w, &next));
    assert_eq!(count(&w), (4, 8));
    assert_eq!(page(&w)["pending"].as_array().unwrap().len(), 1);
    let plan = w.call(PREVIEW, primitive(&w, "000302"));
    w.call("edit/undo", json!({"editor":"map","view":0}));
    w.try_call(COMMIT, finish(&w, &plan)).unwrap_err();
    assert_eq!(count(&w), (3, 6));
}

#[test]
fn write_and_replace_fall_layers_without_an_extra_map_part() {
    let w = World::with_project(ProjectType::ER, extras);
    w.open(&[MAP]);
    display(&w, "Create", "Off");
    let mut input = primitive(&w, "000301");
    input["fall"] = json!({"direction":"All","height":1.8,"drop":1.,"filter":1});
    input["layers"] = json!(["High", "Low", "FallProtection"]);
    let preview = w.call(PREVIEW, input.clone());
    let report = w.call(COMMIT, finish(&w, &preview));
    assert_eq!(report["walls"]["outer"], 4);
    assert_eq!(report["walls"]["kept"], 4);
    assert_eq!(report["files"].as_array().unwrap().len(), 3);
    assert_eq!(count(&w), (6, 10));
    display(&w, "Create", "Off");
    input["layers"] = json!(["FallProtection"]);
    input["fall"]["direction"] = json!("West");
    input["fall"]["drop"] = Value::Null;
    let preview = w.call(PREVIEW, input);
    assert_eq!(preview["overwrite"], true);
    let report = w.call(COMMIT, finish(&w, &preview));
    assert_eq!(report["walls"]["kept"], 1);
    assert_eq!(count(&w), (6, 10));
}

#[test]
fn selected_models_follow_map_order_and_detect_new_selection() {
    let w = World::with_project(ProjectType::ER, extras);
    w.open(&[MAP]);
    display(&w, "Create", "Off");
    let anchor = "m000007_0000";
    select(&w, &["m000007_0001", anchor]);
    let models = w.call("map/collision/create-sources", target(&w));
    assert_eq!(models["rows"][0]["source"]["name"], anchor);
    let meshes = models["rows"][0]["meshes"].as_array().unwrap();
    assert!(!meshes.is_empty(), "{models}");
    let all = (0..meshes.len()).collect::<Vec<_>>();
    let mut input = primitive(&w, "000301");
    input["shape"] = json!({"kind":"SelectedFlver","source":models["token"],"included":[all,all],
        "simplify":{"target":99.,"error":0.01,"locked":true}});
    let preview = w.call(PREVIEW, input);
    assert!(preview["triangles"].as_u64().unwrap() > 0);
    select(&w, &[anchor]);
    w.try_call(COMMIT, finish(&w, &preview)).unwrap_err();
    assert_eq!(count(&w), (5, 7));
}

#[test]
fn user_defined_mesh_follows_points_and_changed_outline_blocks_creation() {
    let w = world();
    display(&w, "Create", "Off");
    let shape = |action: Value| {
        let key = json!({"view":0,"owner":"Collision"});
        let page = w.call("map/point-shape/page", key.clone());
        w.call(
            "map/point-shape/action",
            json!({"target":key,"version":page["version"].as_u64().unwrap_or(0),"action":action}),
        )
    };
    shape(json!({"kind":"Show","options":{"mode":"Line","up":true,"height":3.,"closed":false,"flip":false,
        "pointSize":0.2,"preview":true,"gizmo":true,"spacing":2.}}));
    shape(json!({"kind":"Add"}));
    shape(json!({"kind":"Move","index":0,"point":[10.,1.,12.]}));
    let state = shape(json!({"kind":"Add"}));
    let mut input = primitive(&w, "000305");
    input["shape"] = json!({"kind":"UserDefined","version":state["version"]});
    let preview = w.call(PREVIEW, input.clone());
    assert_eq!(preview["triangles"], 2);
    let state = shape(json!({"kind":"Move","index":1,"point":[11.,1.,12.]}));
    w.try_call(COMMIT, finish(&w, &preview)).unwrap_err();
    assert_eq!(count(&w), (3, 6));
    input["shape"]["version"] = state["version"].clone();
    let preview = w.call(PREVIEW, input);
    let new = w.call(COMMIT, finish(&w, &preview));
    w.host
        .read_project(w.id, |p| {
            let map = &p.parts.get::<MapSession>()?.maps()[0];
            let id = new["object"].as_u64().unwrap() as u32;
            assert_eq!(map.value(id, "Position")?, sb_fields::Value::Vector3(Vector3::new(10., 1., 12.)));
            Ok(())
        })
        .unwrap();
}
