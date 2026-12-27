//! Animations, pictures and recorded cameras of a made-up project

mod animations;
mod camera_clips;
mod models;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sb_contract::{Answer, Call, Descriptor, Event, Host, ProjectId, ProjectType, Registry, Shared};
use sb_project::project_model::{new_descriptor, ProjectModel};
use sb_project::vfs::english;
use sb_render::gpu_core::{Gpu, GpuError, GpuOptions};
use sb_render::scene_core::SceneSizes;
use sb_render::textures::TableSizes;
use sb_render::viewport_host::{Card, Graphics};
use sb_settings::Settings;
use serde_json::Value;

const LONG: Duration = Duration::from_secs(120);

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-preview/animations", ed_preview::animations::register);
    sb_contract::assert_bindings("ed-preview/model_previews", ed_preview::model_previews::register);
}

/// A card for one test. The validation layers can crash when two are there at a time.
struct TestGpu(Arc<Gpu>, #[allow(dead_code)] MutexGuard<'static, ()>);

/// `None`, and the test is to be left out, where there is no card at all. With `SMITHBOX_REQUIRE_GPU`, as in CI, it fails.
fn gpu() -> Option<TestGpu> {
    static ALONE: Mutex<()> = Mutex::new(());
    let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let opened: Result<_, GpuError> = Gpu::open(GpuOptions { validation: true, ..Default::default() });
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

struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-preview-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst));
        let folder = Self(std::env::temp_dir().join(name));
        std::fs::create_dir_all(&folder.0).unwrap();
        folder
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture_of(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-resources/tests/fixtures/animation_data").join(name);
    std::fs::read(path).unwrap()
}

/// A game folder of Elden Ring with a few models
struct World {
    host: Arc<Host>,
    project: ProjectId,
    model: ProjectModel,
    /// How often the page was told of pictures and of animations
    events: Arc<[AtomicU32; 2]>,
    _folder: TempFolder,
    /// Last, so that all that uses it is gone when it is looked at
    _gpu: TestGpu,
}

impl World {
    /// `None` without a graphics card
    fn new(files: &[(&str, &str)]) -> Option<Self> {
        let gpu = gpu()?;
        let folder = TempFolder::new();
        std::fs::create_dir_all(folder.0.join("project")).unwrap();
        for (path, fixture) in files {
            let path = folder.0.join("game").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, fixture_of(fixture)).unwrap();
        }
        let shared = Shared::default();
        let mut registry = Registry::default();
        ed_preview::register(&mut registry);
        sb_render::register(&mut registry);
        let host = Host::new(shared, registry);
        let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
        let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 18, bones: 1 << 16, textures };
        host.shared.get::<Graphics>().set(&host.shared, Card::new(&gpu.0, sizes).unwrap());

        let descriptor = Descriptor {
            project_path: folder.0.join("project").display().to_string(),
            data_path: folder.0.join("game").display().to_string(),
            project_type: ProjectType::ER,
            ..new_descriptor()
        };
        let (model, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
        let part = model.clone();
        let extensions: Vec<_> = host.shared.services::<dyn sb_contract::services::ProjectExtension>();
        let project = host
            .add_project(|project| {
                project.parts.insert(part);
                extensions.iter().try_for_each(|extension| extension.opened(&host, project))
            })
            .unwrap();
        let events = Arc::<[AtomicU32; 2]>::default();
        let counted = events.clone();
        host.subscribe(Arc::new(move |event: &Event| {
            let kind = match event {
                Event::PreviewsChanged(_) => 0,
                Event::ViewportChanged(_) => 1,
                _ => return,
            };
            counted[kind].fetch_add(1, SeqCst);
        }));
        Some(Self { host, project, model, events, _folder: folder, _gpu: gpu })
    }

    fn answer(&self, name: &str, of_project: bool, args: Value) -> sb_contract::Result<Answer> {
        self.host.call(Call { name: name.to_owned(), project: of_project.then_some(self.project), args })
    }

    /// What a task has found
    fn finish(&self, name: &str, args: Value) -> Value {
        let id = serde_json::from_value(self.call(name, true, args)).unwrap();
        serde_json::from_str(&self.host.shared.tasks().wait(id).unwrap().into_json().unwrap()).unwrap()
    }

    fn call(&self, name: &str, of_project: bool, args: Value) -> Value {
        match self.answer(name, of_project, args).unwrap() {
            Answer::Json(text) => serde_json::from_str(&text).unwrap(),
            _ => panic!("{name} answers with bytes"),
        }
    }
}

#[track_caller]
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + LONG;
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
