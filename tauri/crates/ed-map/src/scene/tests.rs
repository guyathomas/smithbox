//! With a graphics card. The map has a map piece, two objects, an enemy without a model, two collision parts and a region.

use std::fs;
use std::path::Path;
use std::sync::{Mutex as StdMutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::prelude::{Engine, BASE64_STANDARD};
use sb_assets::flver::flver2::*;
use sb_assets::flver::*;
use sb_containers::binder::{Bnd4, FileFlags};
use sb_containers::{BinderFile, Bxf4};
use sb_contract::list::SelectMode;
use sb_contract::{Description, DocId, ProjectType};
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::fvb::{Fvb, Volume};
use sb_mapfiles::{Edge, Grass};
use sb_maps::read::MapFile;
use sb_render::debug_primitives::PrimitiveLook;
use sb_render::fog::FogBoxLook;
use sb_render::gpu_core::{Gpu, GpuError, GpuOptions};
use sb_render::mesh_proxies::MeshLook;
use sb_render::presenter::protocol::{FrameRequest, InputEvent, Modifiers};
use sb_render::presenter::{FramePresenter, Viewports};
use sb_render::scene_core::{ChangeQueue, RenderScene, SceneSizes, SelectableId};
use sb_render::textures::TableSizes;
use sb_render::viewport_host::{Card, Stage, ViewportOwner};
use sb_settings::{GizmosMode, MapEditorSettings, RenderFilter, ViewportSettings};
use sb_viewport::{Drag, ObjectKind, Transform, ViewportCamera, ViewportRect};
use serde_json::json;

use super::dress::DressFiles;
use super::owner::filters;
use super::picture::Picture;
use super::*;
use crate::common::{add, msb, World};
use crate::companion_banks::{replace_companions, Companion, CompanionFiles};
use crate::dressing::edges::edge_markers;
use crate::havok_banks::{read_files, replace_files, NewContent};
use crate::session::{self, history, load_map, FileKind, LoadOptions, MapSession, MapViews};

mod light;

const MAP: &str = "m10_00_00_00";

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

/// A triangle from (0, 0, 0) to (2, 2, 0)
fn triangle() -> Flver2 {
    let member = |r#type, semantic| LayoutMember { r#type, semantic, ..LayoutMember::default() };
    let layout =
        vec![member(LayoutType::Float3, LayoutSemantic::Position), member(LayoutType::UByte4, LayoutSemantic::Normal)];
    let vertex =
        |x: f32, y: f32| Vertex { position: Vector3::new(x, y, 0.0), normal: Vector3::UNIT_Z, ..Vertex::default() };
    Flver2 {
        header: Header { version: 0x2001A, ..Header::default() },
        materials: vec![Material { name: "Stone".into(), mtd: "N:\\Stone.mtd".into(), ..Material::default() }],
        nodes: vec![Node { name: "Root".into(), scale: Vector3::ONE, ..Node::default() }],
        meshes: vec![Mesh {
            face_sets: vec![FaceSet { indices: vec![0, 1, 2], ..FaceSet::default() }],
            vertex_buffers: vec![VertexBuffer::default()],
            vertices: vec![vertex(0.0, 0.0), vertex(2.0, 0.0), vertex(0.0, 2.0)],
            bounding_box: Some(BoundingBoxes::default()),
            ..Mesh::default()
        }],
        buffer_layouts: vec![BufferLayout(layout)],
        skeletons: Some(SkeletonSet::default()),
        ..Flver2::default()
    }
}

/// `more` has what else is in the binder.
fn model_file(folder: &str, name: &str, more: Option<(&str, Vec<u8>)>) -> Vec<u8> {
    let path = format!("N:\\NTC\\data\\Target\\INTERROOT_win64\\{folder}\\{name}\\{name}.flver");
    let file = BinderFile::new(FileFlags::FLAG1, 200, Some(path), triangle().to_bytes().unwrap());
    let more = more.map(|(end, bytes)| BinderFile::new(FileFlags::FLAG1, 400, Some(format!("{name}.{end}")), bytes));
    let files = [file].into_iter().chain(more).collect();
    Bnd4 { files, version: "07D7R6".to_owned(), ..Bnd4::default() }.to_bytes().unwrap()
}

fn shape(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-collision/tests/fixtures/shapes");
    fs::read(folder.join(name)).unwrap()
}

/// 000100 is in both layers, and 000300 only in the low one
fn collision_files() -> Vec<(String, Vec<u8>)> {
    let layer = |letter: char, names: &[&str]| {
        let file = |(id, name): (i32, &&str)| {
            let name = format!("{MAP}\\{letter}10_00_00_00_{name}.hkx.dcx");
            BinderFile::new(FileFlags::FLAG1, id, Some(name), shape("sdt.hkx"))
        };
        let files = (0..).zip(names).map(file).collect();
        let (header, data) = Bxf4 { files, ..Bxf4::default() }.write().unwrap();
        let path = format!("map/{MAP}/{letter}10_00_00_00.hkx");
        [(format!("{path}bhd"), header), (format!("{path}bdt"), data)]
    };
    [layer('l', &["000100", "000300"]), layer('h', &["000100"])].concat()
}

/// A square of ten metres
fn grass() -> Grass {
    let vertex = |x: f32, z: f32| {
        let grass_densities = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
        sb_mapfiles::grass::Vertex { position: Vector3::new(x, 0.0, z), grass_densities }
    };
    let face = |[a, b, c]: [i32; 3]| sb_mapfiles::grass::Face {
        vertex_index_a: a,
        vertex_index_b: b,
        vertex_index_c: c,
        normal: Vector3::UNIT_Y,
    };
    Grass {
        vertices: vec![vertex(0.0, 0.0), vertex(10.0, 0.0), vertex(0.0, 10.0), vertex(10.0, 10.0)],
        faces: vec![face([0, 1, 2]), face([2, 1, 3])],
        ..Grass::default()
    }
}

fn of_csharp(file: &str, field: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dressing").join(file);
    let values: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    BASE64_STANDARD.decode(values[field].as_str().unwrap()).unwrap()
}

fn edge() -> Vec<u8> {
    of_csharp("edges.json", "File")
}

/// The marks on the collision, and the edges of it
fn sekiro_files() -> Vec<(String, Vec<u8>)> {
    let pair = |kind: &str, files: Vec<(String, Vec<u8>)>| {
        let file = |(id, (name, bytes))| BinderFile::new(FileFlags::FLAG1, id, Some(name), bytes);
        let files = (0..).zip(files).map(file).collect();
        let (header, data) = Bxf4 { files, ..Bxf4::default() }.write().unwrap();
        let path = format!("map/{MAP}/{MAP}.{kind}");
        [(format!("{path}bhd"), header), (format!("{path}bdt"), data)]
    };
    let walls = vec![
        ("h000100.wall.dcx".to_owned(), of_csharp("walls.json", "Wall")),
        ("h000100.nojumpwall.dcx".to_owned(), of_csharp("walls.json", "NoJump")),
    ];
    [pair("wall", walls), pair("edge", vec![(format!("{MAP}_000100.edge.dcx"), edge())])].concat()
}

fn with_card(gpu: &TestGpu) -> (World, DocId) {
    let mut map = MapFile::new(ProjectType::SDT).unwrap();
    let at = |x: f32| ("Position", Vector3::new(x, 0.0, 0.0).into());
    for (kind, name, model, x) in [
        ("MapPiece", "m000100", "m000100", 10.0),
        ("Object", "o000100_0000", "o000100", 20.0),
        ("Object", "o000100_0001", "o000100", 30.0),
        ("Enemy", "c9999_0000", "c9999", 40.0),
        ("Collision", "h000100", "h000100", 0.0),
        ("Collision", "h000300", "h000300", 0.0),
    ] {
        let mut values = vec![("ModelName", Value::String(model.to_owned())), at(x)];
        if kind == "MapPiece" {
            values.push(("GrassConfigStruct.GrassTypeParamID2", Value::I32(7)));
        }
        add(map.parts_mut(), kind, name, values);
    }
    add(map.regions_mut(), "Other", "Place", vec![at(50.0)]);
    map.rebuild_models(MAP);
    let mut files = vec![
        msb(MAP, &map),
        (
            format!("map/{MAP}/{MAP}_000100.mapbnd.dcx"),
            model_file("map", &format!("{MAP}_000100"), Some(("grass", grass().to_bytes().unwrap()))),
        ),
        ("obj/o000100.objbnd.dcx".to_owned(), model_file("obj", "o000100", Some(("edge", edge())))),
    ];
    // Only grass uses it
    files.push(("obj/o000200.objbnd.dcx".to_owned(), model_file("obj", "o000200", None)));
    files.extend(collision_files());
    files.extend(sekiro_files());
    world_with(gpu, ProjectType::SDT, &files)
}

fn world_with(gpu: &TestGpu, game: ProjectType, files: &[(String, Vec<u8>)]) -> (World, DocId) {
    let world = world_of(gpu, game, files);
    let map = load(&world, MAP);
    (world, map)
}

fn world_of(gpu: &TestGpu, game: ProjectType, files: &[(String, Vec<u8>)]) -> World {
    let world = World::with(game, files, &[], |r| {
        ed_material::register(r);
        ed_preview::register(r);
        sb_render::register(r);
    });
    let extensions = world.host.shared.services::<dyn ProjectExtension>();
    let open = |project: &mut Project| extensions.iter().try_for_each(|other| other.opened(&world.host, project));
    world.host.edit_project(world.id, open).unwrap();
    let textures = TableSizes { textures: 64, cubes: 4, volumes: 16, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 21, bones: 1 << 12, textures };
    world.host.shared.get::<Graphics>().set(&world.host.shared, Card::new(&gpu.0, sizes).unwrap());
    world.host.shared.update(|settings: &mut Settings| {
        let settings = &mut settings.map_editor;
        settings.MapEditor_ModelLoad_Collisions = true;
        (settings.MapEditor_Display_Low_Collision, settings.MapEditor_Display_High_Collision) = (true, false);
    });
    world
}

fn load(world: &World, map: &str) -> DocId {
    let options = LoadOptions { select: true, at_once: true };
    world.host.edit_project(world.id, |project| load_map(project, 0, map, options)).unwrap();
    let tasks = world.host.shared.tasks();
    while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
        tasks.wait(task.id).unwrap();
    }
    read(world, |project| project.parts.get::<MapSession>().unwrap().find(map).unwrap().id())
}

fn read<R>(world: &World, read: impl FnOnce(&Project) -> R) -> R {
    world.host.read_project(world.id, |project| Ok(read(project))).unwrap()
}

fn edit<R>(world: &World, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
    world.host.edit_project(world.id, edit).unwrap()
}

fn object(world: &World, map: DocId, name: &str) -> u32 {
    read(world, |project| {
        let map = project.parts.get::<MapSession>().unwrap().map(map).unwrap();
        map.objects().iter().copied().find(|id| map.name_of(*id) == name).unwrap()
    })
}

fn selection(world: &World) -> Vec<u32> {
    read(world, |project| project.parts.get::<MapViews>().unwrap().get(0).unwrap().objects().to_vec())
}

#[track_caller]
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[track_caller]
fn close_to(a: Vector3, b: Vector3) {
    assert!(a.distance(b) < 1e-3, "{a:?} is not {b:?}");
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
    map: DocId,
    _gpu: TestGpu,
}

impl Bench {
    fn new() -> Option<Self> {
        let gpu = gpu()?;
        let (world, map) = with_card(&gpu);
        let mut bench = Self::of(gpu, world, map, ProjectType::SDT);
        bench.settle();
        Some(bench)
    }

    fn of(gpu: TestGpu, world: World, map: DocId, game: ProjectType) -> Self {
        let scenes = read(&world, |project| MapScenes::of(project).unwrap());
        let resources = scenes.resources(&TaskContext::detached(&world.host, Some(world.id))).unwrap();
        let options =
            ViewportOptions { editor: EDITOR, game, grids: Some(GridEditor::Map), lights: Default::default() };
        let (stage, queue) = Stage::new(&world.host, &resources.card, options);
        let open = Arc::new(Open {
            view: 0,
            handle: stage.viewport.clone(),
            is_stale: true.into(),
            has_new_light: false.into(),
            loaded: Mutex::default(),
            dressed: Default::default(),
            shown: Mutex::new(Shown::new(&stage)),
        });
        scenes.0.is_listening.get_or_init(|| world.host.subscribe(Arc::new(Listener(Arc::downgrade(&scenes.0)))));
        *scenes.0.resources.lock() = Some(resources.clone());
        scenes.0.open.lock().insert(ViewportId(1), open.clone());
        let owner = Owner::new(&stage, world.id, open.clone(), &resources);
        let camera = ViewportCamera::new(ViewportRect::new(0, 0, 200, 200), &ViewportSettings::default());
        let scene = RenderScene::new();
        Self { owner, open, queue, scene, stage, camera, world, map, _gpu: gpu }
    }

    fn advance(&mut self) {
        let settings = self.world.host.shared.get::<Settings>();
        self.owner.advance(Instant::now(), &mut self.camera, &settings.viewport);
        self.queue.run(&mut self.scene, &self.stage.card.resources);
    }

    /// Until everything that has a file is there
    fn settle(&mut self) {
        self.advance();
        let names = ["m000100", "o000100_0000", "o000100_0001", "h000100", "c9999_0000"];
        let objects = names.map(|name| self.object(name));
        until("the map is drawn", || {
            self.advance();
            objects.iter().all(|object| self.open.shown.lock().middle(*object).is_some())
        });
        self.advance();
    }

    fn object(&self, name: &str) -> u32 {
        object(&self.world, self.map, name)
    }

    fn select(&mut self, objects: &[u32]) {
        edit(&self.world, |project| session::select(project, 0, objects, SelectMode::Replace));
        self.advance();
    }

    fn middle(&self, object: u32) -> Vector3 {
        self.open.shown.lock().middle(object).unwrap()
    }

    fn look_at(&self, object: u32) -> Option<(usize, usize, bool)> {
        self.open.shown.lock().look_at(object)
    }

    fn drag(&mut self, by: Vector3, is_over: bool) {
        let settings = self.world.host.shared.get::<Settings>();
        let from = self.owner.target(&settings.viewport).unwrap().place;
        let to = Transform::new(from.position + by, from.rotation, from.scale);
        self.owner.drag(&Drag { what: (), mode: GizmosMode::Translate, from, to, is_over });
    }

    fn set(&mut self, change: impl FnOnce(&mut sb_settings::MapEditorSettings)) {
        self.world.host.shared.update(|settings: &mut Settings| change(&mut settings.map_editor));
        self.open.tell();
        self.advance();
    }
}

/// The middle of the box around the triangle
const MIDDLE: Vector3 = Vector3::new(1.0, 1.0, 0.0);

fn x(x: f32) -> Vector3 {
    Vector3::new(x, 0.0, 0.0)
}

#[test]
fn the_maps_of_the_view_are_drawn() {
    let Some(mut bench) = Bench::new() else { return };
    let [piece, first, second, enemy, collision, low, region] =
        ["m000100", "o000100_0000", "o000100_0001", "c9999_0000", "h000100", "h000300", "Place"]
            .map(|name| bench.object(name));
    for (object, at) in [(piece, 10.0), (first, 20.0), (second, 30.0)] {
        close_to(bench.middle(object), x(at) + MIDDLE);
        assert_eq!(bench.look_at(object), Some((1, 0, true)));
    }
    until("the enemy without a file has a marker", || {
        bench.advance();
        bench.look_at(enemy) == Some((1, 2, true))
    });
    assert_eq!(bench.look_at(region), Some((0, 2, true)));
    assert_eq!([collision, low].map(|object| bench.look_at(object).unwrap().0), [1, 1]);

    // Only what is seen can be clicked
    let object = |bench: &Bench, id: u32| bench.owner.object(SelectableId(u64::from(id)));
    assert_eq!(object(&bench, piece), Some((piece, ObjectKind::MapPiece)));
    assert_eq!(object(&bench, enemy), Some((enemy, ObjectKind::Enemy)));
    assert_eq!(object(&bench, region), Some((region, ObjectKind::Region)));
    assert_eq!(object(&bench, 1_000_000), None);
    bench
        .world
        .call("map/contents/set-visible", json!({ "view": 0, "object": piece, "sameType": false, "visible": false }))
        .unwrap();
    bench.advance();
    assert_eq!(object(&bench, piece), None);
    // A marker is hidden too
    assert_eq!(bench.open.shown.lock().seen_lines(region), 1);
    bench.see(region, false);
    assert_eq!(bench.open.shown.lock().seen_lines(region), 0);
    bench.see(region, true);
    assert_eq!(object(&bench, first), Some((first, ObjectKind::Asset)));

    bench.owner.select(sb_viewport::SelectMode::Replace, &[first]);
    bench.owner.select(sb_viewport::SelectMode::Add, &[region]);
    assert_eq!(selection(&bench.world), [first, region]);
    bench.owner.select(sb_viewport::SelectMode::Toggle, &[first]);
    assert_eq!(selection(&bench.world), [region]);

    // The other layer has no file for the second one, which is still there
    bench.set(|settings| settings.MapEditor_Display_High_Collision = true);
    assert_eq!([collision, low].map(|object| bench.look_at(object).unwrap().0), [2, 1]);

    // Another view has maps of its own
    let view = edit(&bench.world, MapViews::open);
    let other = |project: &Project| {
        Picture::read(project, view, &mut Picture::default(), &|_, _| Arc::default(), &DressFiles::default()).unwrap()
    };
    assert_eq!(read(&bench.world, other).maps.len(), 0);

    let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
    session::unload_all(&cx, 0, Some(session::UnsavedAnswer::Discard)).unwrap();
    bench.advance();
    assert_eq!(bench.look_at(first), None);
    assert!(bench.owner.target(&ViewportSettings::default()).is_none());
}

#[test]
fn a_selection_is_moved() {
    let Some(mut bench) = Bench::new() else { return };
    let [first, second, region] = ["o000100_0000", "o000100_0001", "Place"].map(|name| bench.object(name));
    bench.select(&[first, region]);
    let by = Vector3::new(1.0, -2.0, 3.0);
    let is_unsaved = |bench: &Bench| read(&bench.world, |project| project.documents().is_unsaved(bench.map));

    // Shown at once, and an edit when it is over
    bench.drag(by, false);
    close_to(bench.middle(first), x(20.0) + MIDDLE + by);
    assert!(!is_unsaved(&bench));
    bench.drag(by, true);
    assert!(is_unsaved(&bench));
    close_to(bench.middle(first), x(20.0) + MIDDLE + by);
    close_to(bench.middle(region), x(50.0) + by);
    close_to(bench.middle(second), x(30.0) + MIDDLE);
    // One step for both
    edit(&bench.world, |project| project.undo(history(0)));
    bench.advance();
    close_to(bench.middle(first), x(20.0) + MIDDLE);
    close_to(bench.middle(region), x(50.0));

    // What is changed elsewhere is seen too
    let path = "Position".parse().unwrap();
    edit(&bench.world, |project| {
        let mut map = project.parts.get_mut::<MapSession>()?.edit(bench.map)?;
        map.set(second, &path, x(-5.0).into()).map(drop)
    });
    bench.open.tell();
    bench.advance();
    close_to(bench.middle(second), x(-5.0) + MIDDLE);
}

#[test]
fn edited_collision_is_shown() {
    let Some(mut bench) = Bench::new() else { return };
    let collision = bench.object("h000100");
    let before = bench.open.shown.lock().bounds([collision]).unwrap();
    let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
    read_files(&cx, bench.map, FileKind::Collision, None).unwrap();
    bench.open.tell();
    bench.advance();
    assert_eq!(bench.open.shown.lock().bounds([collision]).unwrap(), before);

    let document = sb_havok::HavokDocument::read(&shape("sdt_new.hkx"), &sb_havok::profile::SDT, None).unwrap();
    edit(&bench.world, |project| {
        let new = NewContent { name: "l10_00_00_00_000100".into(), document: Some(Arc::new(document)) };
        let step = replace_files(project, bench.map, FileKind::Collision, vec![new], Description::new("Edit"))?;
        project.execute(history(0), Box::new(step.unwrap())).map(drop)
    });
    until("the new shape is there", || {
        bench.advance();
        bench.open.shown.lock().bounds([collision]).unwrap() != before
    });
    edit(&bench.world, |project| project.undo(history(0)));
    until("the old shape is there again", || {
        bench.advance();
        bench.open.shown.lock().bounds([collision]).unwrap() == before
    });
}

type Looks = (Vec<MeshLook>, [Vec<PrimitiveLook>; 2], Option<FogBoxLook>);

impl Bench {
    fn dress_of(&self, object: u32) -> Looks {
        self.open.shown.lock().dress_of(object).unwrap().looks()
    }

    fn counts(&self, object: u32) -> [usize; 3] {
        let (grass, [walls, edges], _) = self.dress_of(object);
        [grass.len(), walls.len(), edges.len()]
    }

    #[track_caller]
    fn until_it_wears(&mut self, object: u32, wanted: impl Fn([usize; 3]) -> bool) {
        until("the object shows it", || {
            self.advance();
            wanted(self.counts(object))
        });
    }

    fn see(&mut self, object: u32, visible: bool) {
        let args = json!({ "view": 0, "object": object, "sameType": false, "visible": visible });
        self.world.call("map/contents/set-visible", args).unwrap();
        self.open.tell();
        self.advance();
    }
}

#[test]
fn walls_and_ledges_are_shown() {
    let Some(mut bench) = Bench::new() else { return };
    let [piece, first, collision, low] =
        ["m000100", "o000100_0000", "h000100", "h000300"].map(|name| bench.object(name));
    assert_eq!(bench.counts(collision), [0, 0, 0]);
    bench.set(|settings| {
        (settings.MapEditor_BasicFilter_EdgePoint, settings.MapEditor_BasicFilter_Wall) = (true, true);
    });
    // Each marker is a frame and what is in it. All kinds of walls are in the file.
    let markers = 2 * edge_markers(&Edge::from_bytes(&edge()).unwrap(), None).len();
    bench.until_it_wears(collision, |[_, walls, edges]| walls == 4 && edges == markers);
    bench.until_it_wears(first, |[_, walls, edges]| walls == 0 && edges == markers);
    assert_eq!([piece, low].map(|object| bench.counts(object)), [[0; 3]; 2]);
    let (_, [walls, edges], fog) = bench.dress_of(first);
    assert!(walls.is_empty() && fog.is_none());
    assert!(edges.iter().all(|look| look.visible && look.world.translation() == x(20.0)));

    // They go where the object does
    bench.select(&[first]);
    bench.drag(x(3.0), false);
    assert!(bench.dress_of(first).1[1].iter().all(|look| look.world.translation() == x(23.0)));
    bench.see(first, false);
    assert!(bench.dress_of(first).1[1].iter().all(|look| !look.visible));
    bench.see(first, true);

    // Without cells there only are those where nobody can jump
    bench.set(|settings| settings.MapEditor_Wall_Display_Cells = false);
    bench.until_it_wears(collision, |[_, walls, _]| walls == 1);
    bench.set(|settings| settings.MapEditor_BasicFilter_Wall = false);
    assert_eq!(bench.counts(collision), [0, 0, markers]);

    // Edits are seen, and those of the collision the walls are on too
    bench.set(|settings| settings.MapEditor_BasicFilter_Wall = true);
    let (doc, files) = read(&bench.world, |project| {
        let files = project.parts.get::<CompanionFiles>().unwrap();
        let (doc, content) = files.find(bench.map, FileKind::Edge).unwrap();
        (doc, content.clone())
    });
    let Companion::Edges(mut files) = files else { panic!() };
    files.set(MAP, "h000100", None);
    edit(&bench.world, |project| {
        let step =
            replace_companions(project, bench.map, vec![(doc, Companion::Edges(files))], Description::new("Edit"))?;
        project.execute(history(0), Box::new(step.unwrap())).map(drop)
    });
    bench.until_it_wears(collision, |[_, walls, edges]| walls == 1 && edges == 0);
}

#[test]
fn grass_grows_on_a_map_piece() {
    let Some(mut bench) = Bench::new() else { return };
    let [piece, first] = ["m000100", "o000100_0000"].map(|name| bench.object(name));
    bench.set(|settings| settings.MapEditor_BasicFilter_Grass = true);
    assert_eq!(bench.counts(piece), [0; 3]);
    // The params can be loaded later
    let path = bench.world.folder.join("project/param/gameparam/gameparam.parambnd.dcx");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut row = crate::common::row(7, "Grass", &[("baseDensity", 1)]);
    row.values.push(("modelName", "o000200".to_owned()));
    fs::write(path, crate::common::regulation(ProjectType::SDT, &[("GrassTypeParam", vec![row])])).unwrap();
    let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
    bench.world.host.shared.editor("param").unwrap().clone().load(&cx).unwrap();
    bench.until_it_wears(piece, |[grass, ..]| grass == 1);
    assert_eq!(bench.counts(first), [0; 3]);
    let plants = |bench: &Bench| {
        let (grass, ..) = bench.dress_of(piece);
        assert_eq!((grass[0].world.translation(), grass[0].visible), (x(10.0), true));
        grass[0].instances.as_ref().unwrap().len()
    };
    let before = plants(&bench);
    assert!(before > 20, "{before}");
    until("the model of the grass is loaded", || {
        bench.advance();
        bench.open.shown.lock().dress_of(piece).unwrap().has_grass_model()
    });
    bench.set(|settings| settings.MapEditor_Grass_Density *= 0.5);
    until("there is less", || {
        bench.advance();
        plants(&bench) < before
    });
    bench.set(|settings| settings.MapEditor_BasicFilter_Grass = false);
    assert_eq!(bench.counts(piece), [0; 3]);
}

#[test]
fn fog_is_in_its_box() {
    let Some(gpu) = gpu() else { return };
    let volume = Volume {
        guid: [0; 16],
        name: "Fog".to_owned(),
        unk1c: 1,
        fog_id: 1,
        height_map_name: Some("AET822_009_1m".to_owned()),
        color_map_name: None,
        texture_name3: None,
        position: x(10.0),
        rotation: Vector3::ZERO,
        scale: Vector3::ONE,
        properties: Vec::new(),
    };
    let boxes = Fvb { version: 2, volumes: vec![volume] }.to_bytes().unwrap();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dressing/gparams");
    let gparam = |name: &str| {
        (format!("param/drawparam/{name}.gparam.dcx"), fs::read(folder.join(format!("{name}.gparam"))).unwrap())
    };
    let map = MapFile::new(ProjectType::NR).unwrap();
    let files = [
        msb(MAP, &map),
        (format!("map/m10/{MAP}/{MAP}_0200.fvb.dcx"), boxes),
        gparam("m10_00_0000"),
        gparam("default"),
    ];
    let (world, map) = world_with(&gpu, ProjectType::NR, &files);
    let mut bench = Bench::of(gpu, world, map, ProjectType::NR);
    bench.advance();
    let fog = bench.object("Fog");
    let look = |bench: &Bench| bench.dress_of(fog).2.unwrap();
    let before = look(&bench);
    assert_eq!((before.world.translation(), before.visible), (x(10.0), true));
    assert_ne!(before.settings, Default::default());
    assert!(before.height_map.is_some() && before.color_map.is_none());

    // Another hour of the day
    bench.world.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Map_Lighting_Hours += 7.0;
    });
    bench.open.tell();
    bench.advance();
    assert_ne!(look(&bench).settings, before.settings);
    edit(&bench.world, |project| {
        let mut map = project.parts.get_mut::<MapSession>()?.edit(bench.map)?;
        map.set(fog, &"HeightMapName".parse().unwrap(), Value::String(String::new())).map(drop)
    });
    bench.see(fog, false);
    assert!(look(&bench).height_map.is_none() && !look(&bench).visible);
}

struct Nowhere;

impl FramePresenter for Nowhere {
    fn present(&self, _: &[u8], _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }

    fn stop(&self) {}
}

/// A viewport as the page has it, which is drawn all the time
struct Seen {
    id: ViewportId,
    open: Arc<Open>,
    connection: sb_render::presenter::Connection,
}

impl Seen {
    fn new(world: &World) -> Self {
        let id = world.call("map/viewport/open", json!({ "view": 0 })).unwrap();
        let id: ViewportId = serde_json::from_value(id).unwrap();
        let open = read(world, |project| MapScenes::of(project).unwrap().open_viewport(id).unwrap());
        let connection = world.host.shared.get::<Viewports>().get(id).unwrap().connect(Arc::new(Nowhere));
        let seen = Self { id, open, connection };
        seen.send(Vec::new());
        seen
    }

    fn send(&self, events: Vec<InputEvent>) {
        let request = FrameRequest { size: [200, 200], pictures: 100_000, events, ..Default::default() };
        assert!(self.connection.request(request));
    }

    #[track_caller]
    fn until_it_looks_at(&self, point: Vector3) {
        until("the camera looks there", || {
            let camera = self.open.handle.camera().transform;
            let to = point - camera.position;
            (to.normalize() - Vector3::UNIT_Z.rotate(camera.rotation)).length() < 0.02 && to.length() < 60.0
        });
    }
}

#[test]
fn the_camera_goes_to_what_is_asked() {
    let Some(gpu) = gpu() else { return };
    let (world, map) = with_card(&gpu);
    let set = |change: fn(&mut Settings)| world.host.shared.update(change);
    // So that it looks at the middle
    set(|settings| settings.viewport.Viewport_Frame_Offset = sb_settings::Vector3 { x: 0.0, y: 0.0, z: 0.0 });
    let object = |name: &str| object(&world, map, name);
    let [piece, first, region] = ["m000100", "o000100_0000", "Place"].map(object);
    let seen = Seen::new(&world);
    until("the models are loaded", || {
        let shown = seen.open.shown.lock();
        [piece, first].iter().all(|object| shown.middle(*object).is_some())
    });
    let call = |command: &str, objects: serde_json::Value| {
        world.call(command, json!({ "viewport": seen.id, "objects": objects })).unwrap()
    };
    call("map/viewport/frame", json!([first]));
    seen.until_it_looks_at(x(20.0) + MIDDLE);
    edit(&world, |project| session::select(project, 0, &[region], SelectMode::Replace));
    call("map/viewport/frame", json!(null));
    seen.until_it_looks_at(x(50.0));
    // Together
    call("map/viewport/frame", json!([piece, first]));
    seen.until_it_looks_at(x(15.0) + MIDDLE);
    let root = read(&world, |project| project.parts.get::<MapSession>().unwrap().map(map).unwrap().root());
    call("map/viewport/frame", json!([root]));
    seen.until_it_looks_at(Vector3::ZERO);

    set(|settings| settings.map_editor.PlacementOrb_Distance = 7.0);
    let place = call("map/viewport/placement", json!(null));
    let [px, py, pz] = [0, 1, 2].map(|axis| place["position"][axis].as_f64().unwrap() as f32);
    let camera = seen.open.handle.camera().transform;
    close_to(Vector3::new(px, py, pz), camera.position + Vector3::UNIT_Z.rotate(camera.rotation) * 7.0);

    // All that isn't hidden
    let show = |object: serde_json::Value, visible: bool| {
        let args = json!({ "view": 0, "object": object, "sameType": false, "visible": visible });
        world.call("map/contents/set-visible", args).unwrap();
    };
    show(json!(null), false);
    show(json!(piece), true);
    until("the others are hidden", || {
        let shown = seen.open.shown.lock();
        shown.kind(first).is_none() && shown.kind(piece).is_some()
    });
    call("map/viewport/frame-map", json!(null));
    seen.until_it_looks_at(x(10.0) + MIDDLE);
}

#[test]
fn a_page_clicks_in_one_of_two_viewports() {
    let Some(gpu) = gpu() else { return };
    let (world, map) = with_card(&gpu);
    let first = object(&world, map, "o000100_0000");
    let (one, two) = (Seen::new(&world), Seen::new(&world));
    until("the model is loaded", || two.open.shown.lock().middle(first).is_some());
    world.call("map/viewport/frame", json!({ "viewport": one.id, "objects": [first] })).unwrap();
    world.call("map/viewport/look-as", json!({ "viewport": two.id, "other": one.id, "view": "Top" })).unwrap();
    until("the other looks down", || {
        let camera = two.open.handle.camera();
        camera.view_mode == sb_viewport::ViewMode::Orthographic
            && Vector3::UNIT_Z.rotate(camera.transform.rotation).distance(-Vector3::UNIT_Y) < 1e-3
    });
    assert_eq!(one.open.handle.camera().view_mode, sb_viewport::ViewMode::Perspective);

    until("a click selects the object", || {
        let settings = world.host.shared.get::<Settings>();
        let place = x(20.0) + Vector3::new(0.5, 0.5, 0.0);
        let (at, _) = one.open.handle.camera().view(&settings.viewport).world_to_screen(place);
        let (button, at, modifiers) = (0, [at.x, at.y], Modifiers { ctrl: false, shift: false, alt: false });
        one.send(vec![InputEvent::Down { button, at, modifiers }, InputEvent::Up { button, at, modifiers }]);
        std::thread::sleep(Duration::from_millis(50));
        selection(&world) == [first]
    });

    world.call("map/viewport/close", json!({ "viewport": two.id })).unwrap();
    until("it is closed", || !two.open.handle.is_open());
    let scenes = read(&world, |project| MapScenes::of(project).unwrap());
    assert!(scenes.open_viewport(two.id).is_err() && one.open.handle.is_open());
    assert!(world.call("map/viewport/open", json!({ "view": 5 })).is_err());
    world.call("map/viewport/close", json!({ "viewport": one.id })).unwrap();
}

#[test]
fn only_what_the_filters_show_is_drawn() {
    let all = MapEditorSettings::default();
    let shown = |settings: &MapEditorSettings, kind| {
        filters(settings).into_iter().find(|(filter, _)| *filter == kind).unwrap().1
    };
    assert!(shown(&all, RenderFilter::MapPiece) && shown(&all, RenderFilter::Object));
    assert!(!shown(&all, RenderFilter::Navmesh));
    let settings = MapEditorSettings { MapEditor_BasicFilter_Object: false, ..all };
    assert!(shown(&settings, RenderFilter::MapPiece) && !shown(&settings, RenderFilter::Object));
}

/// `parity-app/Generators/MapScene.cs` makes the fixture
mod groups_of_csharp {
    use super::*;
    use crate::entities::{find_field, Role};
    use crate::session::EntityKind;
    use serde::Deserialize;

    struct Dice(u64);

    impl Dice {
        fn below(&mut self, count: u32) -> u32 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((mixed ^ (mixed >> 31)) % u64::from(count)) as u32
        }
    }

    const FIELDS: [&str; 16] = [
        "DrawGroups",
        "DispGroups",
        "DisplayGroups",
        "Condition",
        "HitFilterID",
        "CollisionName",
        "CollisionPartName",
        "OverrideDirLightShadowSrc",
        "IsDirLightShadowSrc",
        "IsShadowSrc",
        "ShadowSource",
        "OverrideShadowOnly",
        "IsShadowOnly",
        "OverrideShadowDest",
        "IsShadowDest",
        "ShadowDest",
    ];

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Case {
        game: String,
        map: String,
        rounds: Vec<Vec<String>>,
    }

    fn open(case: &Case) -> Project {
        let game = ProjectType::GAMES.into_iter().find(|game| format!("{game:?}") == case.game).unwrap();
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../sb-msb/tests/fixtures/{}.msb", case.map));
        let file = MapFile::read(game, &fs::read(path).unwrap(), &Default::default()).unwrap();
        let mut project = Project::new(ProjectId(1), Default::default());
        project.parts.insert(MapSession::default());
        let path = sb_project::vfs::VfsPath::new("/map/m24_01_00_00.msb.dcx").unwrap();
        let info = sb_maps::read::MapInfo { name: "m24_01_00_00".into(), alias: String::new(), path };
        MapSession::open(&mut project, info, 0, file, Default::default()).unwrap();
        project
    }

    fn mix(project: &mut Project, round: usize) {
        let session = project.parts.get_mut::<MapSession>().unwrap();
        let map = &session.maps()[0];
        let is_collision = |id: &u32| map.entity(*id).unwrap().role() == Some(Role::Collision);
        let objects = map.objects().to_vec();
        let collisions: Vec<String> =
            objects.iter().filter(|id| is_collision(id)).map(|id| map.name_of(*id).into_owned()).collect();
        let mut dice = Dice(round as u64);
        let mut map = session.edit(map.id()).unwrap();
        for id in &objects {
            for name in FIELDS {
                let object = map.map().fields(*id).unwrap();
                let Some(path) = find_field(object, name) else { continue };
                let value = match path.get(object).unwrap() {
                    Value::Array(mut words) => {
                        let is_empty = dice.below(3) == 0;
                        for word in &mut words {
                            let new = if dice.below(4) == 0 && !is_empty { dice.below(65536) } else { 0 };
                            *word = match word {
                                Value::I32(_) => Value::I32(new as i32),
                                _ => Value::U32(new),
                            };
                        }
                        Value::Array(words)
                    }
                    Value::Bool(_) => Value::Bool(dice.below(2) == 1),
                    Value::U8(_) => Value::U8(dice.below(if name == "HitFilterID" { 64 } else { 3 }) as u8),
                    Value::I8(_) => Value::I8(dice.below(64) as i8),
                    Value::I32(_) => Value::I32(dice.below(3) as i32),
                    // An empty reference
                    Value::String(_) | Value::Null if name.starts_with("Collision") => {
                        let index = dice.below(collisions.len() as u32 + 1) as usize;
                        Value::String(collisions.get(index).cloned().unwrap_or_default())
                    }
                    _ => continue,
                };
                map.set(*id, &path, value).unwrap();
            }
        }
    }

    #[test]
    fn groups_and_shadows_are_those_of_csharp() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scene/groups.json");
        let cases: std::collections::BTreeMap<String, Case> = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        for (name, case) in &cases {
            for (round, expected) in case.rounds.iter().enumerate() {
                let mut project = open(case);
                mix(&mut project, round);
                let map = &project.parts.get::<MapSession>().unwrap().maps()[0];
                let words = |words: &Option<Vec<u32>>| match words {
                    Some(words) => words.iter().map(|word| format!("{word:x}")).collect::<Vec<_>>().join(","),
                    None => "-".to_owned(),
                };
                for (id, expected) in map.objects().iter().zip(expected) {
                    let groups = groups_of(map, *id).map_or("none".to_owned(), |found| {
                        let owner = map.objects().iter().position(|id| *id == found.owner).unwrap();
                        format!("{owner} {} {}", words(&found.groups.draw), words(&found.groups.display))
                    });
                    let is_part = map.entity(*id).unwrap().kind() == EntityKind::Part;
                    let shadow = match drawn::shadow_of(map, *id) {
                        Shadow { casts, receives } if is_part => format!("{}{}", u8::from(casts), u8::from(receives)),
                        _ => "11".to_owned(),
                    };
                    assert_eq!(format!("{groups} {shadow}"), *expected, "{name} {round} {}", map.name_of(*id));
                }
            }
        }
    }
}

#[test]
fn bindings_are_current() {
    sb_contract::assert_bindings("ed-map/scene", register);
}
