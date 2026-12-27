//! With a graphics card. The model is that of the other tests: seven bones, three dummies and two triangles.

#[path = "../../tests/world/mod.rs"]
mod world;

use std::sync::{Mutex as StdMutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sb_contract::list::SelectMode;
use sb_contract::{DocId, ErrorCode};
use sb_edit::Edit;
use sb_io::{Quaternion, Vector3};
use sb_render::gpu_core::{Gpu, GpuError, GpuOptions};
use sb_render::presenter::protocol::{FrameRequest, InputEvent, Modifiers};
use sb_render::presenter::{Change, FramePresenter, Viewports};
use sb_render::scene_core::{ChangeQueue, RenderScene, SceneSizes, SelectableId};
use sb_render::textures::TableSizes;
use sb_render::viewport_host::{Card, Stage, ViewportOwner};
use sb_settings::{GizmosMode, GizmosOrigin, ViewportSettings};
use sb_viewport::{Drag, Transform, ViewportCamera, ViewportRect};
use serde_json::json;

use super::*;
use crate::model_core::pose::bone_world_matrices;
use crate::model_core::{history, ModelViews, ObjectKind};
use crate::model_edits::gizmo_pose;
use world::World;

/// A card for one test. The validation layers can crash when two are there at a time.
struct TestGpu(Arc<Gpu>, #[allow(dead_code)] MutexGuard<'static, ()>);

/// `None`, and the test is to be left out, where there is no card at all. With `SMITHBOX_REQUIRE_GPU`, as in CI, it fails.
fn gpu() -> Option<TestGpu> {
    static ALONE: StdMutex<()> = StdMutex::new(());
    let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let opened: std::result::Result<_, GpuError> = Gpu::open(GpuOptions { validation: true, ..Default::default() });
    match opened {
        Ok(gpu) => Some(TestGpu(gpu, alone)),
        Err(error) if std::env::var("SMITHBOX_REQUIRE_GPU").is_ok_and(|value| !value.is_empty()) => panic!("{error}"),
        Err(error) => {
            eprintln!("left out: {error}");
            None
        }
    }
}

impl Drop for TestGpu {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(self.0.errors(), [] as [String; 0]);
        }
    }
}

fn with_card(gpu: &TestGpu) -> (World, DocId) {
    let (world, model) = World::with_model();
    let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 18, bones: 1 << 12, textures };
    world.host.shared.get::<Graphics>().set(&world.host.shared, Card::new(&gpu.0, sizes).unwrap());
    (world, model)
}

#[track_caller]
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(120);
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The editor's side alone: the test does what the viewport does with it. Dropped from the top.
struct Bench {
    owner: Owner,
    open: Arc<Open>,
    queue: ChangeQueue,
    scene: RenderScene,
    stage: Stage,
    camera: ViewportCamera,
    world: World,
    model: DocId,
    _gpu: TestGpu,
}

impl Bench {
    fn new() -> Option<Self> {
        let gpu = gpu()?;
        let (world, model) = with_card(&gpu);
        let scenes = world.read(|project| ModelScenes::of(project).unwrap());
        let resources = scenes.resources(&world.cx()).unwrap();
        let options = ViewportOptions {
            editor: EDITOR,
            game: sb_contract::ProjectType::SDT,
            grids: Some(GridEditor::Model),
            lights: Default::default(),
        };
        let (stage, queue) = Stage::new(&world.host, &resources.card, options);
        let open = Arc::new(Open {
            view: 0,
            handle: stage.viewport.clone(),
            is_stale: true.into(),
            is_refresh_wanted: false.into(),
            shows_meshes: true.into(),
            shows_collision: true.into(),
            shown: Mutex::new(Shown::new(&stage)),
        });
        scenes.0.is_listening.get_or_init(|| world.host.subscribe(Arc::new(Listener(Arc::downgrade(&scenes.0)))));
        scenes.0.open.lock().insert(ViewportId(1), open.clone());
        let owner = Owner::new(&stage, world.id, open.clone(), &resources);
        let camera = ViewportCamera::new(ViewportRect::new(0, 0, 200, 200), &ViewportSettings::default());
        let scene = RenderScene::new();
        let mut bench = Self { owner, open, queue, scene, stage, camera, world, model, _gpu: gpu };
        bench.settle();
        Some(bench)
    }

    fn advance(&mut self) -> Change {
        let settings = self.world.host.shared.get::<Settings>();
        let change = self.owner.advance(Instant::now(), &mut self.camera, &settings.viewport);
        self.queue.run(&mut self.scene, &self.stage.card.resources);
        change
    }

    /// Until the model is drawn as it is
    fn settle(&mut self) {
        self.advance();
        until("the model is drawn", || {
            self.advance();
            self.owner.is_settled()
        });
        self.advance();
    }

    fn objects(&self, kind: ObjectKind) -> Vec<u32> {
        self.world.objects(self.model, kind)
    }

    fn select(&mut self, objects: &[u32]) {
        self.world.edit(|project| ModelViews::select(project, 0, objects, SelectMode::Replace));
        self.advance();
    }

    fn middle(&self, object: u32) -> Vector3 {
        self.open.shown.lock().middle(object).unwrap()
    }

    fn target(&mut self) -> Transform {
        let settings = self.world.host.shared.get::<Settings>();
        self.owner.target(&settings.viewport).unwrap().place
    }

    fn drag(&mut self, by: Vector3, is_over: bool) {
        let from = self.target();
        let to = Transform::new(from.position + by, from.rotation, from.scale);
        self.owner.drag(&Drag { what: (), mode: GizmosMode::Translate, from, to, is_over });
    }
}

#[track_caller]
fn close_to(a: Vector3, b: Vector3) {
    assert!(a.distance(b) < 1e-4, "{a:?} is not {b:?}");
}

/// A place of the second mesh, whose vertices are in the space of the hand
fn on_the_hand(world: &World, model: DocId, along: f32) -> Vector3 {
    let hand = world.doc(model, |doc| bone_world_matrices(&doc.flver().nodes)[3]);
    Vector3::new(along, along, 0.0).transform(&hand)
}

#[test]
fn the_model_of_the_view_is_drawn() {
    let Some(mut bench) = Bench::new() else { return };
    assert_eq!(bench.open.shown.lock().kinds(), [10, 2, 0]);
    let meshes = bench.objects(ObjectKind::Mesh);
    let place = bench.world.read(|project| gizmo_pose(project, bench.model, meshes[1]).unwrap().unwrap());
    close_to(bench.middle(meshes[1]), place.position);
    // The camera looks at all of it, and goes slower than in a map
    let view = bench.camera.view(&ViewportSettings::default());
    for mesh in &meshes {
        let (at, is_in_front) = view.world_to_screen(bench.middle(*mesh));
        assert!(is_in_front && at.x > 0.0 && at.x < 200.0 && at.y > 0.0 && at.y < 200.0, "{at:?}");
    }
    assert_eq!(bench.camera.speed_factor, 0.25);

    // Only what is seen can be clicked
    let dummies = bench.objects(ObjectKind::Dummy);
    let object = |bench: &Bench, id: u32| bench.owner.object(SelectableId(u64::from(id)));
    assert_eq!(object(&bench, meshes[0]), Some((meshes[0], sb_viewport::ObjectKind::Mesh)));
    assert_eq!(object(&bench, dummies[0]), Some((dummies[0], sb_viewport::ObjectKind::Other)));
    assert_eq!(object(&bench, 1_000_000), None);
    let hide = json!({ "view": 0, "object": meshes[0], "sameKind": false, "visible": false });
    bench.world.call::<()>("model/contents/set-visible", hide).unwrap();
    bench.advance();
    assert_eq!(object(&bench, meshes[0]), None);

    bench.owner.select(sb_viewport::SelectMode::Replace, &[meshes[1]]);
    bench.owner.select(sb_viewport::SelectMode::Add, &[dummies[1]]);
    assert_eq!(bench.world.view(0, |view| view.selection().to_vec()), [meshes[1], dummies[1]]);
    bench.owner.select(sb_viewport::SelectMode::Replace, &[]);
    assert_eq!(bench.world.view(0, |view| view.selection().len()), 0);

    // Another model, and none
    let before = bench.camera.transform.position;
    bench.camera.transform.position = Vector3::splat(50.0);
    bench.model = bench.world.show(0, "c1010").unwrap().unwrap();
    bench.settle();
    assert_eq!(bench.open.shown.lock().kinds(), [10, 2, 0]);
    close_to(bench.camera.transform.position, before);
    bench.world.edit(|project| ModelViews::unload(project, 0));
    bench.advance();
    assert_eq!(bench.open.shown.lock().kinds(), [0, 0, 0]);
    assert!(bench.owner.target(&ViewportSettings::default()).is_none());
}

#[test]
fn meshes_are_moved_and_drawn_anew() {
    let Some(mut bench) = Bench::new() else { return };
    let mesh = bench.objects(ObjectKind::Mesh)[1];
    bench.select(&[mesh]);
    let start = bench.middle(mesh);
    close_to(bench.target().position, start);
    let by = Vector3::new(1.0, 0.0, 2.0);

    // Shown at once, and an edit when it is over
    bench.drag(by, false);
    close_to(bench.middle(mesh), start + by);
    assert!(!bench.world.is_unsaved(bench.model));
    bench.drag(by, true);
    assert!(bench.world.is_unsaved(bench.model));
    close_to(bench.middle(mesh), start + by);
    // Again before the first is there
    bench.drag(by, true);
    close_to(bench.middle(mesh), start + by * 2.0);
    bench.settle();
    close_to(bench.middle(mesh), start + by * 2.0);
    close_to(bench.target().position, start + by * 2.0);
    bench.world.edit(|project| project.undo(history(0)));
    bench.settle();
    close_to(bench.middle(mesh), start + by);

    // Without the setting a drag is still shown, and other edits wait
    bench.world.set(|settings| settings.ModelEditor_Viewport_Live_Preview = false);
    bench.drag(by, true);
    bench.settle();
    close_to(bench.middle(mesh), start + by * 2.0);
    assert!(bench.owner.has_moves());
    bench.world.edit(|project| project.undo(history(0)));
    bench.settle();
    close_to(bench.middle(mesh), start + by);
    assert!(!bench.owner.has_moves(), "it was made anew, or the undone move would stay");
    // The hand, which has the mesh
    let node = bench.objects(ObjectKind::Node)[3];
    bench.select(&[node]);
    bench.drag(Vector3::UNIT_Y, true);
    bench.settle();
    close_to(bench.middle(mesh), start + by);
    bench.world.call::<()>("model/viewport/refresh", json!({ "viewport": 1 })).unwrap();
    bench.settle();
    close_to(bench.middle(mesh), start + by + Vector3::UNIT_Y);

    // A copy is there at once also without it, and what is deleted goes
    bench.select(&[mesh]);
    bench.world.call::<serde_json::Value>("model/object/duplicate", json!({ "view": 0, "objects": null })).unwrap();
    bench.settle();
    assert_eq!(bench.open.shown.lock().kinds(), [10, 3, 0]);
}

#[test]
fn bones_carry_what_is_under_them() {
    let Some(mut bench) = Bench::new() else { return };
    let (nodes, dummies) = (bench.objects(ObjectKind::Node), bench.objects(ObjectKind::Dummy));
    let place = |bench: &Bench, object: u32| bench.open.shown.lock().place(object).unwrap();
    // The spine has the hand and dummy 2 under it. The dummy is selected too, and still moves once
    let [spine, hand, dummy] = [nodes[2], nodes[3], dummies[2]];
    bench.select(&[spine, dummy]);
    let before = [spine, hand, dummy, nodes[1]].map(|object| place(&bench, object));
    let by = Vector3::new(0.5, 0.25, -1.0);
    for is_over in [false, true] {
        bench.drag(by, is_over);
        for (object, before) in [spine, hand, dummy].into_iter().zip(before) {
            close_to(place(&bench, object), before + by);
        }
        close_to(place(&bench, nodes[1]), before[3]);
    }
    assert_eq!(bench.world.view(0, |view| view.selection().to_vec()), [spine, dummy]);

    // The handles turn a bone around where they are
    bench.select(&[spine]);
    bench.world.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Gizmo_Origin = GizmosOrigin::World;
    });
    let from = bench.target();
    let turned = Quaternion::from_axis_angle(Vector3::UNIT_Y, 1.0) * from.rotation;
    let to = Transform::new(from.position, turned, from.scale);
    bench.owner.drag(&Drag { what: (), mode: GizmosMode::Rotate, from, to, is_over: true });
    close_to(place(&bench, spine), before[0] + by);
    assert!(place(&bench, hand).distance(before[1] + by) > 0.1);

    // The labels are at the same places
    let labels: Vec<serde_json::Value> = bench.world.call("model/viewport/labels", json!({ "view": 0 })).unwrap();
    assert_eq!(labels.len(), 10);
    let of = |object: u32| labels.iter().find(|label| label["object"] == object).unwrap();
    assert_eq!((&of(hand)["text"], &of(hand)["isDummy"]), (&json!("Hand"), &json!(false)));
    assert_eq!((&of(dummy)["text"], &of(dummy)["isSelected"]), (&json!("100"), &json!(false)));
    let [x, y, z] = [0, 1, 2].map(|axis| of(hand)["at"][axis].as_f64().unwrap() as f32);
    close_to(Vector3::new(x, y, z), place(&bench, hand));
}

#[test]
fn the_selection_is_framed_and_pulled() {
    let Some(mut bench) = Bench::new() else { return };
    let (dummy, mesh) = (bench.objects(ObjectKind::Dummy)[0], bench.objects(ObjectKind::Mesh)[1]);
    bench.select(&[dummy, mesh]);
    let framing = bench.open.shown.lock().framing(&[dummy, mesh]).unwrap();
    assert!(framing.max.z > 2.9 && framing.min.z <= 0.0);
    // Shown also when edits aren't
    bench.world.set(|settings| settings.ModelEditor_Viewport_Live_Preview = false);
    let pull = || bench.world.call::<serde_json::Value>("model/viewport/pull", json!({ "viewport": 1 })).unwrap();
    pull();
    let camera = bench.stage.viewport.camera().transform.position;
    bench.settle();
    // Together, so their middle is there
    let at = (bench.middle(dummy) + bench.middle(mesh)) / 2.0;
    close_to(at, camera + Vector3::UNIT_Z * 3.0);
    bench.select(&[]);
    let nothing = bench.world.call::<serde_json::Value>("model/viewport/pull", json!({ "viewport": 1 }));
    assert_eq!(nothing.unwrap_err().code, ErrorCode::Refused);
}

struct Nowhere;

impl FramePresenter for Nowhere {
    fn present(&self, _: &[u8], _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }

    fn stop(&self) {}
}

/// As the page does it: it opens a viewport, clicks on a mesh and closes it
#[test]
fn a_page_clicks_on_a_mesh() {
    const SIZE: [u32; 2] = [200, 200];
    let Some(gpu) = gpu() else { return };
    let (world, model) = with_card(&gpu);
    // Or a bone could be in front
    world.set(|settings| {
        (settings.ModelEditor_DisplayNodes, settings.ModelEditor_DisplayDummies) = (false, false);
    });
    let id: ViewportId = world.task("model/viewport/open", json!({ "view": 0 })).unwrap();
    let viewport = world.host.shared.get::<Viewports>().get(id).unwrap();
    let connection = viewport.connect(Arc::new(Nowhere));
    let request = |events| FrameRequest { size: SIZE, pictures: 100_000, events, ..Default::default() };
    assert!(connection.request(request(Vec::new())));
    let scenes = world.read(|project| ModelScenes::of(project).unwrap());
    let open = scenes.open_viewport(id).unwrap();
    until("the model is loaded", || open.shown.lock().meshes.is_some());

    let mesh = world.objects(model, ObjectKind::Mesh)[1];
    let click = || {
        let settings = world.host.shared.get::<Settings>();
        let place = on_the_hand(&world, model, 0.1);
        let (at, _) = open.handle.camera().view(&settings.viewport).world_to_screen(place);
        let (button, at, modifiers) = (0, [at.x, at.y], Modifiers { ctrl: false, shift: false, alt: false });
        let events = vec![InputEvent::Down { button, at, modifiers }, InputEvent::Up { button, at, modifiers }];
        assert!(connection.request(request(events)));
        std::thread::sleep(Duration::from_millis(50));
        world.view(0, |view| view.selection().to_vec())
    };
    until("the click selects the mesh", || click() == [mesh]);

    let state = json!({ "meshes": false, "collision": true });
    world.call::<()>("model/viewport/show", json!({ "viewport": id, "shown": state })).unwrap();
    let now: serde_json::Value = world.call("model/viewport/state", json!({ "viewport": id })).unwrap();
    assert_eq!(now, state);
    until("nothing is left to click on", || {
        // Or the click is on its handles
        world.edit(|project| ModelViews::select(project, 0, &[], SelectMode::Replace));
        (0..3).all(|_| click().is_empty())
    });

    drop((connection, viewport));
    world.task::<()>("model/viewport/close", json!({ "viewport": id })).unwrap();
    until("it is closed", || !open.handle.is_open());
    assert!(scenes.open_viewport(id).is_err());
}

#[test]
fn bindings_are_current() {
    sb_contract::assert_bindings("ed-model/scene", register);
}
