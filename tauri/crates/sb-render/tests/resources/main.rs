//! Loads made-up containers from a project in a temporary folder. The kinds of resources that other packages bring are made of plain
//! text here. Every wait has an end, so that something that hangs fails.

mod compared;
mod missing;
mod more;

#[path = "../common/mod.rs"]
mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use common::{gpu, TestGpu};
use sb_assets::tpf::{Dds, PixelFormat, Texture, Tpf};
use sb_containers::binder::{BinderFile, FileFlags};
use sb_containers::{write_file, Bnd4, DcxType};
use sb_contract::{Descriptor, ProjectType};
use sb_project::locators::relative_path;
use sb_project::project_model::{new_descriptor, ProjectModel};
use sb_project::vfs::{english, VfsPath};
use sb_render::resources::*;
use sb_render::textures::{TableSizes, TextureKind, TextureResource, TextureTables};
use sb_settings::Settings;

/// Long enough for a busy machine
const LONG: Duration = Duration::from_secs(20);

struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Made of a file: `wait` before its text makes it take a while, `fail` and `panic` are what they say
struct Model(String);
struct Navmesh(String);
struct HavokNavmesh(String);
struct Collision {
    text: String,
    is_connection: bool,
    types: Option<Arc<String>>,
}

impl Resource for Model {
    const KIND: Kind = Kind::Model;
}

impl Resource for Collision {
    const KIND: Kind = Kind::Collision;
}

impl Resource for Navmesh {
    const KIND: Kind = Kind::Navmesh;
}

impl Resource for HavokNavmesh {
    const KIND: Kind = Kind::HavokNavmesh;
}

fn load_model(data: &[u8], context: &LoadContext) -> Result<Model, String> {
    let text = String::from_utf8(data.to_vec()).unwrap();
    match text.split(' ').next() {
        Some("fail") => return Err("it is damaged".to_owned()),
        Some("panic") => panic!("a loader that panics"),
        Some("wait") => std::thread::sleep(Duration::from_millis(50)),
        // The texture must still be asked for when the test looks
        Some("needs") => std::mem::forget(context.pool.find::<TextureResource>(&text[6..])),
        _ => {}
    }
    Ok(Model(text))
}

fn load_collision(data: &[u8], context: &LoadContext) -> Result<Collision, String> {
    let types = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    let types = context.compendium.as_ref().map(|compendium| compendium.parsed(types));
    Ok(Collision { text: text(data).unwrap(), is_connection: context.connect_collision, types })
}

fn text(data: &[u8]) -> Result<String, std::string::FromUtf8Error> {
    String::from_utf8(data.to_vec())
}

/// Dropped from the top, so the card goes last
struct Project {
    resources: Resources,
    tables: Arc<TextureTables>,
    settings: LoadSettings,
    project: ProjectModel,
    folder: TempFolder,
    _gpu: TestGpu,
}

fn open(game: ProjectType) -> Option<Project> {
    let gpu = gpu()?;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!("sb-render-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst));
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
    let sizes = TableSizes { textures: 200, cubes: 4, volumes: 4, fill_up: false };
    let tables = TextureTables::new(&gpu, sizes).unwrap();
    let settings = LoadSettings::of(&settings, game, "Additional");
    let loaders = Loaders::default().with(load_model).with(load_collision);
    let loaders = loaders.with(|data, _| text(data).map(Navmesh)).with(|data, _| text(data).map(HavokNavmesh));
    let resources = Resources::new(project.clone(), gpu.clone(), tables.clone(), loaders, settings.clone()).unwrap();
    Some(Project { resources, tables, settings, project, folder, _gpu: gpu })
}

impl Project {
    fn put(&self, path: &str, bytes: Vec<u8>) -> VfsPath {
        let file = self.folder.0.join("game").join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
        VfsPath::new(path).unwrap()
    }

    fn put_binder(&self, path: &str, files: &[(&str, &str)]) -> VfsPath {
        self.put(path, binder(files.iter().map(|(name, text)| (*name, text.as_bytes().to_vec()))))
    }

    fn pool(&self) -> &Pool {
        self.resources.default_pool()
    }

    fn model(&self, name: &str) -> Option<String> {
        self.pool().find::<Model>(name).get().map(|model| model.0.clone())
    }

    fn textures(&self) -> u32 {
        self.tables.stats(TextureKind::D2).taken
    }
}

fn binder<'a>(files: impl IntoIterator<Item = (&'a str, Vec<u8>)>) -> Vec<u8> {
    let file = |(id, (name, bytes)): (i32, (&str, Vec<u8>))| {
        BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), bytes)
    };
    write_file(&Bnd4 { files: (0..).zip(files).map(file).collect(), ..Default::default() }, DcxType::None).unwrap()
}

/// Of one level with 4 bytes for each pixel
fn texture(name: &str, size: i32) -> Texture {
    let dds = Dds {
        dw_width: size,
        dw_height: size,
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
    let bytes = dds.write(&vec![0x80; (size * size * 4) as usize]).unwrap().into();
    Texture { name: name.to_owned(), bytes, ..Default::default() }
}

fn tpf(textures: impl IntoIterator<Item = Texture>) -> Vec<u8> {
    write_file(&Tpf { textures: textures.into_iter().collect(), ..Default::default() }, DcxType::None).unwrap()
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

fn only(names: &[&str]) -> LoadOptions {
    LoadOptions { only: Some(names.iter().collect()), ..all() }
}

#[test]
fn the_first_container_wins_whatever_is_ready_first() {
    let Some(project) = open(ProjectType::ER) else { return };
    let first = project.put_binder("a.chrbnd", &[("N:\\A\\One.flver", "wait first"), ("one.flv", "wait later")]);
    let second = project.put_binder("b.chrbnd", &[("one.flver", "second"), ("two.flver", "two")]);
    finish(&project.pool().load_containers([&first, &second], &all()));
    assert_eq!(project.model("one").as_deref(), Some("wait first"));
    assert_eq!(project.model("TWO.flver.dcx").as_deref(), Some("two"));
    let source = project.pool().find::<Model>("one").source().unwrap();
    assert_eq!((source.name.as_str(), source.file_name(), source.order), ("one", "One.flver", 0));
    assert_eq!(project.pool().find::<Model>("two").source().unwrap().order, (1 << 32) | 1);
    assert!(project.pool().is_container_loaded(&first) && project.pool().is_container_loaded(&second));
    assert!(!project.resources.is_loading());
}

#[test]
fn a_load_joins_only_one_that_brings_what_it_wants() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "wait"), ("two.flver", "wait")]);
    let loads = [
        project.pool().load_container(&path, &only(&["one"])),
        project.pool().load_container(&path, &only(&["ONE.flver"])),
        project.pool().load_container(&path, &only(&["two"])),
    ];
    finish(&Load::all(loads));
    assert!(project.model("one").is_some() && project.model("two").is_some());
    assert!(!project.pool().is_container_loaded(&path), "only some names were loaded");
    finish(&project.pool().load_container(&path, &all()));
    assert!(project.pool().is_container_loaded(&path));
    assert!(project.pool().load_container(&path, &all()).is_finished());
}

#[test]
fn a_reload_replaces_and_a_second_load_does_not() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "old")]);
    finish(&project.pool().load_container(&path, &all()));
    // The entry comes later in the file now
    project.put_binder("a.chrbnd", &[("zero.flver", "zero"), ("one.flver", "new")]);
    finish(&project.pool().load_container(&path, &only(&["one"])));
    assert_eq!(project.model("one").as_deref(), Some("old"));
    finish(&project.pool().load_container(&path, &LoadOptions { reload: true, ..all() }));
    assert_eq!(project.model("one").as_deref(), Some("new"));
}

#[test]
fn what_is_damaged_is_left_out_and_the_rest_is_loaded() {
    let Some(project) = open(ProjectType::ER) else { return };
    let files =
        [("bad.tpf", "no TPF"), ("a.flver", "fail"), ("b.flver", "panic"), ("c.flver", "good"), ("d.anibnd", "x")];
    let path = project.put_binder("a.chrbnd", &files);
    let missing = VfsPath::new("none.chrbnd").unwrap();
    finish(&project.pool().load_containers([&missing, &path], &all()));
    assert_eq!((project.model("a"), project.model("b")), (None, None));
    assert_eq!(project.model("c").as_deref(), Some("good"));
    assert!(project.pool().is_container_loaded(&path) && !project.pool().is_container_loaded(&missing));
    assert_eq!(project.resources.loading_memory().now, 0);
}

#[test]
fn collision_gets_the_types_of_its_binder() {
    let Some(project) = open(ProjectType::ER) else { return };
    let files = [("h1.hkx", "one"), ("h2.hkx", "two"), ("m10.compendium", "types")];
    let path = project.put_binder("map/m10/h10.hkxbnd", &files);
    finish(&project.pool().load_container(&path, &LoadOptions { kinds: Kind::Collision.into(), ..all() }));
    let [one, two] = ["h1", "h2"].map(|name| project.pool().find::<Collision>(name).get().unwrap());
    assert_eq!((one.text.as_str(), two.text.as_str()), ("one", "two"));
    let types = [one.types.clone().unwrap(), two.types.clone().unwrap()];
    assert_eq!(*types[0], "types");
    assert!(Arc::ptr_eq(&types[0], &types[1]), "they were parsed twice");
}

#[test]
fn unloading_a_container_stops_its_load_and_not_a_later_one() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "wait"), ("two.flver", "wait")]);
    let load = project.pool().load_container(&path, &all());
    project.pool().unload_container(&path);
    finish(&load);
    assert!(project.model("one").is_none() && !project.pool().is_container_loaded(&path));
    let load = project.pool().load_container(&path, &all());
    finish(&load);
    assert!(project.model("one").is_some() && project.pool().is_container_loaded(&path));
    let one = project.pool().find::<Model>("one");
    let _use = one.acquire();
    project.pool().unload_container(&path);
    until("it is unloaded, though it is in use", || !one.is_loaded());
    assert!(!project.pool().is_container_loaded(&path));
}

#[test]
fn a_resource_goes_with_its_last_use_and_the_container_counts_as_incomplete() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "one"), ("two.flver", "two")]);
    let one = project.pool().find::<Model>("one");
    let (first, second) = (one.acquire(), one.acquire());
    finish(&project.pool().load_container(&path, &all()));
    drop(first);
    std::thread::sleep(Duration::from_millis(20));
    assert!(one.is_loaded());
    drop(second);
    until("it is unloaded", || !one.is_loaded());
    assert!(!project.pool().is_container_loaded(&path) && project.model("two").is_some());
    finish(&project.pool().load_container(&path, &all()));
    assert!(one.is_loaded() && project.pool().is_container_loaded(&path));
    project.resources.unload_unused();
    until("all is unloaded", || !one.is_loaded() && project.model("two").is_none());
}

#[test]
fn listeners_hear_what_happens_and_can_use_the_pool() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "one"), ("two.flver", "two")]);
    let (send, heard) = mpsc::channel();
    let one = project.pool().find::<Model>("one");
    let (pool, mut others) = (project.pool().clone(), Vec::new());
    let listener = one.listen(AccessLevel::Drawing, move |change| {
        let text = match change {
            Change::Loaded(model) => {
                let send = send.clone();
                let two = pool.find::<Model>("two");
                drop(two.acquire());
                others.push(two.listen(AccessLevel::Drawing, move |change| {
                    if let Change::Loaded(two) = change {
                        send.send(two.0.clone()).unwrap();
                    }
                }));
                model.0.clone()
            }
            Change::Unloaded => {
                others.clear();
                "gone".to_owned()
            }
        };
        send.send(text).unwrap();
    });
    let too_much = one.listen(AccessLevel::Full, |_| panic!("it has too little access for this one"));
    finish(&project.pool().load_container(&path, &all()));
    assert_eq!(heard.recv_timeout(LONG).unwrap(), "one");
    assert_eq!(heard.recv_timeout(LONG).unwrap(), "two");
    // One that is added later hears of it too
    let (late, heard_late) = mpsc::channel();
    let another = one.listen(AccessLevel::Drawing, move |_| late.send(()).unwrap());
    heard_late.recv_timeout(LONG).unwrap();
    drop(another);
    project.pool().unload_container(&path);
    assert_eq!(heard.recv_timeout(LONG).unwrap(), "gone");
    drop((listener, too_much));
    finish(&project.pool().load_container(&path, &all()));
    assert!(heard.try_recv().is_err() && heard_late.try_recv().is_err());
}

#[test]
fn a_loader_or_listener_that_waits_for_a_load_is_refused() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "one")]);
    let load = project.pool().load_container(&path, &all());
    let (send, answers) = mpsc::channel();
    let same = load.clone();
    let _listener = project.pool().find::<Model>("one").listen(AccessLevel::Drawing, move |_| {
        send.send(same.wait(LONG) == same.is_finished()).unwrap();
    });
    finish(&load);
    assert!(answers.recv_timeout(Duration::from_secs(5)).unwrap());
}

#[test]
fn textures_get_into_the_tables_and_out_with_nobody_drawing() {
    let Some(project) = open(ProjectType::ER) else { return };
    let before = project.textures();
    let budget = 100_000;
    project.resources.set_settings(LoadSettings { budget: Some(budget), ..project.settings.clone() });
    // Each is larger than all of the budget, so they go through one by one
    let names: Vec<_> = (0..12).map(|number| format!("t{number}")).collect();
    let packs = names.iter().map(|name| (format!("{name}.tpf"), tpf([texture(name, 256)])));
    let packs: Vec<_> = packs.collect();
    let path = project.put("a.texbnd", binder(packs.iter().map(|(name, bytes)| (name.as_str(), bytes.clone()))));
    let start = Instant::now();
    finish(&project.pool().load_container(&path, &all()));
    println!("12 textures one by one: {:?}", start.elapsed());
    assert_eq!(project.textures(), before + 12);
    let memory = project.resources.loading_memory();
    assert!(memory.peak < 2 * packs[0].1.len() as u64, "{memory:?}");
    until("the budget is given back", || project.resources.loading_memory().now == 0);

    let handle = project.pool().find::<TextureResource>("t3");
    let again = project.resources.read_texture(&handle).unwrap();
    assert_eq!(again.bytes, texture("t3", 256).bytes);
    drop(handle);
    project.pool().unload_container(&path);
    until("the textures are out of the tables", || project.textures() == before);
}

#[test]
fn everything_ends_when_the_project_is_closed_in_the_middle() {
    let Some(project) = open(ProjectType::ER) else { return };
    let files: Vec<_> = (0..100).map(|number| (format!("m{number}.flver"), b"wait".to_vec())).collect();
    let path = project.put("a.chrbnd", binder(files.iter().map(|(name, bytes)| (name.as_str(), bytes.clone()))));
    let ended = Arc::new(AtomicUsize::new(0));
    let load = project.pool().load_container(&path, &all());
    let missing = project.resources.load_missing_textures();
    for load in [&load, &missing] {
        let ended = ended.clone();
        load.when_finished(move || _ = ended.fetch_add(1, SeqCst));
    }
    let (first, pool) = (project.pool().find::<Model>("m0"), project.pool().clone());
    until("something is loaded", || first.is_loaded());
    let start = Instant::now();
    let Project { resources, tables, _gpu, folder, .. } = project;
    drop(resources);
    println!("closed in {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(4), "a thread was left behind");
    assert!(load.is_finished() && missing.is_finished() && !first.is_loaded());
    assert_eq!(ended.load(SeqCst), 2);
    assert!(pool.load_container(&path, &all()).is_finished() && pool.handles::<Model>().is_empty());
    drop((pool, tables, folder));
}

#[test]
fn a_pool_of_ones_own_stops_and_unloads_when_it_is_dropped() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "one")]);
    let pool = project.resources.new_pool("Preview", true);
    assert!(pool.is_models_only() && project.resources.pools().len() == 3);
    finish(&pool.load_container(&path, &all()));
    let one = pool.find::<Model>("one");
    assert!(one.is_loaded() && project.model("one").is_none());
    let load = pool.load_container(&path, &LoadOptions { reload: true, ..all() });
    drop(pool);
    finish(&load);
    until("it is unloaded", || !one.is_loaded());
    assert_eq!(project.resources.pools().len(), 2);
}

#[test]
fn missing_textures_are_loaded_from_where_their_names_say() {
    let Some(project) = open(ProjectType::ER) else { return };
    let before = project.textures();
    let own = project
        .put_binder("a.chrbnd", &[("one.flver", "needs aet001_002_a.tga"), ("two.flver", "needs nothing_like_it")]);
    let holder = relative_path(&project.project, "aet/aet001_002/tex").unwrap();
    project.put(holder.relative(), tpf([texture("aet001_002_a", 16), texture("aet001_002_b", 16)]));
    finish(&project.pool().load_container(&own, &all()));
    // The names only count while someone has asked for them
    let asked = project.pool().find::<TextureResource>("aet001_002_a");
    assert!(project.pool().requested::<TextureResource>().contains("aet001_002_a"));
    let load = project.resources.load_missing_textures();
    finish(&load);
    assert!(asked.is_loaded());
    assert_eq!(project.textures(), before + 1, "only what was asked for");
    assert!(!project.pool().is_container_loaded(&holder));
    finish(&project.resources.load_missing_textures());

    let off = MissingTextures { map_pieces: true, objects: false, characters: true };
    project.resources.set_settings(LoadSettings { missing_textures: off, ..project.settings.clone() });
    project.pool().unload_container(&holder);
    until("it is unloaded", || !asked.is_loaded());
    finish(&project.resources.load_missing_textures());
    assert!(!asked.is_loaded());
}

#[test]
fn the_progress_covers_a_session_and_ends_with_it() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "one"), ("two.flver", "fail")]);
    let (send, told) = mpsc::channel();
    project.resources.on_progress(move |progress| send.send(progress.clone()).unwrap());
    let session = project.resources.session("m10");
    assert!(project.resources.has_session());
    assert_eq!(project.resources.progress(), Progress::default(), "nothing is shown of a short load");
    project.resources.reserve("Collision");
    finish(&project.pool().load_container(&path, &LoadOptions { job: Some("Models".to_owned()), ..all() }));
    finish(&project.pool().load_container(&path, &LoadOptions { reload: true, hidden: true, ..all() }));
    project.resources.set_task_progress("Objects", 1, 3);
    let progress = told.recv_timeout(LONG).unwrap();
    let category =
        |name: &str, state, loaded, total| Category { name: name.to_owned(), state, loaded, total, is_estimate: false };
    let expected = [
        category("Collision", CategoryState::Waiting, 0, 0),
        category("Models", CategoryState::Done, 2, 2),
        category("Objects", CategoryState::Loading, 1, 3),
    ];
    assert_eq!((progress.session.as_deref(), progress.other_sessions), (Some("m10"), 0));
    assert_eq!(progress.categories, expected);
    drop(session);
    assert_eq!(told.recv_timeout(LONG).unwrap(), Progress::default());
}

#[test]
fn frames_are_drawn_while_textures_are_loaded() {
    let Some(project) = open(ProjectType::ER) else { return };
    let textures: Vec<_> = (0..60).map(|number| texture(&format!("t{number}"), 512)).collect();
    let path = project.put("a.tpf", tpf(textures));
    let load = project.pool().load_container(&path, &all());
    let (gpu, handle) = (&project._gpu, project.pool().find::<TextureResource>("t59"));
    let target = gpu.target(64, 64, sb_render::wgpu::TextureFormat::Rgba8Unorm);
    let (mut longest, mut frames) = (Duration::ZERO, 0);
    while !load.is_finished() {
        let start = Instant::now();
        project.tables.update();
        handle.get();
        let mut encoder = gpu.encoder();
        let view = target.create_view(&Default::default());
        let color = sb_render::wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: Default::default(),
        };
        let pass = sb_render::wgpu::RenderPassDescriptor { color_attachments: &[Some(color)], ..Default::default() };
        drop(encoder.begin_render_pass(&pass));
        gpu.submit(encoder);
        longest = longest.max(start.elapsed());
        frames += 1;
        assert!(frames < 1_000_000);
    }
    println!("{frames} frames, the longest took {longest:?}");
    assert!(handle.is_loaded());
}
