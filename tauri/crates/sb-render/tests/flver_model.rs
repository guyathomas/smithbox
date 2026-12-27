//! Loads made-up models through the pools, with textures that come, go and are replaced, and looks at what is on the card then.
//! What is in the materials and vertices is compared with the C# in `flver_materials.rs` and `flver_geometry.rs`.

mod common;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{gpu, TestGpu};
use sb_assets::flver::{flver0, flver2};
use sb_assets::tpf::{Dds, PixelFormat, Texture, Tpf};
use sb_assets::{Flver0, Flver2};
use sb_containers::binder::{BinderFile, FileFlags};
use sb_containers::{write_file, Bnd3, Bnd4, DcxType};
use sb_contract::{Descriptor, ProjectType};
use sb_io::{Reader, SoulsFile, Writer};
use sb_project::project_model::{new_descriptor, ProjectModel};
use sb_project::vfs::{english, VfsPath};
use sb_render::flver_geometry::VertexFormat;
use sb_render::flver_materials::{LoadedMaterial, MaterialTexture as Place, TextureIndex, ENTRY_SIZE};
use sb_render::flver_model::{reload_models_using, ModelData, ModelLoader, ModelResource, NODE_SIZE};
use sb_render::fog::{FogBox, FogBoxLook, FogBoxSettings};
use sb_render::gpu_core::{read_buffer, ShaderFiles};
use sb_render::mesh_proxies::{MeshLook, MeshProxy, MeshScene, MeshSource};
use sb_render::resources::*;
use sb_render::scene_core::{scene_changes, RenderScene, RenderSet, SceneResources, SceneSizes};
use sb_render::scene_pipeline::ViewLayout;
use sb_render::textures::{TableSizes, TextureResource};
use sb_render::{basic_shaders, flver_shaders, fog, lighting, scene_pipeline};
use sb_settings::{Settings, ViewportSettings};
use serde_json::Value;

const SHADERS: &[ShaderFiles] =
    &[scene_pipeline::SHADERS, lighting::SHADERS, basic_shaders::SHADERS, fog::SHADERS, flver_shaders::SHADERS];
const LONG: Duration = Duration::from_secs(20);
const CASES: &str = include_str!("fixtures/flver_geometry/cases.jsonl");
const DATA: &[u8] = include_bytes!("fixtures/flver_geometry/data.bin");
const ALBEDO: Place = Place::Albedo(0);
const NORMAL: Place = Place::Normal(0);

struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Dropped from the top, so the card goes last
struct Project {
    resources: Resources,
    scene: Arc<SceneResources>,
    models: Arc<ModelLoader>,
    /// The materials whose definitions were asked for
    asked: Arc<Mutex<Vec<String>>>,
    folder: TempFolder,
    gpu: TestGpu,
}

fn open(game: ProjectType) -> Option<Project> {
    let gpu = gpu()?;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!("sb-render-model-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst));
    let folder = TempFolder(std::env::temp_dir().join(name));
    for part in ["project", "game"] {
        std::fs::create_dir_all(folder.0.join(part)).unwrap();
    }
    let descriptor = Descriptor {
        project_path: folder.0.join("project").display().to_string(),
        data_path: folder.0.join("game").display().to_string(),
        project_type: game,
        ..new_descriptor()
    };
    let settings = Settings::default();
    let (project, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(())).unwrap();
    let textures = TableSizes { textures: 200, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 16, grass: 1 << 16, materials: 1 << 16, bones: 1 << 16, textures };
    let scene = SceneResources::new(&gpu, sizes, SHADERS).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let names = asked.clone();
    let models = Arc::new(ModelLoader::new(scene.clone(), ViewportSettings::default(), move |name| {
        names.lock().unwrap().push(name.to_owned());
        None
    }));
    let loader = models.clone();
    let loaders = Loaders::default().with(move |data, context| loader.load(data, context));
    let settings = LoadSettings::of(&settings, game, "Additional");
    let resources = Resources::new(project, gpu.clone(), scene.textures.clone(), loaders, settings).unwrap();
    Some(Project { resources, scene, models, asked, folder, gpu })
}

impl Project {
    fn put(&self, path: &str, bytes: Vec<u8>) -> VfsPath {
        let file = self.folder.0.join("game").join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
        VfsPath::new(path).unwrap()
    }

    fn pool(&self) -> &Pool {
        self.resources.default_pool()
    }

    fn model(&self, name: &str) -> Arc<ModelResource> {
        self.pool().find::<ModelResource>(name).get().expect("the model isn't loaded")
    }

    fn texture(&self, name: &str) -> Handle<TextureResource> {
        self.pool().find(name)
    }

    /// The number a shader knows it by
    fn number(&self, name: &str) -> u16 {
        self.texture(name).get().expect("the texture isn't loaded").slot.index()
    }

    fn load(&self, path: &VfsPath, options: &LoadOptions) {
        finish(&self.pool().load_container(path, options));
    }

    /// What the card has as the record of a material, once it has the textures at these places and no others
    #[track_caller]
    fn check(&self, what: &str, material: &LoadedMaterial, textures: &[(Place, u16)]) {
        let texture = |place| textures.iter().find(|(other, _)| *other == place);
        let expected = material
            .material()
            .record(|place| texture(place).map(|(_, index)| TextureIndex { index: *index, is_srgb: false }));
        let start = u64::from(material.index()) * ENTRY_SIZE;
        until(what, || {
            self.scene.update();
            let range = start..start + expected.len() as u64;
            read_buffer(&self.gpu, &self.scene.materials.buffer(), range).unwrap() == expected
        });
    }
}

#[track_caller]
fn finish(load: &Load) {
    assert!(load.wait(LONG), "the load doesn't end");
}

#[track_caller]
fn until(what: &str, is_so: impl Fn() -> bool) {
    let end = Instant::now() + LONG;
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn all() -> LoadOptions {
    LoadOptions::default()
}

fn full() -> LoadOptions {
    LoadOptions { access: AccessLevel::Full, ..all() }
}

fn reload() -> LoadOptions {
    LoadOptions { reload: true, ..all() }
}

/// Random models of a game. Their materials say nothing.
fn random_models(game: &str) -> impl Iterator<Item = &'static [u8]> + use<'_> {
    let cases = CASES.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    cases.filter(move |case| case["Game"] == game).map(|case| {
        let [start, length] = [0, 1].map(|i| case["File"][i].as_u64().unwrap() as usize);
        &DATA[start..][..length]
    })
}

fn write<T: SoulsFile>(is_big_endian: bool, model: &T) -> Vec<u8> {
    let mut writer = Writer::new(is_big_endian);
    model.write_to(&mut writer).unwrap();
    writer.finish().unwrap()
}

/// A model of Dark Souls 3. `textures` are the types and files of the textures of all its materials.
fn model(mtd: &str, textures: &[(&str, &str)]) -> Vec<u8> {
    let bytes = random_models("DS3").next().unwrap();
    let mut model = Flver2::read_from(&mut Reader::new(false, bytes)).unwrap();
    let texture = |(name, file): &(&str, &str)| flver2::Texture {
        param_name: (*name).to_owned(),
        path: format!(r"N:\FDP\data\{file}.tga"),
        ..Default::default()
    };
    for material in &mut model.materials {
        material.mtd = format!(r"N:\FDP\data\Material\mtd\{mtd}.mtd");
        material.textures = textures.iter().map(texture).collect();
    }
    write(false, &model)
}

fn files<'a>(files: impl IntoIterator<Item = (&'a str, Vec<u8>)>) -> Vec<BinderFile> {
    let file = |(id, (name, bytes)): (i32, (&str, Vec<u8>))| {
        BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), bytes)
    };
    (0..).zip(files).map(file).collect()
}

fn binder<'a>(contents: impl IntoIterator<Item = (&'a str, Vec<u8>)>) -> Vec<u8> {
    write_file(&Bnd4 { files: files(contents), ..Default::default() }, DcxType::None).unwrap()
}

/// Textures of one level with 4 bytes for each pixel
fn tpf(names: &[&str]) -> Vec<u8> {
    const SIZE: i32 = 4;
    let texture = |name: &&str| {
        let dds = Dds {
            dw_width: SIZE,
            dw_height: SIZE,
            dw_mip_map_count: 1,
            ddspf: PixelFormat {
                dw_flags: 0x41,
                dw_rgb_bit_count: 32,
                dw_r_bit_mask: 0xFF_0000,
                dw_g_bit_mask: 0xFF00,
                dw_b_bit_mask: 0xFF,
                dw_a_bit_mask: 0xFF00_0000,
                ..Default::default()
            },
            ..Default::default()
        };
        let bytes = dds.write(&[0x80; (SIZE * SIZE * 4) as usize]).unwrap().into();
        Texture { name: (*name).to_owned(), bytes, ..Default::default() }
    };
    write_file(&Tpf { textures: names.iter().map(texture).collect(), ..Default::default() }, DcxType::None).unwrap()
}

const USUAL: [(&str, &str); 2] = [("g_DiffuseTexture", "tex_a"), ("g_BumpmapTexture", "tex_n")];

#[test]
fn a_material_follows_its_textures() {
    let Some(project) = open(ProjectType::DS3) else { return };
    let chr = project.put("chr/c1234.chrbnd", binder([("c1234.flver", model("C[A]_One", &USUAL))]));
    let textures = project.put("chr/c1234.texbnd", binder([("c1234.tpf", tpf(&["tex_a", "tex_n"]))]));
    project.load(&chr, &all());
    let model = project.model("c1234");
    assert!(project.asked.lock().unwrap().iter().all(|name| name == "C[A]_One"));
    let material = &model.materials[0];
    project.check("no textures at first", material, &[]);
    assert_eq!(material.texture(ALBEDO), Some(project.texture("tex_a")));
    assert_eq!(project.texture("tex_a").use_count(), model.materials.len());

    project.load(&textures, &all());
    let both = || [(ALBEDO, project.number("tex_a")), (NORMAL, project.number("tex_n"))];
    for material in &model.materials {
        project.check("the textures arrive", material, &both());
    }
    let old = project.number("tex_a");
    // Someone still has the old one, so the new one has another place
    let _old = project.texture("tex_a").get();
    project.load(&textures, &reload());
    assert_ne!(project.number("tex_a"), old);
    project.check("the textures are replaced", material, &both());

    project.pool().unload_container(&textures);
    project.check("the textures go", material, &[]);
    project.load(&textures, &all());
    project.check("the textures come back", material, &both());

    let tex_a = project.texture("tex_a");
    drop(model);
    project.pool().unload_container(&chr);
    until("nothing uses the texture", || tex_a.use_count() == 0);
}

#[test]
fn textures_that_are_there_already_are_taken_at_once() {
    let Some(project) = open(ProjectType::DS3) else { return };
    let contents = [("c1234.flver", model("a", &USUAL)), ("c1234.tpf", tpf(&["tex_a", "tex_n"]))];
    let chr = project.put("chr/c1234.chrbnd", binder(contents));
    project.load(&chr, &all());
    let textures = [(ALBEDO, project.number("tex_a")), (NORMAL, project.number("tex_n"))];
    project.check("the textures of its own file", &project.model("c1234").materials[0], &textures);
}

#[test]
fn a_material_can_be_changed_while_it_is_drawn() {
    let Some(project) = open(ProjectType::DS3) else { return };
    let contents = [("c1234.flver", model("a", &USUAL)), ("c1234.tpf", tpf(&["tex_a", "tex_n", "other"]))];
    let chr = project.put("chr/c1234.chrbnd", binder(contents));
    project.load(&chr, &all());
    let [a, n, other] = ["tex_a", "tex_n", "other"].map(|name| project.number(name));
    let model = project.model("c1234");
    let material = &model.materials[0];

    material.set_textured(false);
    project.check("no textures are wanted", material, &[]);
    material.set_textured(true);
    project.check("textures are wanted again", material, &[(ALBEDO, a), (NORMAL, n)]);

    material.set_texture(ALBEDO, Some(project.texture("other")));
    project.check("another texture", material, &[(ALBEDO, other), (NORMAL, n)]);
    // The one that was there before is no longer listened to
    project.load(&chr, &LoadOptions { only: Some([&"tex_a"].into_iter().collect()), ..reload() });
    project.check("the other texture stays", material, &[(ALBEDO, other), (NORMAL, n)]);
    material.set_texture(ALBEDO, None);
    project.check("no texture", material, &[(NORMAL, n)]);
    material.set_drawn_texture(ALBEDO, 77);
    project.check("a texture that is drawn", material, &[(ALBEDO, 77), (NORMAL, n)]);
    assert_eq!(material.texture(ALBEDO), None);

    // One that is loaded later
    let late = project.put("chr/late.texbnd", binder([("late.tpf", tpf(&["late"]))]));
    material.set_texture(ALBEDO, Some(project.texture("late")));
    project.check("a texture that isn't there", material, &[(NORMAL, n)]);
    project.load(&late, &all());
    project.check("a late texture", material, &[(ALBEDO, project.number("late")), (NORMAL, n)]);
    // The other materials of the model have their own records
    if let Some(second) = model.materials.get(1) {
        project.check("the other material", second, &[(ALBEDO, project.number("tex_a")), (NORMAL, n)]);
    }
}

#[test]
fn without_textures_none_are_asked_for() {
    let Some(project) = open(ProjectType::DS3) else { return };
    project.models.set_settings(ViewportSettings { Viewport_Enable_Texturing: false, ..Default::default() });
    let chr = project.put("chr/c1234.chrbnd", binder([("c1234.flver", model("a", &USUAL))]));
    project.load(&chr, &all());
    let model = project.model("c1234");
    assert!(project.pool().requested::<TextureResource>().is_empty());
    assert!(model.meshes.iter().all(|mesh| mesh.format == VertexFormat::Sky));
}

/// For drawing and to be edited, which are read in different ways. The nodes of the meshes, and so their bounds, can differ in these random models, as
/// in the C#.
#[test]
fn both_ways_to_load_give_the_same_meshes() {
    for (name, game) in [("DES", ProjectType::DES), ("DS3", ProjectType::DS3), ("ER", ProjectType::ER)] {
        let Some(project) = open(game) else { return };
        for (i, bytes) in random_models(name).enumerate() {
            let entry = format!("m{i}.flver");
            let contents = [(entry.as_str(), bytes.to_vec())];
            let contents = match game {
                ProjectType::DES => {
                    write_file(&Bnd3 { files: files(contents), ..Default::default() }, DcxType::None).unwrap()
                }
                _ => binder(contents),
            };
            let path = project.put(&format!("chr/m{i}.chrbnd"), contents);
            project.load(&path, &all());
            let drawn = project.model(&format!("m{i}"));
            project.load(&path, &LoadOptions { reload: true, ..full() });
            let whole = project.model(&format!("m{i}"));
            assert!(drawn.data.is_none());
            assert!(matches!(
                (&whole.data, game),
                (Some(ModelData::Flver0(_)), ProjectType::DES) | (Some(ModelData::Flver2(_)), _)
            ));
            let place = format!("{name} {i}");
            assert_eq!(drawn.triangle_count, whole.triangle_count, "{place}");
            assert_eq!(drawn.materials.len(), whole.materials.len(), "{place}");
            assert_eq!(drawn.meshes.len(), whole.meshes.len(), "{place}");
            for (a, b) in drawn.meshes.iter().zip(&whole.meshes) {
                let numbers = |mesh: &sb_render::flver_model::ModelMesh| {
                    (mesh.material, mesh.format, mesh.vertex_count, mesh.face_sets.clone())
                };
                assert_eq!(numbers(a), numbers(b), "{place}");
                assert_eq!(a.geometry.vertex_size(), (a.vertex_count * a.format.size()) as u64, "{place}");
            }
            for model in [drawn, whole] {
                let has_nodes = model.meshes.iter().any(|mesh| mesh.has_node_in_normal);
                let size = model.nodes.as_ref().map_or(0, |nodes| nodes.size());
                assert_eq!((size > 0, size % NODE_SIZE), (has_nodes, 0), "{place}");
            }
        }
    }
}

#[test]
fn damaged_models_are_left_out() {
    let Some(project) = open(ProjectType::DS3) else { return };
    let whole = model("a", &USUAL);
    let half = whole[..whole.len() / 2].to_vec();
    let path =
        project.put("chr/c1.chrbnd", binder([("half.flver", half), ("none.flver", vec![]), ("c1.flver", whole)]));
    project.load(&path, &all());
    assert!(!project.pool().find::<ModelResource>("half").is_loaded());
    assert!(!project.pool().find::<ModelResource>("none").is_loaded());
    assert!(project.pool().find::<ModelResource>("c1").is_loaded());
}

#[test]
fn models_of_demons_souls_bring_the_textures_of_others() {
    let Some(project) = open(ProjectType::DES) else { return };
    let bytes = random_models("DES").next().unwrap();
    let mut model = Flver0::read_from(&mut Reader::new(true, bytes)).unwrap();
    let texture = |path: &str| flver0::Texture { param_name: Some("g_Diffuse".to_owned()), path: path.to_owned() };
    for material in &mut model.materials {
        material.textures = vec![texture(r"N:\DemonsSoul\data\Model\chr\c2000\tex\borrowed.tga")];
    }
    let big = |contents| write_file(&Bnd3 { files: files(contents), ..Default::default() }, DcxType::None).unwrap();
    let chr = project.put("chr/c1000/c1000.chrbnd", big([("c1000.flver", write(true, &model))]));
    project.put("chr/c2000/c2000.tpf", tpf(&["borrowed"]));
    project.load(&chr, &all());
    until("the texture is loaded", || project.texture("borrowed").is_loaded());
    let model = project.model("c1000");
    let material = &model.materials[0];
    let place = material.material().textures().next().expect("no texture").0;
    project.check("the texture arrives", material, &[(place, project.number("borrowed"))]);
}

#[test]
fn models_that_use_a_material_are_loaded_again() {
    let Some(project) = open(ProjectType::DS3) else { return };
    let contents = [("one.flver", model("C[A]_One", &USUAL)), ("two.flver", model("C[A]_Two", &USUAL))];
    let first = project.put("chr/c1.chrbnd", binder(contents));
    let second = project.put("chr/c2.chrbnd", binder([("three.flver", model("c[a]_one", &USUAL))]));
    project.load(&first, &full());
    project.load(&second, &all());
    let names = ["one", "two", "three"];
    let before = names.map(|name| project.model(name));

    let changed = |names: &[&str], skip: &str| {
        let (count, load) = reload_models_using(&project.resources, names.iter().copied(), |name| name == skip);
        finish(&load);
        count
    };
    assert_eq!(changed(&[], ""), 0);
    assert_eq!(changed(&["", "none"], ""), 0);
    assert_eq!(changed(&["C[a]_ONE"], "three"), 1);
    let is_new = |i: usize| !Arc::ptr_eq(&before[i], &project.model(names[i]));
    assert_eq!([0, 1, 2].map(is_new), [true, false, false]);
    assert!(project.model("one").data.is_some(), "the file isn't kept any more");
    assert_eq!(changed(&["C[A]_One"], ""), 2);
    assert_eq!([0, 1, 2].map(is_new), [true, false, true]);
    assert!(project.model("three").data.is_none());

    let asked: HashSet<String> = project.asked.lock().unwrap().drain(..).collect();
    assert_eq!(asked.len(), 3);
}

/// An object of a scene is there before its model, and follows what becomes of it
#[test]
fn an_object_shows_its_model_while_it_is_loaded() {
    let Some(project) = open(ProjectType::DS3) else { return };
    let view = ViewLayout::new(&project.scene).unwrap();
    let (sender, mut queue) = scene_changes();
    let meshes = MeshScene::new(&project.scene, &view, RenderSet::Scene, sender.clone());
    let handle = project.pool().find::<ModelResource>("c1234");
    let changes = Arc::new(AtomicU32::new(0));
    let counted = changes.clone();
    let proxy = MeshProxy::with_listener(&meshes, [MeshSource::resource(&handle)], MeshLook::default(), move || {
        counted.fetch_add(1, SeqCst);
    });
    assert!(proxy.parts(0).is_empty() && proxy.bounds().is_none() && !proxy.has_triangles());
    assert_eq!(handle.use_count(), 1);

    let mut scene = RenderScene::new();
    let mut settle = |proxy: &MeshProxy| {
        let end = Instant::now() + LONG;
        // In each frame the program sends off what has waited for a while
        project.scene.geometry.flush();
        while sender.waiting() > 0 || (proxy.has_triangles() && !proxy.is_complete()) {
            queue.run(&mut scene, &project.scene);
            assert!(Instant::now() < end, "the scene never settles");
            std::thread::sleep(Duration::from_millis(1));
        }
        scene.iter(RenderSet::Scene).count()
    };
    let file = project.put("chr/c1234.chrbnd", binder([("c1234.flver", model("C[A]_One", &USUAL))]));
    project.load(&file, &all());
    let first = proxy.parts(0);
    // Those that are opaque have a prepass too
    let there = settle(&proxy);
    let drawn = first.iter().filter(|part| !part.indices.is_empty()).count();
    assert!(drawn > 0 && (drawn + 1..=2 * drawn).contains(&there), "{there} for {drawn}");
    assert!(first.len() <= handle.get().unwrap().meshes.len());
    assert!(proxy.bounds().is_some());
    assert_eq!(changes.load(SeqCst), 1);

    // Another object of the same model has the same parts, and only those that it wants
    let other = MeshProxy::new(&meshes, [MeshSource::resource(&handle)], MeshLook::default());
    assert!(other.parts(0).iter().zip(&first).all(|(a, b)| Arc::ptr_eq(a, b)));
    assert_eq!(settle(&other), 2 * there);
    let number = first.iter().find(|part| !part.indices.is_empty()).unwrap().number;
    other.change_source(0, |source| source.filter.only = Some(number));
    assert_eq!(other.parts(0).len(), 1);
    assert!((there + 1..=there + 2).contains(&settle(&other)));
    drop(other);

    // It is another one after it was loaded again
    project.load(&file, &reload());
    assert_eq!(settle(&proxy), there);
    assert!(proxy.parts(0).iter().zip(&first).all(|(a, b)| !Arc::ptr_eq(a, b)));
    assert_eq!(changes.load(SeqCst), 2);

    project.pool().unload_container(&file);
    until("it is unloaded", || proxy.parts(0).is_empty());
    assert_eq!((settle(&proxy), changes.load(SeqCst)), (0, 3));
    project.load(&file, &all());
    assert_eq!(settle(&proxy), there);
    drop(proxy);
    assert_eq!(handle.use_count(), 0);
    let end = Instant::now() + LONG;
    while scene.iter(RenderSet::Scene).next().is_some() {
        queue.run(&mut scene, &project.scene);
        assert!(Instant::now() < end, "it never goes");
    }
}

#[test]
fn a_box_of_fog_follows_its_textures() {
    let Some(project) = open(ProjectType::DS3) else { return };
    let view = ViewLayout::new(&project.scene).unwrap();
    let (sender, mut queue) = scene_changes();
    let meshes = MeshScene::new(&project.scene, &view, RenderSet::Scene, sender);
    let shape = FogBox::shape(&project.scene).unwrap();
    project.scene.geometry.flush();
    let map = project.texture("tex_a");
    let settings = FogBoxSettings { noise_octaves: 5, max_sample_count: 0xF06, ..Default::default() };
    let look = FogBoxLook { settings, height_map: Some(map.clone()), ..Default::default() };
    let fog = FogBox::new(&meshes, &shape, look);
    assert_eq!(map.use_count(), 1);

    let mut scene = RenderScene::new();
    // Once the card has a record with these numbers for the two maps and the counts above
    let mut wait = |what: &str, maps: [u16; 2]| {
        let row = [maps[0].into(), maps[1].into(), 5, 0xF06].map(u32::to_le_bytes).concat();
        let end = Instant::now() + LONG;
        loop {
            queue.run(&mut scene, &project.scene);
            project.scene.update();
            let materials = project.scene.materials.buffer();
            let bytes = read_buffer(&project.gpu, &materials, 0..materials.size()).unwrap();
            if bytes.as_chunks::<16>().0.iter().any(|other| other[..] == row) {
                return scene.iter(RenderSet::Scene).count();
            }
            assert!(Instant::now() < end, "never: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    wait("it is there without a map", [0, 0]);
    let textures = project.put("chr/c1234.texbnd", binder([("c1234.tpf", tpf(&["tex_a", "tex_n"]))]));
    project.load(&textures, &all());
    let [height, color] = ["tex_a", "tex_n"].map(|name| project.number(name));
    wait("the height map arrives", [height, 0]);
    fog.change(|look| look.color_map = look.height_map.replace(project.texture("tex_n")));
    assert_eq!(wait("they change places", [color, height]), 1);
    fog.change(|look| look.height_map = None);
    wait("one goes", [0, height]);
    assert_eq!([map.use_count(), project.texture("tex_n").use_count()], [1, 0]);
    drop(fog);
    assert_eq!(map.use_count(), 0);
}
