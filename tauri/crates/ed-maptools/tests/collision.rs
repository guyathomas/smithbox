//! Real binder writes and command replay in small synthetic map projects.
#[path = "collision/create.rs"]
mod create;
#[path = "collision/edits.rs"]
mod edits;
mod support;
use ed_map::session::{unload_maps, UnsavedAnswer};
use sb_collision::{brush::Placement, mesh::CollisionBody};
use sb_containers::{binder::FileFlags, BinderFile, Bxf4};
use sb_contract::{ProjectType, TaskContext};
use sb_havok::{profile, HavokDocument};
use sb_hkgeom::collision::bodies;
use sb_io::{Matrix4x4, SoulsFile, Vector3};
use sb_msb::{
    er::{models::Model, parts::Part, MapFile},
    Entry,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
use support::{World, MAP};

const FILE: &[u8] = include_bytes!("../../sb-collision/tests/fixtures/shapes/er.hkx");

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/collision", ed_maptools::collision::register);
}

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn files(root: &Path) {
    let mut map = MapFile::default();
    for name in ["h000100", "h000200"] {
        let mut model = Model::new_of(3);
        model.name = name.to_owned();
        map.models.entries.push(model);
    }
    for (i, name) in ["h000100", "h000200", "h000100"].into_iter().enumerate() {
        let mut part = Part::new_of(3);
        part.name = format!("{name}_{i:04}");
        part.model_name = Some(name.to_owned());
        part.position = Vector3::UNIT_X * (i as f32 * 100.);
        map.parts.entries.push(part);
    }
    write(root, &format!("map/mapstudio/{MAP}.msb.dcx"), &map.to_bytes().unwrap());
    for layer in ["l", "h"] {
        let mut bxf = Bxf4::default();
        for id in [100, 200, 300] {
            let name = format!("data\\{layer}10_00_00_00_{id:06}.hkx.dcx");
            bxf.files.push(BinderFile::new(FileFlags::FLAG1, id, Some(name), FILE.to_vec()));
        }
        let (header, body) = bxf.write().unwrap();
        let path = format!("map/m10/{MAP}/{layer}10_00_00_00.hkxb");
        write(root, &(path.clone() + "hd"), &header);
        write(root, &(path + "dt"), &body);
    }
}

fn world() -> World {
    let w = World::with_project(ProjectType::ER, files);
    w.open(&[MAP]);
    w
}
fn page(w: &World) -> Value {
    w.call("map/collision/page", json!({"view":0}))
}
fn action(w: &World, edit: Value) -> Value {
    let args = json!({"view":0,"version":page(w)["version"],"action":edit});
    w.call("map/collision/action", args);
    page(w)
}
fn refuse(w: &World, edit: Value) {
    let before = page(w);
    let args = json!({"view":0,"version":before["version"],"action":edit});
    w.try_call("map/collision/action", args).unwrap_err();
    assert_eq!(page(w), before);
}
fn display(w: &World, tab: &str, mode: &str) -> Value {
    action(
        w,
        json!({"kind":"Display","display":{"tab":tab,"mode":mode,"layer":"Low","overlay":true,"opacity":65.,"hidden":[]}}),
    )
}

fn ray() -> Value {
    let doc = HavokDocument::read(FILE, &profile::ER, None).unwrap();
    let b = CollisionBody::decode(&doc.objects, &bodies(&doc.objects).unwrap()[0]).unwrap().unwrap();
    let p = Placement::new(&b, &Matrix4x4::IDENTITY).unwrap();
    let [x, y, z] = b.triangle(0).unwrap().map(|v| v.transform(p.world()));
    let normal = p.normal(&b, 0).unwrap();
    let origin = (x + y + z) / 3. + normal * 0.2;
    json!({"origin":[origin.x,origin.y,origin.z],"direction":[-normal.x,-normal.y,-normal.z]})
}

fn paint(w: &World) -> Value {
    display(w, "Material", "Select");
    action(w, json!({"kind":"Pick","ray":ray()}))
}

fn stroke(mode: &str) -> Value {
    json!({"kind":"Stroke","stroke":{"options":{"mode":mode,"step":0.25,"radius":1.5,"strength":0.25,
        "link":true,"distance":10.,"material":125,"limit":90.},"rays":[ray()]}})
}

#[test]
fn face_edit_commit_writes_one_binder_and_undo_restores_the_old_body() {
    let w = world();
    let selected = paint(&w);
    assert_eq!(selected["loaded"], 4);
    let original = selected["selected"]["material"].as_u64().unwrap();
    let material = if original == 24 { 25 } else { 24 };
    let pending = action(&w, json!({"kind":"Material","material":material}));
    assert_eq!(pending["selected"]["material"], material);
    assert_eq!(pending["pending"][0]["repainted"], 1);
    let path = w.folder.join(format!("project/map/m10/{MAP}"));
    let high = fs::read(path.join("h10_00_00_00.hkxbdt")).unwrap();
    let low = fs::read(path.join("l10_00_00_00.hkxbdt")).unwrap();
    let committed = action(&w, json!({"kind":"Commit"}));
    assert_eq!(committed["pending"], json!([]));
    assert_eq!(fs::read(path.join("h10_00_00_00.hkxbdt")).unwrap(), high);
    assert_ne!(fs::read(path.join("l10_00_00_00.hkxbdt")).unwrap(), low);
    assert_eq!(paint(&w)["selected"]["material"], material);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(paint(&w)["selected"]["material"], original);
    w.call("edit/redo", json!({"editor":"map","view":0}));
    let cx = TaskContext::detached(&w.host, Some(w.id));
    unload_maps(&cx, &[MAP.to_owned()], Some(UnsavedAnswer::Discard)).unwrap();
    w.open(&[MAP]);
    assert_eq!(paint(&w)["selected"]["material"], material);
}

#[test]
fn linked_stroke_is_staged_survives_hide_and_rejects_stale_edits() {
    let w = world();
    let first = display(&w, "Edit", "Edit");
    let raised = action(&w, stroke("Raise"));
    assert_eq!(raised["pending"].as_array().unwrap().len(), 2);
    assert!(raised["pending"].as_array().unwrap().iter().all(|p| p["geometry"] == true));
    let stale = json!({"view":0,"version":first["version"],"action":{"kind":"Discard"}});
    w.try_call("map/collision/action", stale).unwrap_err();
    assert_eq!(page(&w)["pending"], raised["pending"]);
    refuse(&w, stroke("Paint"));
    let mut bad = stroke("Lower");
    bad["stroke"]["rays"][0]["direction"] = json!([0., 0., 0.]);
    refuse(&w, bad);
    w.call("map/collision/hide", json!({"view":0}));
    assert_eq!(page(&w)["display"]["mode"], "Off");
    display(&w, "Material", "Paint");
    assert_eq!(page(&w)["pending"], raised["pending"]);
    assert_eq!(action(&w, json!({"kind":"Discard"}))["pending"], json!([]));
    assert!(!action(&w, stroke("Paint"))["pending"].as_array().unwrap().is_empty());
    let picked = display(&w, "Material", "Pick");
    assert_eq!(picked["display"]["mode"], "Pick");
    assert_eq!(action(&w, json!({"kind":"Pick","ray":ray()}))["display"]["mode"], "Paint");
}

fn select(w: &World, names: &[&str]) -> Vec<u32> {
    use ed_map::session::{EntityKind, MapSession};
    let ids = w
        .host
        .read_project(w.id, |p| {
            let map = p.parts.get::<MapSession>()?.maps().iter().find(|m| m.name() == MAP).unwrap();
            let ids = names
                .iter()
                .map(|name| map.of_kind(EntityKind::Part).find(|(id, _)| map.name_of(*id) == *name).unwrap().0)
                .collect::<Vec<_>>();
            Ok(ids)
        })
        .unwrap();
    w.call("map/select", json!({"view":0,"objects":ids,"mode":"Replace"}));
    ids
}

#[test]
fn merge_obeys_selection_order_and_guards_shared_models_and_pending_edits() {
    let w = world();
    let a = "h000100_0000";
    let b = "h000200_0001";
    let shared = "h000100_0002";
    display(&w, "Merge", "Off");
    let plan = || w.call("map/collision/merge", json!({"view":0}));
    let merge = |parts: Vec<u32>| json!({"kind":"Merge","parts":parts});
    let same = select(&w, &[a, shared]);
    assert!(!plan()["problems"].as_array().unwrap().is_empty());
    refuse(&w, merge(same));
    let ids = select(&w, &[a, b]);
    let active = plan();
    assert_eq!(active["layers"].as_array().unwrap().len(), 2);
    assert_eq!(active["shared"], 1);
    assert_eq!(active["parts"][0]["name"], a);
    select(&w, &[b, a]);
    refuse(&w, merge(ids.clone()));
    select(&w, &[a, b]);
    display(&w, "Edit", "Edit");
    action(&w, stroke("Lower"));
    display(&w, "Merge", "Off");
    refuse(&w, merge(ids.clone()));
    action(&w, json!({"kind":"Discard"}));
    action(&w, merge(ids));
    display(&w, "Merge", "Off");
    assert_eq!(plan()["parts"].as_array().unwrap().len(), 1);
    w.call("edit/undo", json!({"view":0,"editor":"map"}));
    select(&w, &[a, b]);
    action(&w, json!({"kind":"Refresh"}));
    assert_eq!(plan()["layers"], active["layers"]);
}

/// A new file inherits its physics system from a single-body collision.
/// The general brush fixture has several bodies to cover edits on one.
fn single_body() -> Vec<u8> {
    let mut doc = HavokDocument::read(FILE, &profile::ER, None).unwrap();
    let first = bodies(&doc.objects).unwrap()[0].at;
    let sb_hkgeom::collision::BodyRef::System { system, .. } = first else { panic!() };
    let body = first.record(&doc.objects).unwrap().clone();
    doc.objects[system].set("bodyCinfos", vec![body]).unwrap();
    assert!(sb_collision::shapes::template_body(&doc.objects).unwrap().is_some());
    doc.write().unwrap()
}

/// The browser needs a compressed mesh for the material editor and creation.
#[test]
fn collision_browser_fixture() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/collision");
    let mut binder = Bxf4 { version: "07D7R6".into(), ..Bxf4::default() };
    let stem = "h10_00_00_00";
    binder.files.push(BinderFile::new(
        FileFlags::FLAG1,
        100,
        Some(format!("data\\{stem}_000100.hkx.dcx")),
        single_body(),
    ));
    let (header, body) = binder.write().unwrap();
    for (ext, bytes) in [("hkxbhd", header), ("hkxbdt", body)] {
        let name = format!("{stem}.{ext}");
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            write(&folder, &name, &bytes);
        }
        assert!(fs::read(folder.join(&name)).unwrap() == bytes, "{name} is stale: UPDATE_FIXTURES=1");
    }
}
