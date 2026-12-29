//! Model viewport bindings and end-to-end interaction.
#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-model/scene", ed_model::scene::register);
    sb_contract::bindings::assert_bindings("ed-model/preview", ed_model::preview::register);
}

#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;
mod world;

use ed_model::model_core::{ModelViews, ObjectKind};
use sb_contract::list::SelectMode;
use sb_render::presenter::ViewportId;
use serde_json::{json, Value};
use world::World;

const SDT_COLLISION: &[u8] = include_bytes!("../../sb-hkgeom/tests/fixtures/collision/sdt_0.hkx");

fn map_view(collision: Option<&[u8]>) -> Option<(World, sb_contract::DocId, ViewportId)> {
    use sb_containers::{
        binder::{Bxf4, FileFlags},
        BinderFile,
    };
    let mut model = world::model();
    model.header.unk68 = 4;
    let binder = world::binder(&[("m11_00_00_00_000003", model)]);
    let mut files = vec![("map/m11_00_00_00/m11_00_00_00_000003.mapbnd.dcx", binder)];
    if let Some(bytes) = collision {
        let entry = |number: i32, bytes: &[u8]| {
            let name = format!(r"N:\map\h11_00_00_00_{number:06}.hkx");
            BinderFile::new(FileFlags::FLAG1, number, Some(name), bytes.to_vec())
        };
        // A valid sibling must never be substituted for the owning collision.
        let entries = vec![entry(2, SDT_COLLISION), entry(3, bytes)];
        let (header, data) = Bxf4 { files: entries, ..Default::default() }.write().unwrap();
        files.push(("map/m11_00_00_00/h11_00_00_00.hkxbhd", header));
        files.push(("map/m11_00_00_00/h11_00_00_00.hkxbdt", data));
    }
    let (world, model) = World::with_map_edge(&files);
    if !editor::with_card(&world.host) {
        return None;
    }
    world.set(|s| {
        s.ModelEditor_ModelLoad_MapPieces = true;
        s.ModelEditor_ModelLoad_Collisions = true;
        s.ModelEditor_ViewMeshes = true;
        s.ModelEditor_DisplayNodes = false;
        s.ModelEditor_DisplayDummies = false;
    });
    let id = world.task("model/viewport/open", json!({"view": 0})).unwrap();
    Some((world, model, id))
}

#[test]
fn map_edge_uses_high_collision_in_the_selected_placement_before_display_rotation() {
    use sb_havok::{profile, HavokDocument};
    use sb_io::Matrix4x4;
    use sb_viewport::BoundingBox;

    let Some((w, doc, id)) = map_view(Some(SDT_COLLISION)) else { return };
    w.set(|s| s.ModelEditor_ModelLoad_MapPieces = false);
    let hkx = HavokDocument::read(SDT_COLLISION, &profile::SDT, None).unwrap();
    let triangles = sb_hkgeom::collision::submeshes(&hkx.objects);
    let local = BoundingBox::from_points(triangles.meshes.into_iter().flatten()).unwrap();
    let check = || {
        let actual = ed_model::scene::synchronize(&w.cx(), 0).unwrap().expect("the high collision alone");
        let placement = w.doc(doc, |doc| doc.edge_space());
        let display = Matrix4x4::from_quaternion(w.view(0, |view| view.display_rotation()));
        let expected = local.transform(&(placement * display));
        assert!(actual.min.distance(expected.min) < 1e-3, "{actual:?} != {expected:?}");
        assert!(actual.max.distance(expected.max) < 1e-3, "{actual:?} != {expected:?}");
        actual
    };
    let first = check();
    w.call::<()>("model/viewport/rotate", json!({"view":0,"angles":[0,90,0]})).unwrap();
    let turned = check();
    assert_ne!(first, turned);
    w.call::<()>("model/edge/place", json!({"view":0,"placement":1})).unwrap();
    assert_ne!(check(), turned);
    w.set(|s| s.ModelEditor_ModelLoad_Collisions = false);
    assert!(ed_model::scene::synchronize(&w.cx(), 0).unwrap().is_none());
    assert!(!w.is_unsaved(doc));
    editor::release(&w.host, id, || w.call::<()>("viewport/release", json!(id))).unwrap();
}

#[test]
fn missing_or_unreadable_map_collision_keeps_the_flver_and_read_only_edge() {
    for collision in [None, Some(b"not a Havok file".as_slice())] {
        let Some((w, doc, id)) = map_view(collision) else { return };
        let picture: Value = w.task("model/viewport/sync", json!({"viewport":id,"reload":false})).unwrap();
        assert_eq!(picture["meshes"], 2);
        assert!(w.doc(doc, |m| m.is_edge_of_map()));
        w.set(|s| s.ModelEditor_ModelLoad_MapPieces = false);
        assert!(ed_model::scene::synchronize(&w.cx(), 0).unwrap().is_none());
        editor::release(&w.host, id, || w.call::<()>("viewport/release", json!(id))).unwrap();
    }
}

#[test]
fn opens_frames_selects_turns_and_closes_a_live_model() {
    let (world, model) = World::with_model();
    if !editor::with_card(&world.host) {
        return;
    }
    world.set(|settings| {
        settings.ModelEditor_DisplayNodes = true;
        settings.ModelEditor_ViewMeshes = true;
        settings.ModelEditor_DisplayNodeLabels = true;
        settings.ModelEditor_DisplayDummyLabels = false;
        settings.ModelEditor_Labels_Selected_Only = false;
    });
    let id: ViewportId = world.task("model/viewport/open", json!({"view": 0})).unwrap();
    let sync = || world.task::<Value>("model/viewport/sync", json!({"viewport": id, "reload": false})).unwrap();
    let first = sync();
    let cx = world.cx();
    assert_eq!(cx.read(|p| sb_render::editor::lookup(p, "model", 0)).unwrap(), id);
    assert!(cx.read(|p| sb_render::editor::lookup(p, "model", 1)).is_err());
    assert!(ed_model::scene::synchronize(&cx, 0).unwrap().is_some());
    assert_eq!(first["doc"], json!(model));
    assert_eq!(first["meshes"], 2);
    assert!(first["triangles"].as_u64().unwrap() > 0);
    assert!(first["labels"].as_array().unwrap().iter().any(|label| label["text"] == "Hand"));
    // A load toggle rebuilds geometry even on a normal sync, leaving the live
    // document, node markers and selection available to the editor.
    world.set(|settings| settings.ModelEditor_ModelLoad_Characters = false);
    let rig = sync();
    assert_eq!(rig["doc"], first["doc"]);
    assert_eq!(rig["meshes"], 0);
    assert_eq!(rig["triangles"], 0);
    assert_eq!(rig["labels"], first["labels"]);
    world.set(|settings| settings.ModelEditor_ModelLoad_Characters = true);
    assert_eq!(sync()["triangles"], first["triangles"]);
    let picture = editor::draw(&world.host, id);
    let hand = world.objects(model, ObjectKind::Node)[3];
    world.edit(|project| ModelViews::select(project, 0, &[hand], SelectMode::Replace));
    world.set(|settings| {
        settings.ModelEditor_Labels_Selected_Only = true;
        settings.ModelEditor_ViewMeshes = false;
    });
    let selected = sync();
    assert_eq!(selected["meshes"], 0);
    assert_eq!(selected["labels"].as_array().unwrap().len(), 1);
    assert_eq!(selected["labels"][0]["text"], "Hand");
    assert_eq!(selected["labels"][0]["selected"], true);
    world.call::<()>("model/viewport/frame", json!({"viewport":id,"selection":true})).unwrap();
    world.call::<()>("model/viewport/rotate", json!({"view":0,"angles":[0,90,0]})).unwrap();
    let turned = sync();
    assert_ne!(turned["labels"][0]["position"], selected["labels"][0]["position"]);
    assert!((turned["angles"][1].as_f64().unwrap() - 90.0).abs() < 0.001);
    let after = editor::draw(&world.host, id);
    assert!(picture != after);
    assert!(!world.is_unsaved(model));

    // Pull uses the latest selection and the display rotation. It is one undoable model edit.
    use sb_edit::Edit;
    use sb_io::Vector3;
    use sb_render::viewport_host::ViewportHandles;
    use sb_settings::{GizmosOrigin, Settings};
    world.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Gizmo_Origin = GizmosOrigin::World;
        settings.map_editor.Toolbar_Move_to_Camera_Offset = 7.0;
    });
    let camera = world.host.shared.get::<ViewportHandles>().get(id).unwrap().camera().transform;
    let target = camera.position + Vector3::UNIT_Z.rotate(camera.rotation) * 7.0;
    let pulled = world.call::<Value>("model/viewport/pull", json!(id)).unwrap();
    assert!(!pulled.is_null());
    let [x, y, z]: [f32; 3] = serde_json::from_value(sync()["labels"][0]["position"].clone()).unwrap();
    assert!(Vector3::new(x, y, z).distance(target) < 1e-3);
    world.edit(|project| project.undo(ed_model::model_core::history(0))).unwrap();
    assert_eq!(sync()["labels"][0]["position"], turned["labels"][0]["position"]);
    editor::release(&world.host, id, || world.call::<()>("viewport/release", json!(id))).unwrap();
    world.call::<()>("viewport/release", json!(id)).unwrap();
    assert!(world.call::<()>("model/viewport/frame", json!({"viewport":id,"selection":false})).is_err());
    assert!(world.call::<Value>("model/viewport/pull", json!(id)).is_err());
    assert!(ed_model::scene::synchronize(&cx, 0).is_err());
}

#[test]
fn display_rotation_survives_model_changes_and_spins_only_when_enabled() {
    use sb_io::Quaternion;
    let (world, model) = World::with_model();
    if !editor::with_card(&world.host) {
        return;
    }
    let id: ViewportId = world.task("model/viewport/open", json!({"view": 0})).unwrap();
    let sync = || world.task::<Value>("model/viewport/sync", json!({"viewport": id, "reload": false})).unwrap();
    let control =
        |change: Value| world.call::<()>("model/viewport/set-turntable", json!({"view":0,"change":change})).unwrap();
    let state = || world.call::<Value>("model/viewport/turntable", json!({"view":0})).unwrap();
    world.set(|settings| settings.ModelEditor_ViewMeshes = true);
    sync();
    world.call::<()>("model/viewport/rotate", json!({"view":0,"angles":[31,51,90]})).unwrap();
    let rotation = Quaternion::from_yaw_pitch_roll(51_f32.to_radians(), 31_f32.to_radians(), 90_f32.to_radians());
    assert_eq!(world.view(0, |view| view.display_rotation()), rotation);
    for z in [-180.0, -90.0, 0.0, 90.0] {
        control(json!({"kind":"quick", "axis":2}));
        let picture = sync();
        assert_eq!(picture["angles"], json!([31.0, 51.0, z]));
        assert_eq!(picture["angles"], state()["angles"]);
    }
    let other = world.show(0, "c1010").unwrap().unwrap();
    assert_eq!(sync()["doc"], json!(other));
    assert_eq!(world.view(0, |view| view.display_rotation()), rotation);
    control(json!({"kind":"axis", "axis":0,"degrees":10}));
    control(json!({"kind":"speed","speed":-48.0}));
    control(json!({"kind":"spin","on":true}));
    let spinning = sync();
    assert_eq!(spinning["spinning"], true);
    assert_eq!(spinning["angles"], json!([10.0, 51.0, 90.0]));
    editor::draw(&world.host, id);
    editor::draw(&world.host, id);
    assert_ne!(state()["angles"][1], json!(51.0));
    control(json!({"kind":"reset"}));
    let reset = sync();
    assert_eq!(reset["spinning"], false);
    assert_eq!(reset["angles"], json!([0.0, 0.0, 0.0]));
    assert!(!world.is_unsaved(model));
    assert!(!world.is_unsaved(other));
    editor::release(&world.host, id, || world.call::<()>("viewport/release", json!(id))).unwrap();
}

#[test]
fn a_parked_model_adopts_the_display_of_its_new_view() {
    use sb_io::Quaternion;
    let (world, first) = World::with_model();
    let control = |view, angles: [f32; 3]| {
        world.call::<()>("model/viewport/rotate", json!({"view":view, "angles":angles})).unwrap()
    };
    let next: u32 = world.call("model/view/open", json!(null)).unwrap();
    control(0, [0.0, 90.0, 0.0]);
    control(next, [0.0, 0.0, -45.0]);
    assert!(world.show(next, "c1000").is_err());
    world.show(0, "c1010").unwrap();
    let moved = world.show(next, "c1000").unwrap().unwrap();
    assert_eq!(
        world.view(0, |view| view.display_rotation()),
        Quaternion::from_yaw_pitch_roll(90_f32.to_radians(), 0.0, 0.0)
    );
    assert_eq!(
        world.view(next, |view| view.display_rotation()),
        Quaternion::from_yaw_pitch_roll(0.0, 0.0, -45_f32.to_radians())
    );
    assert_eq!(world.doc(moved, |model| model.display_rotation), Quaternion::IDENTITY);
    assert!(!world.is_unsaved(first));
}

#[test]
fn clearing_thumbnails_notifies_all_windows_of_the_same_project() {
    use sb_contract::Event;
    let world = World::characters();
    world.call::<()>("viewport/clear-thumbnails", json!(null)).unwrap();
    let projects: Vec<_> = world
        .events()
        .into_iter()
        .filter_map(|event| match event {
            Event::PreviewsChanged(changed) => Some(changed.project),
            _ => None,
        })
        .collect();
    assert_eq!(projects, [world.id]);
}

#[test]
fn renders_model_and_indexed_mesh_thumbnails_and_keeps_only_pixels() {
    use sb_contract::services::thumbnails::{PictureOf, Thumbnails};
    use sb_io::Vector3;
    use sb_render::preview::{self, ModelPreviewEntry};
    use std::sync::Arc;
    let (world, _) = World::with_model();
    if !editor::with_card(&world.host) {
        return;
    }
    let entry = ModelPreviewEntry::from_path("/chr/c1000.chrbnd.dcx").unwrap();
    let cx = world.cx();
    let first = preview::model(&cx, &entry).unwrap().unwrap();
    assert_eq!(first.width, 256);
    assert!(first.rgba.as_chunks::<4>().0.iter().any(|pixel| pixel != &first.rgba[..4]));
    let cached = preview::model(&cx, &entry).unwrap().unwrap();
    assert!(Arc::ptr_eq(&first, &cached));
    let missing = ModelPreviewEntry::from_path("c9988").unwrap();
    assert!(preview::model(&cx, &missing).unwrap().is_none());
    let absent = world.task::<Value>("viewport/model-thumbnail", json!(missing)).unwrap_err();
    assert_eq!(absent.code, sb_contract::ErrorCode::NotFound);
    assert!(absent.message.contains("c9988"));
    let thumbnails = world.host.shared.services::<dyn Thumbnails>();
    let picture = |path: &str, size| thumbnails[0].picture(&cx, &PictureOf::Model { path: path.into() }, size);
    let small = picture("/chr/c1000.chrbnd.dcx", 64).unwrap().unwrap();
    assert_eq!((small.width, small.height, small.rgba.len()), (64, 64, 64 * 64 * 4));
    let full = picture("/chr/c1000.chrbnd.dcx", 1000).unwrap().unwrap();
    assert_eq!([full.width, full.height], [256, 256]);
    assert_eq!(full.rgba, first.rgba);
    assert!(picture("/chr/c9988.chrbnd.dcx", 64).unwrap_err().message.contains("c9988"));
    assert!(picture("/menu/hi.tpf.dcx", 64).unwrap().is_none());
    let texture = PictureOf::Texture { path: "/chr/c1000.chrbnd.dcx".to_owned(), name: None };
    assert!(thumbnails[0].picture(&cx, &texture, 64).unwrap().is_none());
    world.call::<()>("viewport/clear-thumbnails", json!(null)).unwrap();
    let reset = preview::model(&cx, &entry).unwrap().unwrap();
    assert!(!Arc::ptr_eq(&first, &reset));
    let points = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z];
    let triangle = [0, 2, 1, 0, 3, 2, 0, 1, 3, 1, 2, 3];
    let color = [160, 92, 102, 255];
    let rendered = preview::mesh(&cx, &points, &triangle, color, 121).unwrap();
    assert_eq!(rendered.rgba.len(), 121 * 121 * 4);
    assert!(rendered.rgba.as_chunks::<4>().0.iter().any(|pixel| pixel != &rendered.rgba[..4]));
    assert!(preview::mesh(&cx, &points, &[0, 1, 9], color, 121).is_err());
    assert!(preview::mesh(&cx, &points, &[0, 1], color, 121).is_err());
}

#[test]
fn preview_of_the_ground_fits_at_both_scales_and_uses_the_configured_background() {
    use sb_io::Vector3;
    use sb_render::preview::{mesh, RESOLUTION};
    let world = World::characters();
    if !editor::with_card(&world.host) {
        return;
    }
    world.host.shared.update::<sb_settings::Settings, _>(|settings| {
        settings.viewport.Viewport_Bg_Color = sb_settings::settings::Vector3::new(0., 0., 0.);
    });
    let cx = world.cx();
    let draw = |size: f32| {
        let square = [[-1., -1.], [-1., 1.], [1., 1.], [1., -1.]].map(|[x, z]| Vector3::new(x * size, 0., z * size));
        let indices = [0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2];
        mesh(&cx, &square, &indices, [255, 0, 0, 255], RESOLUTION)
    };
    let side = RESOLUTION as usize;
    let [small, large] = [1., 500.].map(|size| {
        let picture = draw(size).unwrap();
        let pixels = picture.rgba.as_chunks::<4>().0;
        let middle = pixels[side * side / 2 + side / 2];
        assert!(middle[0] > middle[1], "{middle:?}");
        let mut lit = 0usize;
        for (place, pixel) in pixels.iter().enumerate() {
            if pixel[..3] != [0; 3] {
                assert!([place % side, place / side].iter().all(|at| (1..side - 1).contains(at)));
                lit += 1;
            }
        }
        lit
    });
    assert!(small > 5000 && small.abs_diff(large) < 50, "{small} {large}");
    assert!(draw(0.).is_err());
}

#[test]
fn preview_browser_searches_known_assets_even_when_the_game_files_are_absent() {
    let world = World::of(sb_contract::ProjectType::ER, &[("chr/c1000.chrbnd.dcx", vec![])], &[]);
    let find = |filter: &str, exact: bool| {
        let args = json!({ "kind": "Asset", "map": null, "filter": filter, "exact": exact });
        let rows: Vec<Value> = world.task("preview/browser/models", args).unwrap();
        rows.iter().map(|row| row["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let all = find("", false);
    assert!(all.len() > 1000 && all.is_sorted());
    assert_eq!(find("AEG099_001", false), ["aeg099_001"]);
    assert!(find("aeg099", false).len() > 100);
    assert_eq!(find("aeg099_001", true), ["aeg099_001"]);
    assert!(find("aeg099_00", true).is_empty());
}

#[test]
fn shared_anibnd_drives_the_live_model_and_stopping_restores_the_markers() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sb-resources/tests/fixtures/animation_data/anibnds/er/chr");
    let files = [
        ("chr/c2041.chrbnd.dcx", world::binder(&[("c2041", world::model())])),
        ("chr/c2000.anibnd.dcx", std::fs::read(root.join("c2000.anibnd.dcx")).unwrap()),
        ("chr/c2000_div00.anibnd.dcx", std::fs::read(root.join("c2000_div00.anibnd.dcx")).unwrap()),
    ];
    let world = World::of(sb_contract::ProjectType::ER, &files, &[]);
    let model = world.show(0, "c2041").unwrap().unwrap();
    if !editor::with_card(&world.host) {
        return;
    }
    world.set(|settings| {
        settings.ModelEditor_DisplayNodes = true;
        settings.ModelEditor_ViewMeshes = true;
        settings.ModelEditor_DisplayNodeLabels = true;
        settings.ModelEditor_Labels_Selected_Only = false;
    });
    let view: ViewportId = world.task("model/viewport/open", json!({"view":0})).unwrap();
    let sync = |reload| world.task::<Value>("model/viewport/sync", json!({"viewport":view, "reload":reload})).unwrap();
    let labels = || world.call::<Value>("model/viewport/labels", json!(view)).unwrap();
    let status = || world.call::<Value>("preview/animation/status", json!(view)).unwrap();
    sync(false);
    let initial = editor::draw(&world.host, view);
    let rest = labels();
    assert_eq!(status()["model"], "c2041");
    let selected = json!({"viewport":view, "target":status()["target"]});
    let catalog: Value = world.task("preview/animation/list", selected.clone()).unwrap();
    assert_eq!(catalog["source"], "c2000");
    assert_eq!(catalog["animations"][0]["name"], "a000_003000");
    let play = || world.task::<()>("preview/animation/play", json!({"selected":selected, "index":0, "hold":true}));
    play().unwrap();
    let control =
        |action| world.call::<()>("preview/animation/control", json!({"selected":selected,"action":action})).unwrap();
    assert_eq!(status()["active"][0]["playing"], false);
    control(json!({"kind":"loop", "value":false}));
    control(json!({"kind":"speed", "value":1.5}));
    control(json!({"kind":"rootMotion", "value":true}));
    play().unwrap();
    assert_eq!(status()["active"][0]["rootMotion"], true);
    control(json!({"kind":"seek", "value":0.05}));
    assert_eq!(status()["active"][0]["looping"], false);
    assert_eq!(status()["active"][0]["speed"], 1.5);
    assert!((status()["active"][0]["frame"].as_f64().unwrap() - 1.5).abs() < 0.001);
    let posed = editor::draw(&world.host, view);
    assert_ne!(labels(), rest);
    assert!(posed != initial);
    control(json!({"kind":"pause", "value":false}));
    assert_eq!(status()["active"][0]["playing"], true);
    control(json!({"kind":"stop"}));
    editor::draw(&world.host, view);
    assert_eq!(labels(), rest);
    assert_eq!(status()["active"], json!([]));
    sync(true);
    assert!(play().is_err(), "the old target no longer names this instance");
    assert!(!world.is_unsaved(model));
    editor::release(&world.host, view, || world.call::<()>("viewport/release", json!(view))).unwrap();
}

#[test]
fn composite_character_wears_parts_in_the_live_view_without_editing_its_skeleton() {
    let mut skeleton = world::model();
    skeleton.meshes.clear();
    let files = [
        ("chr/c0000.chrbnd.dcx", world::binder(&[("c0000", skeleton)])),
        ("chr/c1010.chrbnd.dcx", world::binder(&[("c1010", world::model())])),
        ("parts/fc_m_0100.partsbnd.dcx", world::binder(&[("fc_m_0100", world::model())])),
        ("parts/hd_m_9110.partsbnd.dcx", world::binder(&[("hd_m_9110", world::model())])),
    ];
    let world = World::new(&files);
    let doc = world.show(0, "c0000").unwrap().unwrap();
    let subject = || world.call::<Value>("model/preview/subject", json!(0)).unwrap();
    let catalog = world.call::<Value>("preview/wardrobe/options", Value::Null).unwrap();
    assert_eq!(catalog["slots"][0][0]["name"], "hd_m_9110");
    assert_eq!(subject()["parts"][0]["name"], "fc_m_0100");
    let mut choices = subject()["choices"].clone();
    let dress = |value: &Value| world.call::<()>("model/preview/dress", json!({"view":0,"doc":doc,"choices":value}));
    choices["individual"] = json!(true);
    choices["parts"][2] = json!("hd_m_9110");
    assert!(dress(&choices).is_err(), "a helmet cannot occupy the arms slot");
    choices["parts"][2] = Value::Null;
    choices["parts"][0] = json!("hd_m_9110");
    dress(&choices).unwrap();
    assert_eq!(subject()["parts"][1]["name"], "hd_m_9110");
    assert_eq!(subject()["choices"], choices);
    if editor::with_card(&world.host) {
        world.set(|settings| {
            settings.ModelEditor_ViewMeshes = true;
            settings.ModelEditor_DisplayNodes = false;
            settings.ModelEditor_DisplayDummies = false;
        });
        let view: ViewportId = world.task("model/viewport/open", json!({"view":0})).unwrap();
        let sync = || world.task::<Value>("model/viewport/sync", json!({"viewport":view,"reload":false})).unwrap();
        let equipped = sync();
        assert_eq!(equipped["meshes"], 0);
        assert_eq!(equipped["characterParts"], 2);
        editor::draw(&world.host, view);
        choices["parts"][0] = Value::Null;
        dress(&choices).unwrap();
        assert_eq!(sync()["characterParts"], 1);
        editor::release(&world.host, view, || world.call::<()>("viewport/release", json!(view))).unwrap();
    }
    world.show(0, "c1010").unwrap().unwrap();
    assert!(dress(&choices).is_err());
    assert!(!world.is_unsaved(doc));
}

#[test]
fn clearing_a_mask_restores_only_mesh_visibility() {
    let (world, doc) = World::with_model();
    let mesh = world.objects(doc, ObjectKind::Mesh)[0];
    let node = world.objects(doc, ObjectKind::Node)[0];
    let hide = json!({"view":0, "object":null, "sameKind":false, "visible":false});
    world.call::<()>("model/contents/set-visible", hide).unwrap();
    let hidden = |id| world.view(0, |view| view.is_hidden(id));
    assert!(hidden(mesh));
    let toggle = |choice| world.call::<()>("model/preview/masks", json!({"view":0,"doc":doc,"choice":choice}));
    assert!(toggle(json!({"index":0,"id":10000000})).is_err());
    assert!(hidden(mesh));
    toggle(Value::Null).unwrap();
    assert!(!hidden(mesh));
    assert!(hidden(node));
    assert!(!world.is_unsaved(doc));
}
