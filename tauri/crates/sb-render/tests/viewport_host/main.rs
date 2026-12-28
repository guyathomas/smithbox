//! A viewport with an editor that has three boxes: what the user does there, step by step, and one that is opened as the program does it.

mod capture;
mod panels;

#[path = "../common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{gpu, TestGpu};
use parking_lot::Mutex;
use sb_contract::{Host, ProjectType, Registry, Shared};
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_render::capture::Readiness;
use sb_render::debug_primitives::{Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use sb_render::gpu_core::read_texture;
use sb_render::presenter::protocol::{InputEvent, Modifiers};
use sb_render::presenter::{Change, FramePresenter, Scene, Viewports, TARGET_FORMAT};
use sb_render::scene_core::{SceneSizes, SelectableId};
use sb_render::scene_pipeline::{MapLighting, PickFrom};
use sb_render::textures::TableSizes;
use sb_render::viewport_host::*;
use sb_settings::{GizmosMode, Settings};
use sb_viewport::{Drag, GizmoTarget, GridEditor, ObjectKind, SelectMode, Transform, ViewMode};

const SIZE: [u32; 2] = [200, 200];
const NONE: Modifiers = Modifiers { ctrl: false, shift: false, alt: false };

/// What happened to the editor
#[derive(Default)]
struct Log {
    advances: usize,
    shot: Option<Vector3>,
    shot_size: [i32; 2],
    selected: Vec<(SelectMode, Vec<u32>)>,
    drags: Vec<(u32, Transform, bool)>,
    seen_by_tool: Vec<Option<Vector3>>,
    camera: Option<Vector3>,
}

/// Boxes at -3, 0 and 3 on x, with the ids 10, 20 and 30
struct Boxes {
    log: Arc<Mutex<Log>>,
    boxes: Vec<PrimitiveProxy>,
    options: Options,
    lighting: MapLighting,
}

#[derive(Clone, Copy, Default)]
struct Options {
    adapts: bool,
    refuses: bool,
    holds_camera: bool,
    has_target: bool,
    tool: bool,
    walks: bool,
    selection: Option<Transform>,
}

impl ViewportOwner for Boxes {
    type Target = u32;

    fn surroundings(&self, _eye: Vector3, _settings: &sb_settings::ViewportSettings) -> Surroundings<'_> {
        Surroundings { lighting: self.options.adapts.then_some(&self.lighting), ..Default::default() }
    }

    fn advance_capture(
        &mut self,
        _: Instant,
        camera: &mut sb_viewport::ViewportCamera,
        _: &sb_settings::ViewportSettings,
    ) -> Change {
        let mut log = self.log.lock();
        log.advances += 1;
        log.shot_size = [camera.rect.width, camera.rect.height];
        if let Some(shot) = log.shot {
            camera.transform.position = shot;
        }
        Change::None
    }

    fn refuses_edits(&self) -> bool {
        self.options.refuses
    }

    fn holds_camera(&self) -> bool {
        self.options.holds_camera
    }

    fn walk(&mut self, walk: &mut Walk) -> bool {
        if self.options.walks {
            walk.camera.transform.position.y += walk.input.dt;
            self.log.lock().camera = Some(walk.camera.transform.position);
        }
        self.options.walks
    }

    fn target(&mut self, _: &sb_settings::ViewportSettings) -> Option<GizmoTarget<u32>> {
        let place = self.boxes[1].look().world.translation();
        let place = Transform::new(place, Quaternion::IDENTITY, Vector3::ONE);
        self.options.has_target.then_some(GizmoTarget { what: 20, place, can_be_scaled: false })
    }

    fn selection(&mut self, _: &sb_settings::ViewportSettings) -> Option<Transform> {
        self.options.selection
    }

    fn drag(&mut self, drag: &Drag<u32>) {
        self.log.lock().drags.push((drag.what, drag.to, drag.is_over));
        self.boxes[1].change(|look| look.world = Matrix4x4::from_translation(drag.to.position));
    }

    fn use_tools(&mut self, tools: &mut ToolFrame) -> bool {
        let clicks = self.options.tool && tools.can_pick && tools.input.is_mouse_released(CLICK);
        if clicks {
            let hit = tools.eye.look(tools.input.pointer, PickFrom::All);
            self.log.lock().seen_by_tool.push(hit.and_then(|hit| hit.point));
        }
        clicks
    }

    fn object(&self, SelectableId(id): SelectableId) -> Option<(u32, ObjectKind)> {
        // The last one is hidden in its list
        (id < 3).then_some((id as u32 * 10, ObjectKind::Asset))
    }

    fn select(&mut self, mode: SelectMode, found: &[u32]) {
        self.log.lock().selected.push((mode, found.to_vec()));
    }
}

const CLICK: sb_settings::MousebindId = sb_settings::MousebindId::Viewport_Picking_Action;

fn host() -> Arc<Host> {
    let shared = Shared::default();
    shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Bg_Color = sb_settings::Vector3::new(0.0, 0.0, 0.0);
    });
    let mut registry = Registry::default();
    sb_render::register(&mut registry);
    Host::new(shared, registry)
}

fn card(gpu: &TestGpu) -> Arc<Card> {
    let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 18, bones: 1 << 10, textures };
    Card::new(gpu, sizes).unwrap()
}

// Removal from the registry precedes the draw and send threads' shutdown. Keep TestGpu's exclusive access until
// both have finished, including when this is the last test in the process.
fn join_close(closer: std::thread::JoinHandle<()>) {
    let end = Instant::now() + Duration::from_secs(60);
    while !closer.is_finished() {
        assert!(Instant::now() < end, "the viewport workers did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    closer.join().unwrap();
}

fn boxes(stage: &Stage, options: Options) -> (Boxes, Arc<Mutex<Log>>) {
    let half = Vector3::splat(0.5);
    let shape = Shape::solid_box(-half, half);
    let primitive = Primitive::new(&stage.card.resources, &shape).unwrap();
    let boxes = (0..3u64).map(|number| {
        let world = Matrix4x4::from_translation(Vector3::new(number as f32 * 3.0 - 3.0, 0.0, 0.0));
        let look = PrimitiveLook { world, selects: Some(SelectableId(number + 1)), ..Default::default() };
        PrimitiveProxy::new(&stage.scene, &primitive, look)
    });
    let log = Arc::<Mutex<Log>>::default();
    let mut lighting = MapLighting { auto_exposure: true, middle_gray: -1., ..Default::default() };
    let adapt = &mut lighting.post_effects.auto_exposure;
    (adapt.adaption_min, adapt.adaption_max) = (-9., 9.);
    (Boxes { log: log.clone(), boxes: boxes.collect(), options, lighting }, log)
}

/// Without a page: the test does what the presenter does
struct Bench<'a> {
    gpu: &'a TestGpu,
    host: Arc<Host>,
    stage: Stage,
    log: Arc<Mutex<Log>>,
    view: ViewportHost<Boxes>,
}

impl<'a> Bench<'a> {
    fn new(gpu: &'a TestGpu, options: Options) -> Self {
        Self::with(gpu, options, None)
    }

    fn with(gpu: &'a TestGpu, options: Options, grids: Option<GridEditor>) -> Self {
        let host = host();
        let what = ViewportOptions { editor: "map", game: ProjectType::ER, grids, lights: Default::default() };
        let (stage, queue) = Stage::new(&host, &card(gpu), what);
        let (owner, log) = boxes(&stage, options);
        let mut view = ViewportHost::new(&stage, queue, owner).unwrap();
        // 10 away from the boxes, which it looks at
        stage.viewport.move_camera(|order| order.camera.transform.position = Vector3::new(0.0, 0.0, -10.0));
        view.input(SIZE, &[]);
        let mut bench = Self { gpu, host, stage, log, view };
        // A visible box can precede the hidden handles' pipeline callbacks. Drain
        // those changes before counting redraws, then draw the settled scene.
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let ready = matches!(bench.view.capture_ready(None), Readiness::Ready);
            let picture = bench.settle();
            let places = [-3.0, 0.0, 3.0].map(|x| bench.at(X * x));
            if ready && places.iter().all(|at| pixel(&picture, *at) != [0; 3]) {
                return bench;
            }
            assert!(Instant::now() < end, "the initial scene never became ready");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn act(&mut self, events: &[InputEvent]) -> Change {
        self.view.input(SIZE, events);
        self.view.advance()
    }

    /// Draws until nothing changes any more
    fn settle(&mut self) -> Vec<u8> {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let picture = self.draw(SIZE);
            if self.act(&[]) == Change::None {
                return picture;
            }
            assert!(Instant::now() < end, "it never comes to rest");
        }
    }

    fn draw(&mut self, size: [u32; 2]) -> Vec<u8> {
        let target = self.gpu.target(size[0], size[1], TARGET_FORMAT);
        let mut encoder = self.gpu.encoder();
        self.view.draw(&mut encoder, &target.create_view(&Default::default()), size);
        self.gpu.submit(encoder);
        read_texture(self.gpu, &target).unwrap().bytes
    }

    /// Where a place of the world is on the canvas
    fn at(&self, place: Vector3) -> [f32; 2] {
        let settings = self.host.shared.get::<Settings>();
        let (at, _) = self.view.camera().view(&settings.viewport).world_to_screen(place);
        [at.x, at.y]
    }

    fn click(&mut self, at: [f32; 2], modifiers: Modifiers) {
        self.act(&[down(at, modifiers), up(at, modifiers)]);
    }

    fn take_selected(&self) -> Vec<(SelectMode, Vec<u32>)> {
        std::mem::take(&mut self.log.lock().selected)
    }
}

fn down(at: [f32; 2], modifiers: Modifiers) -> InputEvent {
    InputEvent::Down { button: 0, at, modifiers }
}

fn up(at: [f32; 2], modifiers: Modifiers) -> InputEvent {
    InputEvent::Up { button: 0, at, modifiers }
}

fn to(at: [f32; 2], modifiers: Modifiers) -> InputEvent {
    InputEvent::Move { at, by: [0.0, 0.0], modifiers }
}

fn key(code: &str) -> InputEvent {
    InputEvent::KeyDown { code: code.to_owned(), modifiers: NONE }
}

fn pixel(picture: &[u8], at: [f32; 2]) -> [u8; 3] {
    let start = ((at[1] as u32 * SIZE[0] + at[0] as u32) * 4) as usize;
    [0, 1, 2].map(|channel| picture[start + channel])
}

const X: Vector3 = Vector3::UNIT_X;

#[test]
fn clicks_select_what_is_there() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::new(&gpu, Options::default());
    let picture = bench.settle();
    let middle = bench.at(Vector3::ZERO);
    let left = bench.at(X * -3.0);
    assert_ne!(pixel(&picture, middle), [0; 3], "the box is drawn");
    assert_eq!(pixel(&picture, [middle[0], 5.0]), [0; 3], "beside it is only the background");
    assert!(bench.take_selected().is_empty());

    // Both button events in one batch
    bench.click(middle, NONE);
    bench.click(left, Modifiers { shift: true, ..NONE });
    bench.click(left, Modifiers { ctrl: true, ..NONE });
    bench.click([middle[0], 5.0], NONE);
    bench.click(bench.at(X * 3.0), NONE);
    let expected = [
        (SelectMode::Replace, vec![20]),
        (SelectMode::Add, vec![10]),
        (SelectMode::Toggle, vec![10]),
        (SelectMode::Replace, vec![]),
        (SelectMode::Replace, vec![]),
    ];
    assert_eq!(bench.take_selected(), expected);

    // Without the keyboard, and after the button was let go because it was lost
    bench.act(&[down(middle, NONE)]);
    bench.act(&[InputEvent::Blur]);
    bench.act(&[to(middle, NONE)]);
    assert!(bench.take_selected().is_empty());

    // What is removed can't be clicked any more, also before the next picture
    let mut bench = Bench::new(&gpu, Options::default());
    bench.stage.changes.send(|scene, _| {
        let all: Vec<_> = scene.iter(sb_render::scene_core::RenderSet::Scene).map(|(id, _)| id).collect();
        all.into_iter().for_each(|id| _ = scene.remove(id));
    });
    bench.click(middle, NONE);
    assert_eq!(bench.take_selected(), [(SelectMode::Replace, vec![])]);
}

#[test]
fn pictures_go_on_until_the_exposure_stands_still() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::new(&gpu, Options { adapts: true, ..Default::default() });
    let set = |bench: &mut Bench, mode: i32, light: f32| {
        bench.host.shared.update(|settings: &mut Settings| {
            let cfg = &mut settings.viewport;
            cfg.Viewport_Render_Mode = mode;
            cfg.Viewport_Map_Lighting_Background = false;
            cfg.Viewport_Bg_Color = sb_settings::Vector3::new(light, light, light);
            // Only the meter should request more pictures.
            cfg.Viewport_Enable_Material_Animation = false;
            cfg.Viewport_Post_Taa = false;
        });
        assert_eq!(bench.act(&[]), Change::Still);
        bench.draw(SIZE);
    };
    assert_eq!(bench.stage.viewport.exposure(), None);
    set(&mut bench, 1, 0.2);
    let effects = bench.stage.viewport.drawn().effects;
    assert_eq!(effects, ["SSAO", "SSR", "Auto Exposure", "Light Shafts", "Bloom", "FXAA"]);
    let before = bench.stage.viewport.exposure().unwrap();
    assert_eq!(before.ev, before.target_ev);
    assert_eq!(bench.act(&[]), Change::None);

    set(&mut bench, 1, 1.0);
    let mut reading = bench.stage.viewport.exposure().unwrap();
    // The meter caps elapsed time at 0.5 s. At 25% per 1/30 s even the slowest
    // frame leaves at least 0.75^15 of the gap, well above the live EV tolerance.
    assert!(reading.ev < before.ev && reading.ev - reading.target_ev > 0.005, "{before:?} -> {reading:?}");
    let end = Instant::now() + Duration::from_secs(60);
    while reading.ev - reading.target_ev > 0.005 {
        assert_eq!(bench.act(&[]), Change::Moving, "{reading:?}");
        bench.draw(SIZE);
        let previous = reading;
        reading = bench.stage.viewport.exposure().unwrap();
        assert!(reading.ev <= previous.ev, "{previous:?} -> {reading:?}");
        assert!(Instant::now() < end, "exposure never settled: {reading:?}");
    }
    assert!(reading.target_ev < before.target_ev - 1.0, "{before:?} -> {reading:?}");
    assert!((reading.ev - reading.target_ev).abs() < 0.006, "{reading:?}");
    assert_eq!(bench.act(&[]), Change::None);

    set(&mut bench, 0, 1.0);
    assert_eq!(bench.stage.viewport.exposure(), None);
    assert!(bench.stage.viewport.drawn().effects.is_empty());
    assert_eq!(bench.act(&[]), Change::None);
}

#[test]
fn temporal_refinement_finishes_when_the_camera_is_still() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::new(&gpu, Options::default());
    bench.host.shared.update(|settings: &mut Settings| {
        let cfg = &mut settings.viewport;
        cfg.Viewport_Render_Mode = 1;
        cfg.Viewport_Enable_Material_Animation = false;
        cfg.Viewport_Post_Effects = true;
        cfg.Viewport_Post_Taa = true;
        cfg.Viewport_Post_Ssr = false;
        cfg.Viewport_Post_Ssao = false;
    });
    for _ in 0..8 {
        assert_eq!(bench.act(&[]), Change::Still);
        bench.draw(SIZE);
    }
    assert_eq!(bench.act(&[]), Change::None);
    bench.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Post_Taa = false;
    });
    assert_eq!(bench.act(&[]), Change::Still);
    bench.draw(SIZE);
    assert_eq!(bench.act(&[]), Change::None);
}

#[test]
fn nothing_is_drawn_while_nothing_changes() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::new(&gpu, Options::default());
    assert_eq!(bench.act(&[to([50.0, 50.0], NONE)]), Change::None);
    // The settings, as when another window changes them
    bench.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Bg_Color = sb_settings::Vector3::new(1.0, 0.0, 0.0);
    });
    assert_eq!(bench.act(&[]), Change::Still);
    assert_eq!(pixel(&bench.settle(), [2.0, 2.0]), [255, 0, 0]);

    // The camera turns with the right button and goes with the keys
    let place = bench.view.camera().transform.position;
    let at = [100.0, 100.0];
    assert_eq!(bench.act(&[InputEvent::Down { button: 2, at, modifiers: NONE }, key("KeyW")]), Change::Moving);
    bench.draw(SIZE);
    assert_eq!(bench.act(&[]), Change::Moving);
    assert!(bench.view.camera().transform.position.z > place.z);
    assert_eq!(bench.stage.viewport.camera(), *bench.view.camera());
    bench.act(&[InputEvent::Blur]);
    bench.settle();

    // While it loads there is only the background
    let load = bench.stage.changes.start_load();
    bench.stage.changes.send_later(|_, _| {});
    assert_ne!(bench.act(&[]), Change::None);
    let picture = bench.draw(SIZE);
    assert!(picture.as_chunks().0.iter().all(|pixel| *pixel == [255u8, 0, 0, 255]));
    drop(load);
    assert_ne!(bench.act(&[]), Change::None);
    let picture = bench.draw(SIZE);
    assert!(picture.as_chunks().0.iter().any(|pixel| *pixel != [255u8, 0, 0, 255]));
}

#[test]
fn a_box_selects_and_is_drawn() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::new(&gpu, Options::default());
    let [x, y] = bench.at(X * -3.0);
    let alt = Modifiers { alt: true, ..NONE };
    let (from, end) = ([x - 25.0, y - 25.0], [bench.at(Vector3::ZERO)[0], y + 25.0]);
    bench.act(&[down(from, alt)]);
    assert_eq!(bench.act(&[to(end, alt)]), Change::Moving);
    let picture = bench.draw(SIZE);
    // The colours of `BoxSelection`: the line, and the fill over black
    let near = |found: [u8; 3], wanted: [u8; 3]| {
        assert!(found.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 2), "{found:?}, not {wanted:?}");
    };
    near(pixel(&picture, [from[0] + 5.0, from[1] + 5.0]), [0, 19, 38]);
    let line = pixel(&picture, [from[0].round() - 1.0, y]);
    assert!(line[0] > 60 && line[2] > 120, "{line:?}");
    assert_eq!(pixel(&picture, [from[0] - 5.0, y]), [0; 3]);

    // Alt is let go first, so the box replaces the selection
    bench.act(&[to(end, NONE), up(end, NONE)]);
    assert_eq!(bench.take_selected(), [(SelectMode::Replace, vec![10, 20])]);
    let picture = bench.settle();
    assert_eq!(pixel(&picture, [from[0] + 5.0, from[1] + 5.0]), [0; 3]);
}

#[test]
fn handles_drag_and_grids_go_first() {
    let Some(gpu) = gpu() else { return };
    let options = Options { has_target: true, ..Default::default() };
    let mut bench = Bench::with(&gpu, options, Some(GridEditor::Map));
    // The arrow along x begins at the box and is a part of the distance long
    let mut start = bench.at(X * 0.9);
    start[1] = bench.at(Vector3::ZERO)[1];
    let end = [start[0] + 20.0, start[1]];
    bench.act(&[down(start, NONE)]);
    bench.act(&[to(end, NONE)]);
    bench.act(&[up(end, NONE)]);
    let drags = std::mem::take(&mut bench.log.lock().drags);
    let (what, last, is_over) = *drags.last().expect("the arrow is under the pointer");
    assert!(what == 20 && is_over && last.position.x > 0.3, "{last:?}");
    assert!(last.position.y.abs() < 1e-4 && last.position.z.abs() < 1e-4);
    assert_eq!(drags.iter().filter(|(.., is_over)| *is_over).count(), 1);
    // The button was let go on something, which isn't selected by it
    assert!(bench.take_selected().is_empty());

    // Now the first grid has the handles, and the box stays
    let grid = |host: &Host| GridEditor::Map.grids(&host.shared.get::<Settings>()).Primary.clone();
    let mut tools = GridTools::default();
    bench.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Gizmo_Mode = GizmosMode::Translate;
        tools.of_mut(GridEditor::Map).toggle_moving(GridEditor::Map.grids_mut(settings));
    });
    bench.host.shared.update(|all: &mut GridTools| *all = tools);
    let before = grid(&bench.host);
    bench.settle();
    bench.act(&[down(start, NONE)]);
    bench.act(&[to(end, NONE)]);
    bench.act(&[up(end, NONE)]);
    assert!(bench.log.lock().drags.is_empty());
    assert_ne!(grid(&bench.host), before);
}

#[test]
fn the_editor_can_take_the_mouse_and_the_camera() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::new(&gpu, Options { tool: true, ..Default::default() });
    let middle = bench.at(Vector3::ZERO);
    bench.click(middle, NONE);
    assert!(bench.take_selected().is_empty());
    let point = bench.log.lock().seen_by_tool[0].expect("the box is there");
    assert!((point - Vector3::new(0.0, 0.0, -0.5)).length() < 0.05, "{point:?}");

    let turn = [InputEvent::Down { button: 2, at: middle, modifiers: NONE }, key("KeyW")];
    for options in
        [Options { refuses: true, ..Default::default() }, Options { holds_camera: true, ..Default::default() }]
    {
        let mut bench = Bench::new(&gpu, options);
        let place = bench.view.camera().transform;
        bench.act(&turn);
        assert_eq!(bench.view.camera().transform, place);
        bench.act(&[InputEvent::Blur]);
        bench.click(middle, NONE);
        assert_eq!(bench.take_selected().len(), usize::from(options.holds_camera));
    }

    // Walking takes all of it, so the camera goes up instead of forward. It never comes to rest
    let host = host();
    let what = ViewportOptions { editor: "map", game: ProjectType::ER, grids: None, lights: Default::default() };
    let (stage, queue) = Stage::new(&host, &card(&gpu), what);
    let (owner, log) = boxes(&stage, Options { walks: true, ..Default::default() });
    let mut view = ViewportHost::new(&stage, queue, owner).unwrap();
    view.input(SIZE, &turn);
    assert_eq!(view.advance(), Change::Moving);
    let place = log.lock().camera.unwrap();
    assert!(place.y > 0.0 && place.z == 0.0);
}

#[test]
fn the_picture_can_be_smaller_than_the_canvas() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::new(&gpu, Options::default());
    let full = bench.draw(SIZE);
    let half = bench.draw([100, 100]);
    let at = bench.at(X * -3.0);
    let start = ((at[1] as usize / 2) * 100 + at[0] as usize / 2) * 4;
    assert!((0..3).all(|channel| half[start + channel].abs_diff(pixel(&full, at)[channel]) <= 3));
}

/// Counts what a page would get
struct Pictures(Mutex<u32>, parking_lot::Condvar);

impl FramePresenter for Pictures {
    fn present(&self, _: &[u8], _: &[u8]) -> std::io::Result<()> {
        *self.0.lock() += 1;
        self.1.notify_all();
        Ok(())
    }

    fn stop(&self) {}
}

#[test]
fn it_opens_and_draws_when_something_changes() {
    let Some(gpu) = gpu() else { return };
    let host = host();
    let graphics = host.shared.get::<Graphics>();
    graphics.set(&host.shared, card(&gpu));
    let what = ViewportOptions {
        editor: "map",
        game: ProjectType::ER,
        grids: Some(GridEditor::Map),
        lights: Default::default(),
    };
    let (id, stage) = open(&host, what, |stage| boxes(stage, Options::default()).0).unwrap();
    assert!(stage.viewport.id() == Some(id) && stage.viewport.is_open());
    assert!(host.shared.get::<ViewportHandles>().get(id).is_some());

    let pictures = Arc::new(Pictures(Mutex::default(), Default::default()));
    let viewport = host.shared.get::<Viewports>().get(id).unwrap();
    let connection = viewport.connect(pictures.clone());
    let request = sb_render::presenter::protocol::FrameRequest { size: SIZE, pictures: 100_000, ..Default::default() };
    assert!(connection.request(request));
    let wait = |more_than: u32| {
        let mut count = pictures.0.lock();
        let end = Instant::now() + Duration::from_secs(60);
        while *count <= more_than {
            assert!(!pictures.1.wait_until(&mut count, end).timed_out(), "no picture came");
        }
        *count
    };
    let rest = || loop {
        let before = *pictures.0.lock();
        std::thread::sleep(Duration::from_millis(600));
        if before > 0 && *pictures.0.lock() == before {
            return before;
        }
    };
    wait(0);
    let before = rest();
    stage.viewport.move_camera(|order| {
        let mode = ViewMode::Orthographic;
        order.camera.set_view_mode(mode, order.settings);
    });
    wait(before);
    let before = rest();
    assert_eq!(stage.viewport.camera().view_mode, ViewMode::Orthographic);
    // The event of the settings reaches it, also when the setting itself is told by nobody else
    host.shared.update(|settings: &mut Settings| settings.viewport.Viewport_Camera_FOV += 5.0);
    host.emit(sb_contract::Event::SettingsChanged(sb_contract::event::SettingsChanged { keys: Vec::new() }));
    wait(before);

    drop(viewport);
    let closer = close(&host, id);
    let end = Instant::now() + Duration::from_secs(60);
    while stage.viewport.is_open() {
        assert!(Instant::now() < end, "it stays open");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.shared.get::<ViewportHandles>().get(id).is_none());
    join_close(closer);
    assert_eq!(Arc::strong_count(&pictures), 1, "the presenter is still in use");
}

#[test]
fn gpu_diagnostics_follow_live_preferences_and_allow_shutdown() {
    let Some(gpu) = gpu() else { return };
    let host = host();
    let graphics = host.shared.get::<Graphics>();
    let change = |enabled| {
        host.shared.update(|settings: &mut Settings| settings.viewport.Viewport_GPU_Wait_After_Submit = enabled);
        host.emit(sb_contract::Event::SettingsChanged(sb_contract::event::SettingsChanged {
            keys: vec!["Viewport_GPU_Wait_After_Submit".to_owned()],
        }));
    };
    change(true);
    let installed = card(&gpu);
    graphics.set(&host.shared, installed.clone());
    assert!(gpu.wait_after_submit());
    let what = ViewportOptions { editor: "map", game: ProjectType::ER, grids: None, lights: Default::default() };
    let (id, stage) = open(&host, what, |stage| boxes(stage, Options::default()).0).unwrap();
    for enabled in [false, true] {
        change(enabled);
        let end = Instant::now() + Duration::from_secs(5);
        while gpu.wait_after_submit() != enabled {
            assert!(Instant::now() < end, "the diagnostic switch did not follow the preference");
            std::thread::yield_now();
        }
        assert!(Arc::ptr_eq(&stage.card, &installed));
    }

    let pictures = Arc::new(Pictures(Mutex::default(), Default::default()));
    let viewport = host.shared.get::<Viewports>().get(id).unwrap();
    let connection = viewport.connect(pictures.clone());
    assert!(connection.request(sb_render::presenter::protocol::FrameRequest {
        size: SIZE,
        pictures: 2,
        ..Default::default()
    }));
    let end = Instant::now() + Duration::from_secs(60);
    let mut count = pictures.0.lock();
    while *count == 0 {
        assert!(!pictures.1.wait_until(&mut count, end).timed_out(), "no picture came");
    }
    drop(count);
    drop(viewport);
    let closer = close(&host, id);
    while stage.viewport.is_open() {
        assert!(Instant::now() < end, "the viewport did not close");
        std::thread::sleep(Duration::from_millis(5));
    }
    join_close(closer);
}

#[test]
fn a_lost_card_ends_the_viewport_and_another_is_opened() {
    let Some(gpu) = gpu() else { return };
    gpu.take_errors();
    let host = host();
    let graphics = host.shared.get::<Graphics>();
    let first = card(&gpu);
    graphics.set(&host.shared, first.clone());
    assert!(Arc::ptr_eq(&graphics.card(&host.shared).unwrap(), &first));
    let what = ViewportOptions { editor: "map", game: ProjectType::ER, grids: None, lights: Default::default() };
    let (id, stage) = open(&host, what, |stage| boxes(stage, Options::default()).0).unwrap();
    let viewport = host.shared.get::<Viewports>().get(id).unwrap();
    let connection = viewport.connect(Arc::new(Pictures(Mutex::default(), Default::default())));
    gpu.device.destroy();
    connection.request(sb_render::presenter::protocol::FrameRequest {
        size: SIZE,
        pictures: 100,
        ..Default::default()
    });
    let end = Instant::now() + Duration::from_secs(60);
    while stage.viewport.is_open() {
        assert!(Instant::now() < end, "it stays open");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(viewport);
    join_close(close(&host, id));
    let second = graphics.card(&host.shared).unwrap();
    assert!(!Arc::ptr_eq(&second, &first) && second.gpu.lost().is_none());
}
