//! Exercise the owner behind the live model viewport with a synthetic two-mesh FLVER.
#[path = "../../../sb-render/tests/common/editor.rs"]
mod graphics;
#[path = "../../tests/world/mod.rs"]
mod world;

use parking_lot::{Mutex, MutexGuard};
use sb_contract::{DocId, ErrorCode};
use sb_edit::Edit;
use sb_io::{Quaternion, Vector3};
use sb_render::presenter::ViewportId;
use sb_render::scene_core::SelectableId;
use sb_render::viewport_host::ViewportOwner;
use sb_settings::{GizmosMode, GizmosOrigin, Settings};
use sb_viewport::{Drag, SelectMode, Transform, ViewportCamera, ViewportRect};
use serde_json::{json, Value};
use std::{sync::Arc, time::Instant};

use super::{Owner, Scene};
use crate::model_core::{history, ModelViews, ObjectKind};
use world::World;

struct Bench {
    owner: Owner,
    scene: Arc<Scene>,
    id: ViewportId,
    world: World,
    model: DocId,
    // Keep validation-layer devices serial, including their teardown.
    _device: MutexGuard<'static, ()>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(self.scene.stage.card.gpu.errors(), [] as [String; 0]);
        }
    }
}

impl Bench {
    fn new() -> Option<Self> {
        static DEVICE: Mutex<()> = Mutex::new(());
        let guard = DEVICE.lock();
        let (world, model) = World::with_model();
        if !graphics::with_card(&world.host) {
            return None;
        }
        world.set(|s| {
            s.ModelEditor_DisplayNodes = true;
            s.ModelEditor_DisplayDummies = true;
            s.ModelEditor_DisplayNodeLabels = true;
            s.ModelEditor_DisplayDummyLabels = true;
            s.ModelEditor_Labels_Selected_Only = false;
            s.ModelEditor_ViewMeshes = true;
        });
        let id = world.task("model/viewport/open", json!({"view":0})).unwrap();
        let scene = world.read(|p| sb_render::editor::state::<Scene>(p, id).unwrap());
        let bench = Self { owner: Owner::new(scene.clone()), scene, id, world, model, _device: guard };
        let first = bench.sync(false);
        assert_eq!(first["meshes"], 2);
        assert_eq!(first["labels"].as_array().unwrap().len(), 10);
        Some(bench)
    }

    fn sync(&self, reload: bool) -> Value {
        self.world.task("model/viewport/sync", json!({"viewport":self.id,"reload":reload})).unwrap()
    }

    fn objects(&self, kind: ObjectKind) -> Vec<u32> {
        self.world.objects(self.model, kind)
    }

    fn select(&mut self, objects: &[u32]) {
        self.owner.select(SelectMode::Replace, objects);
        self.sync(false);
    }

    fn middle(&self, object: u32) -> Vector3 {
        self.scene.drawn.read().objects[&object].bounds().unwrap().center()
    }

    fn marker(&self, object: u32) -> Vector3 {
        self.scene.drawn.read().objects[&object].marker_look().world.translation()
    }

    fn target(&mut self) -> Transform {
        self.owner.target(&self.world.host.shared.get::<Settings>().viewport).unwrap().place
    }

    fn drag(&mut self, by: Vector3, is_over: bool) {
        let from = self.target();
        let to = Transform::new(from.position + by, from.rotation, from.scale);
        self.owner.drag(&Drag {
            what: super::owner::Target::Model(self.model),
            mode: GizmosMode::Translate,
            from,
            to,
            is_over,
        });
    }
}

#[track_caller]
fn close_to(a: Vector3, b: Vector3) {
    assert!(a.distance(b) < 1e-4, "{a:?} is not {b:?}");
}

#[test]
fn mounted_capture_refreshes_matching_materials_without_replacing_unsaved_models() {
    use sb_resources::material_definitions::MaterialPreview;
    use std::collections::BTreeSet;

    let Some(b) = Bench::new() else { return };
    let file = DocId(12345);
    let mesh = b.objects(ObjectKind::Mesh)[0];
    let shown = || b.scene.drawn.read().objects[&mesh].mesh_proxy();
    let capture = |name: &str| {
        b.world.edit(|p| {
            MaterialPreview::queue(p, BTreeSet::from([(file, name.to_owned())]));
            Ok(())
        });
        super::synchronize(&b.world.cx(), 0).unwrap().unwrap();
    };
    let initial = shown();
    capture("Unrelated");
    assert!(Arc::ptr_eq(&initial, &shown()));
    capture("sKiN");
    let refreshed = shown();
    assert!(!Arc::ptr_eq(&initial, &refreshed));
    b.world.host.shared.update::<Settings, _>(|s| s.material_editor.MaterialEditor_Live_Preview = false);
    capture("Skin");
    assert!(Arc::ptr_eq(&refreshed, &shown()));
    b.world.edit(|p| {
        MaterialPreview::saved(p, file);
        Ok(())
    });
    b.sync(false);
    let saved = shown();
    assert!(!Arc::ptr_eq(&refreshed, &saved));

    b.world.host.shared.update::<Settings, _>(|s| s.material_editor.MaterialEditor_Live_Preview = true);
    b.world.edit(|p| {
        p.mark_unsaved(b.model);
        Ok(())
    });
    capture("Skin");
    assert!(Arc::ptr_eq(&saved, &shown()));
    assert!(b.world.is_unsaved(b.model));
}

#[test]
fn switches_models_and_picks_only_visible_objects() {
    let Some(mut b) = Bench::new() else { return };
    let meshes = b.objects(ObjectKind::Mesh);
    let dummy = b.objects(ObjectKind::Dummy)[1];
    let settings = b.world.host.shared.get::<Settings>();
    let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 200, 200), &settings.viewport);
    b.owner.advance(Instant::now(), &mut camera, &settings.viewport);
    assert_eq!(camera.speed_factor, 0.25);
    let object = |b: &Bench, id: u32| b.owner.object(SelectableId(id.into()));
    assert_eq!(object(&b, meshes[0]), Some((meshes[0], sb_viewport::ObjectKind::Mesh)));
    assert_eq!(object(&b, dummy), Some((dummy, sb_viewport::ObjectKind::Other)));
    assert_eq!(object(&b, 1_000_000), None);
    let hide = json!({ "view": 0, "object": meshes[0], "sameKind": false, "visible": false });
    b.world.call::<()>("model/contents/set-visible", hide).unwrap();
    b.sync(false);
    assert_eq!(object(&b, meshes[0]), None);

    b.owner.select(SelectMode::Replace, &[meshes[1]]);
    b.owner.select(SelectMode::Add, &[dummy]);
    assert_eq!(b.world.view(0, |v| v.selection().to_vec()), [meshes[1], dummy]);
    b.select(&[dummy]);
    assert!(!b.owner.target(&settings.viewport).unwrap().can_be_scaled);
    b.select(&[]);
    assert_eq!(b.world.view(0, |v| v.selection().len()), 0);
    let nothing = b.world.call::<Value>("model/viewport/pull", json!(b.id));
    assert_eq!(nothing.unwrap_err().code, ErrorCode::Refused);
    b.select(&[b.objects(ObjectKind::Material)[0]]);
    let material = b.world.call::<Value>("model/viewport/pull", json!(b.id));
    assert_eq!(material.unwrap_err().code, ErrorCode::Refused);

    b.model = b.world.show(0, "c1010").unwrap().unwrap();
    assert_eq!(b.sync(false)["doc"], json!(b.model));
    assert_eq!(object(&b, meshes[1]), None);
    b.world.edit(|project| ModelViews::unload(project, 0));
    assert_eq!(b.sync(false)["doc"], Value::Null);
    assert!(b.scene.drawn.read().objects.is_empty());
    assert!(b.owner.target(&settings.viewport).is_none());
}

#[test]
fn meshes_are_moved_and_drawn_anew() {
    let Some(mut bench) = Bench::new() else { return };
    let mesh = bench.objects(ObjectKind::Mesh)[1];
    bench.select(&[mesh]);
    let start = bench.middle(mesh);
    close_to(bench.target().position, start);
    let by = Vector3::new(1.0, 0.0, 2.0);

    // Releasing at the starting point discards the temporary transform.
    bench.drag(by, false);
    bench.drag(Vector3::ZERO, true);
    close_to(bench.middle(mesh), start);
    assert!(!bench.world.is_unsaved(bench.model));

    // Shown at once, and an edit when it is over
    bench.drag(by, false);
    close_to(bench.middle(mesh), start + by);
    assert!(!bench.world.is_unsaved(bench.model));
    let pose = bench.world.read(|p| crate::model_edits::gizmo_pose(p, bench.model, mesh).unwrap().unwrap());
    close_to(pose.position, start);
    bench.drag(by, true);
    assert!(bench.world.is_unsaved(bench.model));
    close_to(bench.middle(mesh), start + by);
    // Again before the first is there
    bench.drag(by, true);
    close_to(bench.middle(mesh), start + by * 2.0);
    bench.sync(false);
    close_to(bench.middle(mesh), start + by * 2.0);
    close_to(bench.target().position, start + by * 2.0);
    bench.world.edit(|project| project.undo(history(0)));
    bench.sync(false);
    close_to(bench.middle(mesh), start + by);

    // Without the setting a drag is still shown, and other edits wait
    bench.world.set(|settings| settings.ModelEditor_Viewport_Live_Preview = false);
    bench.drag(by, true);
    bench.sync(false);
    close_to(bench.middle(mesh), start + by * 2.0);
    bench.world.edit(|project| project.undo(history(0)));
    bench.sync(false);
    close_to(bench.middle(mesh), start + by);
    // The hand, which has the mesh
    let node = bench.objects(ObjectKind::Node)[3];
    bench.select(&[node]);
    bench.drag(Vector3::UNIT_Y, true);
    bench.sync(false);
    close_to(bench.middle(mesh), start + by);
    bench.sync(true);
    close_to(bench.middle(mesh), start + by + Vector3::UNIT_Y);

    // A copy is there at once also without it, and what is deleted goes
    bench.select(&[mesh]);
    bench.world.call::<Value>("model/object/duplicate", json!({ "view": 0, "objects": null })).unwrap();
    assert_eq!(bench.sync(false)["meshes"], 3);
    bench.world.edit(|project| project.undo(history(0)));
    assert_eq!(bench.sync(false)["meshes"], 2);
}

#[test]
fn recoloring_the_rig_preserves_the_selected_marker_and_the_uploaded_model() {
    let Some(mut bench) = Bench::new() else { return };
    let bone = bench.objects(ObjectKind::Node)[2];
    let dummy = bench.objects(ObjectKind::Dummy)[1];
    let mesh = bench.objects(ObjectKind::Mesh)[0];
    bench.select(&[bone]);
    let before = bench.scene.drawn.read().objects[&mesh].mesh_proxy();
    let positions = [bone, dummy].map(|id| bench.marker(id));
    bench.world.host.shared.update(|settings: &mut Settings| {
        settings.graphics.GFX_Renderable_Default_Wireframe_Alpha = 100.;
        let view = &mut settings.viewport;
        view.Viewport_Bone_Marker_Base_Color = sb_settings::Vector3::new(1., 0., 1.);
        view.Viewport_Bone_Marker_Highlight_Color = sb_settings::Vector3::new(0., 1., 0.);
        view.Viewport_Dummy_Polygon_Base_Color = sb_settings::Vector3::new(0., 0., 1.);
    });
    bench.sync(false);
    let drawn = bench.scene.drawn.read();
    assert!(Arc::ptr_eq(&before, &drawn.objects[&mesh].mesh_proxy()));
    let [node, point] = [bone, dummy].map(|id| drawn.objects[&id].marker_look());
    assert_eq!([node.world.translation(), point.world.translation()], positions);
    assert!(node.selected);
    assert!(!point.selected);
    assert_eq!(node.material.color, [255, 0, 255, 255]);
    assert_eq!(node.highlight, [0, 255, 0, 255]);
    assert_eq!(point.material.color, [0, 0, 255, 255]);
}

#[test]
fn bones_carry_descendants_once_and_the_labels_move_with_them() {
    let Some(mut bench) = Bench::new() else { return };
    let (nodes, dummies) = (bench.objects(ObjectKind::Node), bench.objects(ObjectKind::Dummy));
    let [spine, hand, dummy] = [nodes[2], nodes[3], dummies[2]];
    bench.select(&[spine, dummy]);
    let before = [spine, hand, dummy, nodes[1]].map(|id| bench.marker(id));
    let by = Vector3::new(0.5, 0.25, -1.0);
    for is_over in [false, true] {
        bench.drag(by, is_over);
        for (object, before) in [spine, hand, dummy].into_iter().zip(before) {
            close_to(bench.marker(object), before + by);
        }
        close_to(bench.marker(nodes[1]), before[3]);
        assert_eq!(bench.world.is_unsaved(bench.model), is_over);
    }
    assert_eq!(bench.world.view(0, |v| v.selection().to_vec()), [spine, dummy]);

    bench.select(&[spine]);
    bench.world.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Gizmo_Origin = GizmosOrigin::World;
    });
    let from = bench.target();
    let turned = Quaternion::from_axis_angle(Vector3::UNIT_Y, 1.0) * from.rotation;
    let to = Transform::new(from.position, turned, from.scale);
    bench.owner.drag(&Drag {
        what: super::owner::Target::Model(bench.model),
        mode: GizmosMode::Rotate,
        from,
        to,
        is_over: true,
    });
    close_to(bench.marker(spine), before[0] + by);
    assert!(bench.marker(hand).distance(before[1] + by) > 0.1);

    let labels: Vec<Value> = bench.world.call("model/viewport/labels", json!(bench.id)).unwrap();
    assert_eq!(labels.len(), 10);
    assert_eq!(labels[0]["text"], "Spine");
    assert_eq!(labels[0]["selected"], true);
    assert_eq!(labels[0]["dummy"], false);
    assert_eq!(labels.iter().filter(|label| label["dummy"] == true).count(), dummies.len());
    let label = labels.iter().find(|label| label["text"] == "Hand").unwrap();
    let [x, y, z] = serde_json::from_value(label["position"].clone()).unwrap();
    close_to(Vector3::new(x, y, z), bench.marker(hand));
}

#[test]
fn a_page_clicks_a_mesh_then_hides_it_in_this_viewport_only() {
    use crate::model_core::pose::bone_world_matrices;
    use sb_render::presenter::{
        protocol::{FrameRequest, InputEvent, Modifiers},
        FramePresenter, Viewports,
    };
    use std::{sync::mpsc, time::Duration};

    struct Printed(mpsc::Sender<(u32, Vec<u8>)>);
    impl FramePresenter for Printed {
        fn present(&self, header: &[u8], pixels: &[u8]) -> std::io::Result<()> {
            // The presenter's final frames are always full-size RGBA.
            if u32::from_le_bytes(header[28..32].try_into().unwrap()) != 0 {
                let input = u32::from_le_bytes(header[8..12].try_into().unwrap());
                let _ = self.0.send((input, pixels.to_vec()));
            }
            Ok(())
        }
        fn stop(&self) {}
    }

    let Some(b) = Bench::new() else { return };
    let mesh = b.objects(ObjectKind::Mesh)[1];
    b.world.set(|s| {
        s.ModelEditor_DisplayNodes = false;
        s.ModelEditor_DisplayDummies = false;
    });
    b.sync(false);
    graphics::draw(&b.world.host, b.id);
    let viewport = b.world.host.shared.get::<Viewports>().get(b.id).unwrap();
    let (tx, rx) = mpsc::channel();
    let connection = viewport.connect(Arc::new(Printed(tx)));
    let end = Instant::now() + Duration::from_secs(120);
    let request = |input, events| {
        assert!(connection.request(FrameRequest { size: [320, 240], pictures: 100_000, input, events }));
        // An empty click need not draw anything. Queue a frame so that its input
        // acknowledgement arrives even when there was no change to the selection.
        loop {
            assert!(b.scene.stage.changes.send(|_, _| {}));
            let (ack, pixels) = rx.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap();
            if ack >= input {
                return pixels;
            }
        }
    };
    // Connecting replaces the previous page. Give it its size before projecting a click.
    request(0, Vec::new());
    let hand = b.world.doc(b.model, |doc| bone_world_matrices(&doc.flver().nodes)[3]);
    let point = Vector3::new(0.1, 0.1, 0.0).transform(&hand);
    let click = |number: u32, visible: bool| {
        let settings = b.world.host.shared.get::<Settings>();
        let (at, _) = b.scene.stage.viewport.camera().view(&settings.viewport).world_to_screen(point);
        assert!((0.0..320.0).contains(&at.x) && (0.0..240.0).contains(&at.y), "projected outside the canvas: {at:?}");
        // The first mesh may have appeared before the second one is uploaded. Wait
        // for the expected pixels on the second mesh before sending exactly one click.
        let offset = 4 * (at.x as usize + 320 * at.y as usize);
        loop {
            let pixels = request(2 * (number - 1), Vec::new());
            assert_eq!(pixels.len(), 320 * 240 * 4);
            if (pixels[offset..offset + 4] != pixels[..4]) == visible {
                break;
            }
            assert!(Instant::now() < end, "mesh visibility never became {visible}");
        }
        let (button, at, modifiers) = (0, [at.x, at.y], Modifiers::default());
        let events = vec![InputEvent::Down { button, at, modifiers }, InputEvent::Up { button, at, modifiers }];
        request(2 * number, events);
        b.world.view(0, |view| view.selection().to_vec())
    };
    assert_eq!(click(1, true), [mesh]);
    b.world.edit(|project| ModelViews::select(project, 0, &[], sb_contract::list::SelectMode::Replace));
    let state = json!({"meshes":false,"collision":true});
    b.world.call::<()>("model/viewport/show", json!({ "viewport": b.id, "shown": state })).unwrap();
    assert_eq!(b.world.call::<Value>("model/viewport/state", json!(b.id)).unwrap(), state);
    assert!(b.owner.object(SelectableId(mesh.into())).is_none());
    assert!(b.world.host.shared.get::<Settings>().model_editor.ModelEditor_ViewMeshes);
    assert!(click(2, false).is_empty());
    b.world.set(|s| s.ModelEditor_ViewMeshes = false);
    assert_eq!(b.sync(false)["meshes"], 0);
    b.world
        .call::<()>("model/viewport/show", json!({ "viewport": b.id, "shown": {"meshes":true,"collision":false} }))
        .unwrap();
    assert_eq!(b.sync(false)["meshes"], 2);
    assert_eq!(click(3, true), [mesh]);
    assert!(!b.world.host.shared.get::<Settings>().model_editor.ModelEditor_ViewMeshes);
    connection.close();
    b.world.call::<()>("viewport/release", json!(b.id)).unwrap();
    let next: ViewportId = b.world.task("model/viewport/open", json!({"view":0})).unwrap();
    assert_eq!(
        b.world.call::<Value>("model/viewport/state", json!(next)).unwrap(),
        json!({"meshes":false,"collision":true})
    );
}

#[test]
fn frame_selection_handles_a_model_root_and_an_empty_selection_separately() {
    let Some(mut b) = Bench::new() else { return };
    let bounds = |b: &Bench, selection| b.world.read(|p| super::frame_bounds(p, &b.scene, selection).unwrap());
    let whole = bounds(&b, false).unwrap();
    assert_eq!(bounds(&b, true), None);
    let hand = b.objects(ObjectKind::Node)[3];
    b.select(&[hand]);
    assert_ne!(bounds(&b, true).unwrap(), whole);
    b.world.click("model/contents", json!({"view":0}), json!({"kind":"One","id":b.model.0}), "Replace").unwrap();
    assert_eq!(bounds(&b, true), Some(whole));
}

#[test]
fn adding_a_dummy_uses_its_views_camera_unless_a_point_or_bone_was_selected() {
    let Some(mut b) = Bench::new() else { return };
    b.world.host.shared.update(|s: &mut Settings| s.map_editor.Toolbar_Move_to_Camera_Offset = 8.0);
    b.world.call::<()>("model/viewport/rotate", json!({"view":0,"angles":[0,90,0]})).unwrap();
    b.select(&[]);
    let camera = b.scene.stage.viewport.camera().transform;
    let target = camera.position + Vector3::UNIT_Z.rotate(camera.rotation) * 8.0;
    assert!(target.length() > 0.1);
    let before = b.objects(ObjectKind::Dummy);
    let check = |b: &Bench, point: Value, expected: Vector3| {
        b.world.call::<Value>("model/object/add-dummy", json!({"view":0,"point":point})).unwrap();
        b.sync(false);
        let dummies = b.objects(ObjectKind::Dummy);
        assert_eq!(dummies.len(), before.len() + 1);
        close_to(b.marker(*dummies.last().unwrap()), expected);
        b.world.edit(|project| project.undo(history(0))).unwrap();
        assert_eq!(b.objects(ObjectKind::Dummy), before);
    };
    check(&b, Value::Null, target);
    check(&b, json!([1, 2, 3]), Vector3::new(1., 2., 3.));
    let hand = b.objects(ObjectKind::Node)[3];
    b.select(&[hand]);
    check(&b, Value::Null, b.marker(hand));
}

#[test]
fn pull_keeps_the_mesh_and_dummy_together_while_preview_is_paused() {
    let Some(mut b) = Bench::new() else { return };
    let (dummy, mesh) = (b.objects(ObjectKind::Dummy)[0], b.objects(ObjectKind::Mesh)[1]);
    b.select(&[dummy, mesh]);
    let visibility = b.scene.filters.lock().shown;
    let framing = b.world.view(0, |view| b.scene.drawn.read().bounds(Some(view), visibility).unwrap());
    assert!(framing.max.z > 2.9 && framing.min.z <= 0.0);
    b.world.host.shared.update(|s: &mut Settings| {
        s.model_editor.ModelEditor_Viewport_Live_Preview = false;
        s.viewport.Viewport_Gizmo_Origin = GizmosOrigin::BoundingBox;
        s.map_editor.Toolbar_Move_to_Camera_Offset = 3.0;
    });
    let camera = b.scene.stage.viewport.camera().transform;
    let target = camera.position + Vector3::UNIT_Z.rotate(camera.rotation) * 3.0;
    let (before_marker, before_mesh) = (b.middle(dummy), b.middle(mesh));
    let changes = b.world.call::<Value>("model/viewport/pull", json!(b.id)).unwrap();
    assert!(!changes.is_null());
    b.sync(false);
    close_to((b.middle(dummy) + b.middle(mesh)) / 2.0, target);
    close_to(b.middle(dummy) - b.middle(mesh), before_marker - before_mesh);
    b.world.edit(|project| project.undo(history(0))).unwrap();
    b.sync(true);
    close_to(b.middle(dummy), before_marker);
    close_to(b.middle(mesh), before_mesh);
}
