//! A synthetic map, collision binder and asset, loaded through the same Map Editor services as a real project.
#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;
mod support;
use ed_map::{
    havok_banks::{describe_collision, read_files, replace_files, NewContent},
    session::{unload_maps, FileKind, MapSession, UnsavedAnswer},
};
use ed_maptools::collision_world::{build_view as build, current, status};
use sb_collision::world::{CollisionSet, Kind};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4, Bxf4};
use sb_contract::{ProjectType, TaskContext};
use sb_fields::Value;
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::{SoulsFile, Vector3};
use sb_msb::{
    er::{
        models::Model,
        parts::{Part, PartData},
        MapFile,
    },
    Entry,
};
use sb_settings::{settings::HavokCollisionType, Settings};
use serde_json::json;
use std::{fs, path::Path, sync::Arc};
use support::{World, MAP};

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/collision-world", ed_maptools::collision_world::register);
}

fn collision() -> Vec<u8> {
    include_bytes!("../../sb-collision/tests/fixtures/shapes/er.hkx").to_vec()
}

fn msb() -> Vec<u8> {
    let mut map = MapFile::default();
    for (kind, name) in [(3, "h000100"), (3, "h000200"), (4, "AEG099_001")] {
        let mut model = Model::new_of(kind);
        model.name = name.to_owned();
        map.models.entries.push(model)
    }
    for (i, (kind, name)) in
        [(3, "h000100"), (3, "h000100"), (3, "h000200"), (3, "h000200"), (7, "AEG099_001"), (4, "AEG099_001")]
            .into_iter()
            .enumerate()
    {
        let mut part = Part::new_of(kind);
        part.name = format!("{name}_{i:04}");
        part.model_name = Some(name.to_owned());
        part.position = Vector3::UNIT_X * (i as f32 * 10.);
        if i == 2 {
            let PartData::Collision(c) = &mut part.data else { unreachable!() };
            c.hit_filter_id = 6;
        }
        map.parts.entries.push(part)
    }
    map.to_bytes().unwrap()
}

fn write(root: &Path, path: &str, data: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

const FILE: &str = "h10_00_00_00_000100.hkx.dcx";

fn files(root: &Path) {
    write(root, &format!("map/mapstudio/{MAP}.msb.dcx"), &msb());
    let mut bxf = Bxf4::default();
    bxf.files.push(BinderFile::new(FileFlags::FLAG1, 101, Some(format!("data\\{FILE}")), collision()));
    let (header, body) = bxf.write().unwrap();
    write(root, &format!("map/m10/{MAP}/h10_00_00_00.hkxbhd"), &header);
    write(root, &format!("map/m10/{MAP}/h10_00_00_00.hkxbdt"), &body);
    let mut asset = Bnd4::default();
    asset.files.push(BinderFile::new(FileFlags::FLAG1, 0, Some("AEG099_001_l.hkx".to_owned()), collision()));
    write(root, "asset/aeg/aeg099/aeg099_001_l.geomhkxbnd.dcx", &asset.to_bytes().unwrap());
}

fn setup() -> (World, TaskContext) {
    let w = World::with_project(ProjectType::ER, files);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    (w, cx)
}

fn cached(cx: &TaskContext) -> Option<Arc<CollisionSet>> {
    cx.read(|p| Ok(current(p, 0))).unwrap()
}

#[test]
fn collision_depth_preview_then_snap_has_one_undo_step() {
    let (w, cx) = setup();
    if !editor::with_card(&w.host) {
        return;
    }
    w.host.shared.update::<Settings, _>(|s| {
        let m = &mut s.map_editor;
        m.MapEditor_Display_High_Collision = true;
        m.MapEditor_Display_Low_Collision = false;
        m.MapEditor_SnapToFloor_Target = 1;
        m.MapEditor_SnapToFloor_MaxDistance = 50.;
    });
    w.open(&[MAP]);
    let set = build(&cx, 0, false).unwrap();
    let tree = &set.meshes()[0].tree;
    let point = (0..tree.triangle_count())
        .find_map(|i| {
            let [a, b, c] = tree.triangle(i)?;
            let up = Vector3::UNIT_Y;
            let above = (a + b + c) / 3.0 + up * 10.;
            let hit = set.ray_cast_where(above, -up, 49., |m| m.kind == Kind::Map)?;
            (hit.mesh.entity == set.meshes()[0].entity).then_some(above)
        })
        .expect("collision triangle under the asset");
    let id = cx
        .edit(|p| {
            let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
            let id = map.entries().find(|(_, _, e)| e.name() == "AEG099_001_0004").unwrap().0;
            p.parts.get_mut::<MapSession>()?.edit_map_of(id)?.set(id, &"Position".parse()?, Value::Vector3(point))?;
            ed_map::session::select(p, 0, &[id], sb_contract::list::SelectMode::Replace)?;
            Ok(id)
        })
        .unwrap();
    let position = || cx.read(|p| p.parts.get::<MapSession>()?.map_of(id)?.value(id, "Position")).unwrap();
    let viewport = serde_json::from_value(w.call("map/viewport/open", json!({"view":0}))).unwrap();
    let scene = w.call("map/viewport/sync", json!({"viewport":viewport,"reload":false}));
    assert!(scene["meshes"].as_u64().unwrap() >= 2, "{scene}");
    w.call("map/viewport/frame", json!({"viewport":viewport,"scope":"All"}));
    let _ = editor::draw(&w.host, viewport);
    let snap = |preview: bool| w.call("map/transform/snap", json!({"view":0,"preview":preview}));
    assert_eq!(snap(true)["snapped"], 1);
    assert_eq!(position(), Value::Vector3(point));
    w.call("map/transform/hide", json!(0));
    assert_eq!(snap(false)["snapped"], 1);
    let Value::Vector3(result) = position() else { panic!("position") };
    assert_eq!((result.x, result.z), (point.x, point.z));
    assert!(result.y < point.y - 0.5 && result.y >= point.y - 50., "{point:?} -> {result:?}");
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(position(), Value::Vector3(point));
    editor::release(&w.host, viewport, || cx.edit(|p| sb_render::editor::release(p, viewport))).unwrap();
}

#[test]
fn build_consumes_settings_layers_and_world_transforms() {
    let (w, cx) = setup();
    assert!(build(&cx, 0, false).is_err());
    w.open(&[MAP]);
    let report = w.call("map/collision-world/build", json!({"view":0,"force":false}));
    assert_eq!(report["maps"], 1);
    assert_eq!(report["total"], 4, "{report}");
    assert_eq!(report["done"], 4);
    assert_eq!(report["map_parts"], 2, "{report}");
    assert_eq!(report["map_parts_fallback"], 2);
    assert_eq!(report["map_parts_missing"], 1);
    assert_eq!(report["map_parts_filtered"], 1);
    assert_eq!(report["asset_placements"], 1);
    assert_eq!(report["asset_models"], 1);
    assert_eq!(report["errors"], json!([]));
    let set = cached(&cx).unwrap();
    assert_eq!(set.meshes().len(), 3);
    assert_eq!(set.meshes()[2].kind, Kind::Asset);
    let first = &set.meshes()[0];
    let second = &set.meshes()[1];
    assert_eq!(second.world.translation(), Vector3::new(10., 0., 0.));
    assert_ne!(first.entity, second.entity);
    assert!(Arc::ptr_eq(&set, &build(&cx, 0, false).unwrap()));
    assert!(build(&cx, 99, false).is_err());
    cx.edit(|p| {
        p.parts.get_mut::<MapSession>()?.edit_map_of(first.entity)?.set(
            first.entity,
            &"Position".parse()?,
            Value::Vector3(Vector3::new(5., 0., 0.)),
        )?;
        Ok(())
    })
    .unwrap();
    assert!(cached(&cx).is_none());
    let moved = build(&cx, 0, false).unwrap();
    assert!(!Arc::ptr_eq(first, &moved.meshes()[0]));
    assert_eq!(moved.meshes()[0].world.translation(), Vector3::new(5., 0., 0.));
    assert!(Arc::ptr_eq(second, &moved.meshes()[1]));
    w.host.shared.update::<Settings, _>(|settings| {
        let map = &mut settings.map_editor;
        map.MapEditor_FirstPerson_Layer = HavokCollisionType::High;
        map.MapEditor_FirstPerson_Fall_Protection = true;
        map.MapEditor_FirstPerson_Dummy_Assets = true;
    });
    assert!(cached(&cx).is_none());
    let changed = build(&cx, 0, false).unwrap();
    let report = w.call("map/collision-world/status", json!({"view":0}));
    assert_eq!(report["map_parts_fallback"], 0);
    assert_eq!(report["map_parts_missing"], 4);
    assert_eq!(report["asset_placements"], 2);
    assert_eq!(report["asset_models"], 1);
    assert_eq!(report["out_of_date"], false);
    assert_eq!(report["memory_bytes"], changed.memory_bytes());
    w.host.shared.update::<Settings, _>(|s| s.map_editor.MapEditor_ModelLoad_Collisions = false);
    assert!(cached(&cx).is_none());
    assert!(build(&cx, 0, true).is_err());
    unload_maps(&cx, &[MAP.to_owned()], Some(UnsavedAnswer::Discard)).unwrap();
    assert_eq!(cx.read(|p| Ok(status(p, 0).maps)).unwrap(), 0);
}

#[test]
fn edits_and_removal_invalidate_even_while_original_hkx_exists_on_disk() {
    let (w, cx) = setup();
    w.open(&[MAP]);
    let map = cx.read(|p| Ok(p.parts.get::<MapSession>()?.find(MAP).unwrap().id())).unwrap();
    let loaded = read_files(&cx, map, FileKind::Collision, None).unwrap();
    assert_eq!(loaded[0].0, FILE);
    let initial = build(&cx, 0, false).unwrap();
    let put = |document| {
        cx.edit(|p| {
            let changed = vec![NewContent { name: FILE.into(), document }];
            replace_files(p, map, FileKind::Collision, changed, describe_collision(p))?.unwrap().run(p)?;
            Ok(())
        })
        .unwrap();
        assert!(cached(&cx).is_none());
    };
    let bytes = include_bytes!("../../sb-collision/tests/fixtures/shapes/er_edited.hkx");
    let edited = HavokDocument::read(bytes, HavokProfile::from_game("ER").unwrap(), None).unwrap();
    put(Some(Arc::new(edited)));
    let after = build(&cx, 0, false).unwrap();
    assert!(!Arc::ptr_eq(&after.meshes()[0], &initial.meshes()[0]));
    assert_ne!(after.meshes()[0].tree.corners(), initial.meshes()[0].tree.corners());
    assert!(Arc::ptr_eq(&after.meshes()[2], &initial.meshes()[2]));
    put(None);
    let removed = build(&cx, 0, false).unwrap();
    assert_eq!(removed.meshes().len(), 1);
    assert_eq!(removed.meshes()[0].kind, Kind::Asset);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert!(cached(&cx).is_none());
    let undone = build(&cx, 0, false).unwrap();
    assert_eq!(after.meshes()[0].tree.corners(), undone.meshes()[0].tree.corners());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    let restored = build(&cx, 0, true).unwrap();
    assert_eq!(initial.meshes()[0].tree.corners(), restored.meshes()[0].tree.corners());
}

#[test]
fn assign_below_uses_the_maps_collision_and_only_two_reference_slots() {
    let w = World::with_project(ProjectType::ER, |root| {
        files(root);
        let mut map = MapFile::from_bytes(&msb()).unwrap();
        let mut asset = Part::new_of(Part::KINDS.iter().position(|k| k.name == "Asset").unwrap());
        asset.name = "AEG099_001_9999".into();
        asset.model_name = Some("AEG099_001".into());
        map.parts.entries.push(asset);
        write(root, &format!("map/mapstudio/{MAP}.msb.dcx"), &map.to_bytes().unwrap());
    });
    let cx = TaskContext::detached(&w.host, Some(w.id));
    w.open(&[MAP]);
    let set = build(&cx, 0, false).unwrap();
    let tree = &set.meshes()[0].tree;
    let (point, name) = (0..tree.triangle_count())
        .find_map(|i| {
            let [a, b, c] = tree.triangle(i)?;
            let point = (a + b + c) / 3.0 + Vector3::UNIT_Y;
            let hit =
                set.ray_cast_where(point + Vector3::UNIT_Y * 0.5, -Vector3::UNIT_Y, 1000., |m| m.kind == Kind::Map)?;
            Some((point, hit.mesh.part_name.clone()))
        })
        .expect("a surface below the part");
    let asset = cx
        .edit(|p| {
            let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
            let id = map.entries().find(|(_, _, entry)| entry.name() == "AEG099_001_9999").unwrap().0;
            p.parts.get_mut::<MapSession>()?.edit_map_of(id)?.set(id, &"Position".parse()?, Value::Vector3(point))?;
            ed_map::session::select(p, 0, &[id], sb_contract::list::SelectMode::Replace)?;
            Ok(id)
        })
        .unwrap();
    let names = || cx.read(|p| p.parts.get::<MapSession>()?.map_of(asset)?.value(asset, "PartNames")).unwrap();
    let before = names();
    let assigned = w.call("map/transform/below", json!(0));
    assert_eq!(assigned, json!({"changed":1,"missing":[]}));
    let Value::Array(after) = names() else { panic!() };
    for (i, value) in after.iter().enumerate() {
        if i == 2 || i == 4 {
            assert_eq!(value, &Value::String(name.clone()));
        } else {
            assert_eq!(Some(value.clone()), before.item(i));
        }
    }
    assert_eq!(w.call("map/transform/below", json!(0))["changed"], 0);
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(names(), before);
}
