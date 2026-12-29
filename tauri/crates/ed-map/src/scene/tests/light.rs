//! Light a real map viewport from synthetic game files. The worker builds the light tables,
//! then the owner consumes them in the same way as it would for a presented frame.

use std::fs;
use std::path::Path;
use std::sync::{Mutex as StdMutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sb_containers::binder::{Bnd4, FileFlags};
use sb_containers::{BinderFile, Bxf4};
use sb_contract::services::ProjectExtension;
use sb_contract::ProjectType;
use sb_fields::Value;
use sb_io::SoulsFile;
use sb_maps::read::MapFile;
use sb_render::gpu_core::{Gpu, GpuError, GpuOptions};
use sb_render::scene_core::SceneSizes;
use sb_render::textures::{TableSizes, TextureResource};
use sb_render::viewport_host::{Card, Graphics, ViewportOwner};
use sb_settings::ViewportSettings;
use sb_viewport::{ViewportCamera, ViewportRect};

use crate::common::{add, msb, World};
use crate::session::{load_map, LoadOptions, MapSession};
use sb_assets::tpf::{FloatStruct, TexType, Texture};
use sb_assets::{Btab, BtabEntry, Tpf};
use sb_contract::event::SettingsChanged;
use sb_contract::Event;
use sb_fields::{FieldType, ObjectValue};
use sb_io::{Vector2, Vector4};
use sb_mapfiles::btpb::{Btpb, Group, Probe};
use sb_mapfiles::IvInfo;
use sb_render::lighting::LightmapBinding;
use sb_render::viewport_host::Surroundings;

use super::*;
use crate::common::dds;
use crate::lighting::tests::with_draw_params;

// These tests share the card lock and project setup.
#[path = "generators.rs"]
mod generators;
#[path = "viewport.rs"]
mod viewport;

/// Not one of the games
const NEW: &str = "m95_12_00_00";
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
fn world_of(gpu: &TestGpu, game: ProjectType, files: &[(String, Vec<u8>)]) -> World {
    let world = World::with(game, files, &[], |r| {
        ed_preview::register(r);
        sb_render::register(r);
    });
    let extensions = world.host.shared.services::<dyn ProjectExtension>();
    let open = |project: &mut Project| extensions.iter().try_for_each(|other| other.opened(&world.host, project));
    world.host.edit_project(world.id, open).unwrap();
    let textures = TableSizes { textures: 64, cubes: 128, volumes: 16, fill_up: false };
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
#[track_caller]
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn x(x: f32) -> Vector3 {
    Vector3::new(x, 0.0, 0.0)
}

struct Bench {
    owner: Owner,
    scene: Arc<Scene>,
    camera: ViewportCamera,
    world: World,
    map: DocId,
    id: ViewportId,
    _gpu: TestGpu,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = self.world.host.edit_project(self.world.id, |project| editor::release(project, self.id));
    }
}

impl Bench {
    fn of(gpu: TestGpu, world: World, map: DocId) -> Self {
        let cx = TaskContext::detached(&world.host, Some(world.id));
        let id = open_capture(&cx, 0).unwrap();
        let scene = cx.read(|project| editor::state::<Scene>(project, id)).unwrap();
        let owner = Owner::new(scene.clone());
        let camera = ViewportCamera::new(ViewportRect::new(0, 0, 200, 200), &ViewportSettings::default());
        Self { owner, scene, camera, world, map, id, _gpu: gpu }
    }

    fn advance(&mut self) {
        let cx = TaskContext::detached(&self.world.host, Some(self.world.id));
        sync(cx, DrawMap { viewport: self.id, reload: false }).unwrap();
        let settings = self.world.host.shared.get::<Settings>();
        self.owner.advance(Instant::now(), &mut self.camera, &settings.viewport);
    }

    fn surroundings(&self) -> Surroundings<'_> {
        self.owner.surroundings(Vector3::ZERO, &self.world.host.shared.get::<Settings>().viewport)
    }

    fn object(&self, name: &str) -> u32 {
        object(&self.world, self.map, name)
    }

    fn bakes(&self) -> usize {
        if self.volumes().is_none() {
            return 0;
        }
        let pool = self.scene.assets.resources.default_pool();
        (0..=1)
            .filter(|bake| {
                ["X", "Y", "Z", "W"].into_iter().all(|axis| {
                    let name = format!("{NEW}_GIIV0004_{bake:02}_{axis}");
                    pool.find::<TextureResource>(&name).get().is_some()
                })
            })
            .count()
    }

    fn mesh(&self, object: u32) -> (u8, Option<Arc<LightmapBinding>>) {
        self.scene.drawn.read().objects[&object].lighting()
    }
    fn light(gpu: TestGpu, game: ProjectType, files: &[(String, Vec<u8>)], more: fn(&World)) -> Self {
        let world = world_of(&gpu, game, files);
        more(&world);
        let map = load(&world, if game == ProjectType::DES { "m02_00_00_00" } else { NEW });
        let mut bench = Self::of(gpu, world, map);
        bench.set_viewport(|settings| settings.Viewport_Render_Mode = 1);
        bench
    }

    fn set_viewport(&mut self, change: impl FnOnce(&mut ViewportSettings)) {
        self.world.host.shared.update(|settings: &mut Settings| change(&mut settings.viewport));
        self.advance();
    }

    fn until_lit(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        until(what, || {
            self.advance();
            is_so(self)
        });
    }

    /// How many volumes are shown, and what scales their light
    fn volumes(&self) -> Option<(u32, f32)> {
        let volumes = self.surroundings().tables.volumes?;
        Some((volumes.entries.count, volumes.auto_exposure))
    }
}
fn texture(name: &str, size: [u32; 3], scale: Option<f32>) -> (String, Vec<u8>) {
    let float_struct = scale.map(|scale| FloatStruct { unk00: 0, values: vec![scale, 1.0, 1.0, 1.0] });
    let texture = Texture { name: name.to_owned(), bytes: dds(size).into(), float_struct, ..Default::default() };
    let file = Tpf { textures: vec![texture], ..Default::default() };
    (format!("{name}.tpf.dcx"), file.to_bytes().unwrap())
}

fn binder_files(files: Vec<(String, Vec<u8>)>) -> Vec<BinderFile> {
    let file = |(id, (name, bytes))| BinderFile::new(FileFlags::FLAG1, id, Some(name), bytes);
    (0..).zip(files).map(file).collect()
}

fn binder(files: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    Bnd4 { files: binder_files(files), ..Bnd4::default() }.to_bytes().unwrap()
}

/// A map of Elden Ring with a box for volume 4, which has two times of day
fn with_a_volume() -> Vec<(String, Vec<u8>)> {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let regions = map.regions_mut();
    let kind = regions.kinds().iter().position(|kind| kind.name == "EnvironmentMapEffectBox").unwrap();
    let ty = regions.describe_kind(kind).unwrap();
    let FieldType::AnyOf(_, shapes) = ty.field("Shape").unwrap().ty.required().clone() else { panic!() };
    let shape = shapes.iter().find(|shape| shape.name.ends_with("+Box")).unwrap();
    let shape = Value::Object(Box::new(ObjectValue::new(shape.clone())));
    let values = vec![("Shape", shape), ("EnvMapNumber", Value::I16(4))];
    add(regions, "EnvironmentMapEffectBox", "Volume_abc", values);
    let info = |bake: u32| {
        let info = IvInfo { sh_luminance: Vector4::new(0.0, 0.0, 0.0, 1.0 + bake as f32), ..Default::default() };
        (format!("{NEW}_GIIV0004_{bake:02}.ivinfo"), info.to_bytes().unwrap())
    };
    let folder = format!("map/m95/{NEW}/{NEW}");
    let textures = |bake: u32| {
        let of = ["X", "Y", "Z", "W"].map(|part| texture(&format!("{NEW}_GIIV0004_{bake:02}_{part}"), [4, 4, 4], None));
        (format!("{folder}_envmap_{bake:02}_high_00.tpfbnd.dcx"), binder(of.into()))
    };
    let infos = (format!("{folder}_high.ivinfobnd.dcx"), binder(vec![info(0), info(1)]));
    vec![msb(NEW, &map), infos, textures(0), textures(1)]
}

#[test]
fn volumes_follow_the_time_of_day() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::light(gpu, ProjectType::ER, &with_a_volume(), |_| {});
    let bake = |bench: &mut Bench, bake: i32| {
        bench.set_viewport(|settings| {
            settings.Viewport_Map_Lighting_Follow_Bakes = false;
            (settings.Viewport_GI_Bake, settings.Viewport_GI_Bake_Blend) = (bake, false);
        });
    };
    bake(&mut bench, 0);
    bench.until_lit("the first bake is there", |bench| bench.volumes() == Some((1, 0.5)));
    // The first one stays until then
    let change = |bench: &mut Bench, to: i32, exposure: f32| {
        bake(bench, to);
        until("the other bake is there", || {
            bench.advance();
            let (count, now) = bench.volumes().unwrap();
            assert_eq!(count, 1);
            now == exposure
        });
    };
    change(&mut bench, 1, 0.25);
    change(&mut bench, 0, 0.5);

    // It goes with its region, and in Editor mode
    let region = bench.object("Volume_abc");
    let number = |bench: &mut Bench, number: i16| {
        edit(&bench.world, |project| {
            let mut map = project.parts.get_mut::<MapSession>()?.edit(bench.map)?;
            map.set(region, &"EnvMapNumber".parse().unwrap(), Value::I16(number)).map(drop)
        });
        bench.advance();
    };
    number(&mut bench, 5);
    assert_eq!(bench.volumes(), None);
    number(&mut bench, 4);
    bench.until_lit("the volume is back", |bench| bench.volumes() == Some((1, 0.5)));
    bench.set_viewport(|settings| settings.Viewport_Render_Mode = 0);
    assert_eq!(bench.volumes(), None);
    let bakes = |bench: &mut Bench| bench.bakes();
    assert_eq!(bakes(&mut bench), 0);

    // With the time of day all of them can be there
    bench.set_viewport(|settings| {
        settings.Viewport_Render_Mode = 1;
        settings.Viewport_Map_Lighting = true;
        settings.Viewport_Map_Lighting_Follow_Bakes = true;
        settings.Viewport_Map_Lighting_Load_All_Bakes = true;
    });
    bench.until_lit("both are loaded", |bench| bench.bakes() == 2);
}

/// A map of Bloodborne with two map pieces, one of which is in a shared lightmap, and with probes
fn with_lightmaps() -> Vec<(String, Vec<u8>)> {
    let text = |text: &str| Value::String(text.to_owned());
    let mut map = MapFile::new(ProjectType::BB).unwrap();
    for (name, model) in [("m000100_0000", "m000100"), ("m000200_0000", "m000200"), ("m000300_0000", "m000300")] {
        add(map.parts_mut(), "MapPiece", name, vec![("ModelName", text(model))]);
    }
    map.rebuild_models(NEW);
    let entry = BtabEntry {
        part_name: "M000200_0000".to_owned(),
        material_name: "any".to_owned(),
        atlas_id: 3,
        uv_offset: Vector2 { x: 0.5, y: 0.25 },
        uv_scale: Vector2 { x: 0.1, y: 0.2 },
    };
    let atlas = Btab { entries: vec![entry], ..Default::default() }.to_bytes().unwrap();
    let group = Group {
        name: Some("probes".to_owned()),
        unk10: 2,
        unk14: 1,
        unk18: 1,
        unk1c: 2.0,
        unk20: 2.0,
        unk24: 2.0,
        probes: vec![Probe::default(), Probe { position: x(2.0), ..Default::default() }],
        ..Default::default()
    };
    let probes = Btpb { groups: vec![group], ..Default::default() }.to_bytes().unwrap();
    let names = ["m000100_gi_0000_00_dol_00", "m000100_gi_0000_00_dol_01"];
    let shared = ["m000200_gi_0000_00_dol_00_atlas003", "m000200_gi_0000_00_dol_01_atlas003"];
    let textures =
        names.into_iter().chain(shared).map(|name| texture(&format!("95120000_{name}"), [4, 4, 1], Some(2.0)));
    let area = Bxf4 { files: binder_files(textures.collect()), ..Bxf4::default() }.write().unwrap();
    vec![
        msb(NEW, &map),
        (format!("map/{NEW}/{NEW}_0000.btab.dcx"), atlas),
        (format!("map/{NEW}/{NEW}_0000.btpb.dcx"), probes),
        ("map/m95/gi_env_m95.tpfbhd".to_owned(), area.0),
        ("map/m95/gi_env_m95.tpfbdt".to_owned(), area.1),
    ]
}

#[test]
fn map_pieces_show_their_lightmaps() {
    let Some(gpu) = gpu() else { return };
    let mut bench = Bench::light(gpu, ProjectType::BB, &with_lightmaps(), |_| {});
    let pieces = ["m000100_0000", "m000200_0000", "m000300_0000"].map(|name| bench.object(name));
    let has = |bench: &Bench| pieces.map(|piece| bench.mesh(piece).1.is_some());
    bench.until_lit("the lightmaps are there", |bench| has(bench) == [true, true, false]);
    let index = |bench: &Bench, piece: u32| match bench.mesh(piece).1.as_deref() {
        Some(LightmapBinding::One(entry)) => entry.index(),
        _ => panic!(),
    };
    assert_ne!(index(&bench, pieces[0]), index(&bench, pieces[1]));
    // The probes light as a volume does
    assert_eq!(bench.volumes(), Some((1, 1.0)));

    // Another model in the place of the first piece has none
    edit(&bench.world, |project| {
        let mut map = project.parts.get_mut::<MapSession>()?.edit(bench.map)?;
        map.set(pieces[0], &"ModelName".parse().unwrap(), Value::String("m000300".to_owned())).map(drop)
    });
    bench.advance();
    assert_eq!(has(&bench), [false, true, false]);
    bench.set_viewport(|settings| settings.Viewport_Map_Lightmaps = false);
    assert_eq!(has(&bench), [false; 3]);
    bench.set_viewport(|settings| settings.Viewport_Map_Lightmaps = true);
    bench.until_lit("the lightmap is back", |bench| has(bench) == [false, true, false]);
    // Only the volumes are for Game mode
    bench.set_viewport(|settings| settings.Viewport_Render_Mode = 0);
    assert_eq!((has(&bench), bench.volumes()), ([false, true, false], None));
}

#[test]
fn parts_of_demons_souls_have_their_own_light() {
    let Some(gpu) = gpu() else { return };
    let mut map = MapFile::new(ProjectType::DES).unwrap();
    for (name, light) in [("m0000", 1), ("m0001", 1), ("m0002", 5)] {
        let values = vec![("ModelName", Value::String(name.to_owned())), ("LightID", Value::U8(light))];
        add(map.parts_mut(), "MapPiece", name, values);
    }
    map.rebuild_models("m02_00_00_00");
    let with = |world: &World| drop(with_draw_params(world));
    // What is around in the light of any row
    let cube = |number: i32| {
        let mut bytes = dds([4, 4, 1]);
        bytes[112..116].copy_from_slice(&0xFE00_u32.to_le_bytes());
        bytes.extend([128; 4 * 4 * 4 * 5]);
        let name = format!("EnvDif_m02_{number:03}");
        Texture { name, bytes: bytes.into(), r#type: TexType::Cubemap, ..Default::default() }
    };
    let cubes = Tpf { textures: (0..120).map(cube).collect(), ..Default::default() };
    let cubes = ("map/m02/m02_0000.tpf.dcx".to_owned(), cubes.to_bytes().unwrap());
    let mut bench = Bench::light(gpu, ProjectType::DES, &[msb("m02_00_00_00", &map), cubes], with);
    bench.set_viewport(|settings| settings.Viewport_Map_Lighting = true);
    let pieces = ["m0000", "m0001", "m0002"].map(|name| bench.object(name));
    let sets = |bench: &Bench| pieces.map(|piece| bench.mesh(piece).0);
    assert_eq!(sets(&bench), [0, 0, 1]);
    let suns = |bench: &Bench| {
        let around = bench.surroundings();
        (around.lighting.map(|light| light.sun), around.part_lighting.iter().map(|light| light.sun).collect::<Vec<_>>())
    };
    let (sun, of_parts) = suns(&bench);
    assert!(sun.is_some() && of_parts.len() == 1 && sun != Some(of_parts[0]));
    let cube_of = |bench: &Bench, light: fn(&Surroundings) -> Option<String>| {
        let around = bench.surroundings();
        (around.cube_texture)(&light(&around)?)
    };
    let of_view = |around: &Surroundings| around.lighting?.env.diffuse_texture.clone();
    let of_part = |around: &Surroundings| around.part_lighting.first()?.env.diffuse_texture.clone();
    bench.until_lit("what is around is there", |bench| {
        cube_of(bench, of_view).is_some() && cube_of(bench, of_part).is_some()
    });
    // One that the user chooses is for all
    bench.set_viewport(|settings| settings.Viewport_Map_DrawParam_Light_Row = 5);
    assert_eq!((sets(&bench), suns(&bench)), ([0; 3], (Some(of_parts[0]), Vec::new())));
    bench.set_viewport(|settings| settings.Viewport_Map_Lighting = false);
    assert_eq!(suns(&bench), (None, Vec::new()));
}

#[test]
fn another_editor_borrows_the_light_of_a_map() {
    let Some(gpu) = gpu() else { return };
    let gparam = |name: &str| {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lighting/ER");
        fs::read(folder.join(format!("{name}.gparam.dcx"))).unwrap()
    };
    let mut files = with_a_volume();
    files.push(("param/drawparam/m95_12_0000.gparam.dcx".to_owned(), gparam("m10_00_0000")));
    files.push(("param/drawparam/m95_12_0002.gparam.dcx".to_owned(), gparam("m10_00_0002")));
    let world = world_of(&gpu, ProjectType::ER, &files);
    let set = |change: fn(&mut ViewportSettings)| {
        world.host.shared.update(|settings: &mut Settings| change(&mut settings.viewport));
        world.host.emit(Event::SettingsChanged(SettingsChanged { keys: Vec::new() }));
    };
    set(|settings| {
        settings.Viewport_Render_Mode = 1;
        settings.Viewport_Environment_Map = NEW.to_owned();
        (settings.Viewport_Map_Lighting_Follow_Bakes, settings.Viewport_GI_Bake) = (false, 0);
        settings.Viewport_Map_Lighting = false;
    });
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let resources = Assets::acquire(&cx).unwrap();
    let lights = rendering::Preview::lights(ProjectType::ER);
    assert!(lights.volumes && lights.map);
    let options = ViewportOptions { editor: "model", game: ProjectType::ER, grids: None, lights };
    let (stage, _queue) = Stage::new(&world.host, &resources.card, options);
    // A snapshot borrows the settings of the model editor without a live viewport.
    assert!(stage.viewport.id().is_none());
    let preview = rendering::Preview::new(&stage, &resources);
    let mut light = rendering::Frame::default();
    let refresh = |light: &mut rendering::Frame| {
        preview.sync(&cx, false, None).unwrap();
        light.refresh(&preview);
    };
    // Its one volume is there without a map being open
    let mut has = |what: &str, is_so: fn(&Surroundings) -> bool| {
        until(what, || {
            refresh(&mut light);
            is_so(&light.surroundings())
        });
    };
    let exposure = |around: &Surroundings| around.tables.volumes.map(|volumes| volumes.auto_exposure);
    assert_eq!(read(&world, |project| project.parts.get::<MapSession>().unwrap().maps().len()), 0);
    has("the volume is there", |around| around.tables.volumes.is_some() && around.lighting.is_none());
    // A setting is enough for it to look again
    set(|settings| settings.Viewport_GI_Bake = 1);
    has("the other bake is there", |around| around.tables.volumes.is_some_and(|volumes| volumes.auto_exposure == 0.25));
    set(|settings| settings.Viewport_Map_Lighting = true);
    has("the GPARAM lights it", |around| around.lighting.is_some());
    refresh(&mut light);
    let sun = |light: &rendering::Frame| light.surroundings().lighting.unwrap().sun;
    let before = sun(&light);
    // The choice for the maps of the Map Editor is another one
    set(|settings| settings.Viewport_Map_Lighting_File = "m95_12_0002".to_owned());
    refresh(&mut light);
    assert_eq!(sun(&light), before);
    set(|settings| settings.Viewport_Environment_Lighting_File = "m95_12_0002".to_owned());
    refresh(&mut light);
    assert_ne!(sun(&light), before);
    assert_eq!(exposure(&light.surroundings()), Some(0.25));
    set(|settings| settings.Viewport_Render_Mode = 0);
    refresh(&mut light);
    assert_eq!(exposure(&light.surroundings()), None);
}
