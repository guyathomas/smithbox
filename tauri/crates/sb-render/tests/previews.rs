//! Pictures of single models: a made-up project with characters is opened, and the previews draw them

mod common;

use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use common::{gpu, TestGpu};
use sb_assets::Flver2;
use sb_containers::binder::{BinderFile, FileFlags};
use sb_containers::{write_file, Bnd4, DcxType};
use sb_contract::{Descriptor, ProjectType, Shared};
use sb_io::{Reader, SoulsFile, Vector3, Writer};
use sb_project::project_model::{new_descriptor, ProjectModel};
use sb_project::vfs::english;
use sb_render::flver_model::ModelLoader;
use sb_render::mesh_proxies::{triangle_part, MeshSource};
use sb_render::previews::*;
use sb_render::resources::{LoadSettings, Loaders, Resources};
use sb_render::scene_core::SceneSizes;
use sb_render::textures::TableSizes;
use sb_render::viewport_host::Card;
use sb_settings::{Settings, ViewportSettings};
use serde_json::Value;

const LONG: Duration = Duration::from_secs(120);
const CASES: &str = include_str!("fixtures/flver_geometry/cases.jsonl");
const DATA: &[u8] = include_bytes!("fixtures/flver_geometry/data.bin");
const RED: [u8; 4] = [255, 0, 0, 255];

struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Dropped from the top, so the graphics card goes last
struct Project {
    previews: ModelPreviews,
    /// The ids of the models that have changed
    changed: mpsc::Receiver<String>,
    resources: Arc<Resources>,
    shared: Arc<Shared>,
    folder: TempFolder,
    _card: Arc<Card>,
    _gpu: TestGpu,
}

fn card(gpu: &TestGpu) -> Arc<Card> {
    let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 18, bones: 1 << 10, textures };
    Card::new(gpu, sizes).unwrap()
}

/// On a black background
fn settings() -> Settings {
    let mut settings = Settings::default();
    settings.viewport.Viewport_Bg_Color = sb_settings::Vector3::new(0.0, 0.0, 0.0);
    settings
}

fn open(name: &str) -> Option<Project> {
    let gpu = gpu()?;
    let folder = TempFolder(std::env::temp_dir().join(format!("sb-render-previews-{name}-{}", std::process::id())));
    for part in ["project", "game/chr"] {
        std::fs::create_dir_all(folder.0.join(part)).unwrap();
    }
    let descriptor = Descriptor {
        project_path: folder.0.join("project").display().to_string(),
        data_path: folder.0.join("game").display().to_string(),
        project_type: ProjectType::DS3,
        ..new_descriptor()
    };
    let settings = settings();
    let (project, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(())).unwrap();
    let card = card(&gpu);
    let models = ModelLoader::new(card.resources.clone(), ViewportSettings::default(), |_| None);
    let loaders = Loaders::default().with(move |data, context| models.load(data, context));
    let options = LoadSettings::of(&settings, ProjectType::DS3, "Additional");
    let tables = card.resources.textures.clone();
    let resources = Arc::new(Resources::new(project, gpu.clone(), tables, loaders, options).unwrap());
    let shared = Arc::<Shared>::default();
    shared.update(|all: &mut Settings| *all = settings);
    let (sender, changed) = mpsc::channel();
    let tell = move |model: &PreviewModel| _ = sender.send(model.id.clone());
    let previews = ModelPreviews::new(&shared, &card, &resources, tell).unwrap();
    Some(Project { previews, changed, resources, shared, folder, _card: card, _gpu: gpu })
}

impl Project {
    /// A character of random triangles that are moved to one side, so that others look different
    fn put(&self, id: &str, by: f32) {
        let case = CASES.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
        let case = case.into_iter().find(|case| case["Game"] == "DS3").unwrap();
        let [start, length] = [0, 1].map(|i| case["File"][i].as_u64().unwrap() as usize);
        let mut model = Flver2::read_from(&mut Reader::new(false, &DATA[start..][..length])).unwrap();
        for mesh in &mut model.meshes {
            for (number, vertex) in mesh.vertices.iter_mut().enumerate() {
                let angle = number as f32 * 2.4;
                vertex.position = Vector3::new(angle.sin(), angle.cos() * by, (number % 3) as f32 * 0.3);
            }
        }
        let mut writer = Writer::new(false);
        model.write_to(&mut writer).unwrap();
        // The other one isn't drawn
        let bytes = writer.finish().unwrap();
        let files = [format!("{id}.flver"), "other.flver".to_owned()].map(|name| (name, bytes.clone()));
        let files =
            (0..).zip(files).map(|(id, (name, bytes))| BinderFile::new(FileFlags::FLAG1, id, Some(name), bytes));
        let binder = Bnd4 { files: files.collect(), ..Default::default() };
        let bytes = write_file(&binder, DcxType::None).unwrap();
        std::fs::write(self.folder.0.join(format!("game/chr/{id}.chrbnd.dcx")), bytes).unwrap();
    }

    fn next(&self) -> String {
        self.changed.recv_timeout(LONG).expect("no picture comes")
    }
}

fn character(id: &str) -> PreviewModel {
    PreviewModel { id: id.to_owned(), kind: ModelKind::Character, map: String::new() }
}

fn lit(picture: &Picture) -> usize {
    picture.rgba.as_chunks::<4>().0.iter().filter(|pixel| pixel[..3] != [0; 3]).count()
}

fn decode(state: PreviewState) -> Picture {
    let PreviewState::Ready(png) = state else { panic!("there is no picture: {state:?}") };
    let mut reader = png::Decoder::new(std::io::Cursor::new(&png[..])).read_info().unwrap();
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    reader.next_frame(&mut rgba).unwrap();
    Picture { width: SIZE, height: SIZE, rgba }
}

#[test]
fn what_is_shown_gets_a_picture() {
    let Some(project) = open("shown") else { return };
    let previews = &project.previews;
    (0..4).for_each(|number| project.put(&format!("c100{number}"), 0.5 + number as f32));
    std::fs::write(project.folder.0.join("game/chr/c2000.chrbnd.dcx"), b"no model").unwrap();
    assert_eq!(previews.get(&character("c1000")), PreviewState::Pending);

    let shown = ["c1000", "c9999", "c1001", "c2000", "c1002"];
    previews.show(shown.map(character).to_vec());
    assert_eq!(shown.map(|_| project.next()), shown);
    let first = decode(previews.get(&character("C1000")));
    assert!(lit(&first) > 100, "{}", lit(&first));
    let second = decode(previews.get(&character("c1001")));
    assert!(lit(&second) > 100 && first != second);
    for id in ["c9999", "c2000"] {
        assert!(matches!(previews.get(&character(id)), PreviewState::Unavailable(_)), "{id}");
    }

    // Nothing stays loaded
    let pool = project.resources.pools().into_iter().find(|pool| pool.name() == "model preview").unwrap();
    assert!(pool.entries().iter().all(|entry| entry.access.is_none()));

    // What was drawn stays while other models are shown, and nothing is drawn again
    previews.show(["c1003", "c1000"].map(character).to_vec());
    assert_eq!(project.next(), "c1003");
    assert_eq!(decode(previews.get(&character("c1000"))), first);

    // One that wasn't there can be tried again
    project.put("c9999", 2.0);
    previews.show(vec![character("c9999")]);
    previews.clear();
    assert_eq!(project.next(), "c9999");
    assert!(lit(&decode(previews.get(&character("c9999")))) > 100);
    assert_eq!(previews.get(&character("c1000")), PreviewState::Pending);
    assert!(project.changed.try_recv().is_err());
}

#[test]
fn pictures_are_taken_before_others_and_answer_in_any_case() {
    let Some(project) = open("taken") else { return };
    ["c1000", "c1001"].iter().for_each(|id| project.put(id, 1.5));
    // How a viewport is drawn has nothing to do with it
    project.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Render_Mode = 1;
        settings.viewport.Viewport_Wireframe_Enable = true;
    });
    let (sender, receiver) = mpsc::channel();
    let take = |previews: &ModelPreviews, id: &str| {
        let sender = sender.clone();
        previews.take(character(id), move |picture| sender.send(picture).unwrap());
    };
    take(&project.previews, "c1000");
    let taken = receiver.recv_timeout(LONG).unwrap().unwrap();
    assert_eq!([taken.width, taken.height], [SIZE; 2]);
    assert_eq!(project.previews.get(&character("c1000")), PreviewState::Pending);
    take(&project.previews, "c1234");
    assert!(receiver.recv_timeout(LONG).unwrap().unwrap_err().contains("c1234"));

    project.previews.show(vec![character("c1000")]);
    assert_eq!(project.next(), "c1000");
    assert_eq!(decode(project.previews.get(&character("c1000"))), taken);

    (0..5).for_each(|_| take(&project.previews, "c1001"));
    let Project { previews, .. } = project;
    drop(previews);
    // Also those that nobody draws any more
    (0..5).for_each(|_| _ = receiver.recv_timeout(LONG).unwrap());
}

#[test]
fn what_was_made_is_drawn_too() {
    let Some(gpu) = gpu() else { return };
    let card = card(&gpu);
    let mut studio = Studio::new(&card.resources, &card.layout).unwrap();
    let settings = settings();
    let mut draw = |points: &[Vector3], angle| {
        let part = triangle_part(&card.resources, points, &[0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2], RED).unwrap();
        studio.draw(MeshSource::parts([part]), angle, &settings.viewport, LONG, &|| false)
    };
    let square = |size: f32| {
        [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]].map(|[x, z]| Vector3::new(x * size, 0.0, z * size))
    };
    let [small, large] = [1.0, 500.0].map(|size| draw(&square(size), MESH_ANGLE).unwrap());
    // It fills the picture whatever its size, without touching the sides
    let count = lit(&small);
    assert!(count > 5000 && count.abs_diff(lit(&large)) < 50, "{count} {}", lit(&large));
    let side = SIZE as usize;
    let pixels = small.rgba.as_chunks::<4>().0;
    assert!(pixels.iter().enumerate().all(|(place, pixel)| {
        let (x, y) = (place % side, place / side);
        pixel[..3] == [0; 3] || [x, y].iter().all(|at| (1..side - 1).contains(at))
    }));
    let middle = pixels[side * side / 2 + side / 2];
    assert!(middle[0] > middle[1], "{middle:?}");
    // From the angle of models less of it is seen, and nothing is left of the one before
    assert!(lit(&draw(&square(1.0), MODEL_ANGLE).unwrap()) < count);

    let point = [Vector3::ONE; 4];
    assert!(matches!(draw(&point, MESH_ANGLE), Err(StudioError::Empty)));
}
