//! Loads collision and navmeshes through the pools and draws them. Their vertices and colours are compared with the C# in
//! `src/collision/parity_tests.rs`.

mod common;
#[path = "common/stage.rs"]
mod stage;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::gpu;
use sb_contract::{Descriptor, ProjectType};
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::{SoulsFile, Vector3, Writer};
use sb_nav::nvm::{triangle_flags, Nvm, Triangle};
use sb_project::project_model::{new_descriptor, ProjectModel};
use sb_project::vfs::{english, VfsPath};
use sb_render::collision::{is_see_through, CollisionLoader, CollisionResource, HavokNavmeshResource, NavmeshResource};
use sb_render::gpu_core::Gpu;
use sb_render::mesh_proxies::{HasMeshes, MeshLook, MeshOptions, MeshProxy, MeshSource};
use sb_render::resources::*;
use sb_render::scene_core::{DrawOrder, RenderSet, SelectableId};
use sb_settings::{Settings, ViewportSettings};
use stage::{Stage, BLACK};

const LONG: Duration = Duration::from_secs(20);

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Dropped from the top, so the stage goes last
struct Project {
    resources: Resources,
    loader: Arc<CollisionLoader>,
    folder: Folder,
    stage: Stage,
}

fn open(gpu: &Arc<Gpu>, game: ProjectType, settings: ViewportSettings) -> Project {
    let folder = Folder(std::env::temp_dir().join(format!("sb-render-collision-{}-{game}", std::process::id())));
    for part in ["project", "game"] {
        std::fs::create_dir_all(folder.0.join(part)).unwrap();
    }
    let descriptor = Descriptor {
        project_path: folder.0.join("project").display().to_string(),
        data_path: folder.0.join("game").display().to_string(),
        project_type: game,
        ..new_descriptor()
    };
    let (project, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
    let stage = Stage::new(gpu, RenderSet::Scene);
    let loader = Arc::new(CollisionLoader::new(stage.resources.clone(), settings));
    let loaders = loader.add_to(Loaders::default());
    let settings = LoadSettings::of(&Settings::default(), game, "Additional");
    let resources = Resources::new(project, gpu.clone(), stage.resources.textures.clone(), loaders, settings).unwrap();
    Project { resources, loader, folder, stage }
}

impl Project {
    /// Loads a file that isn't in a binder
    fn load(&self, path: &str, bytes: &[u8], options: &LoadOptions) {
        let file = self.folder.0.join("game").join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
        let load = self.resources.default_pool().load_container(VfsPath::new(path).unwrap(), options);
        until("it is loaded", || load.is_finished());
    }
}

#[track_caller]
fn until(what: &str, is_so: impl Fn() -> bool) {
    let end = Instant::now() + LONG;
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn fixture(path: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../sb-hkgeom/tests/fixtures/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn read(game: &str, bytes: &[u8]) -> HavokDocument {
    HavokDocument::read(bytes, HavokProfile::from_game(game).unwrap(), None).unwrap()
}

/// A blue gate that covers everything, and a red triangle behind it
fn two_triangles() -> Vec<u8> {
    let corners = |z| [(-1.0, -1.0), (3.0, -1.0), (-1.0, 3.0)].map(|(x, y)| Vector3::new(x, y, z));
    let triangle = |first: i32, flags| Triangle {
        vertex_index1: first,
        vertex_index2: first + 1,
        vertex_index3: first + 2,
        flags,
        ..Default::default()
    };
    let nvm = Nvm {
        vertices: [corners(0.8), corners(0.2)].concat(),
        triangles: vec![triangle(0, triangle_flags::GATE), triangle(3, 0)],
        ..Default::default()
    };
    let mut writer = Writer::new(false);
    nvm.write_to(&mut writer).unwrap();
    writer.finish().unwrap()
}

#[test]
fn a_navmesh_can_be_seen_through() {
    let Some(gpu) = gpu() else { return };
    let mut settings = ViewportSettings {
        Viewport_Navmesh_Color: sb_settings::Vector3::new(255.0, 0.0, 0.0),
        Viewport_Navmesh_Gate_Color: sb_settings::Vector3::new(0.0, 0.0, 255.0),
        ..Default::default()
    };
    let mut project = open(&gpu, ProjectType::DS1R, settings.clone());
    let handle = project.resources.default_pool().find::<NavmeshResource>("n0000b0a10");
    let meshes = project.stage.meshes.clone();
    // It waits for the file
    let proxy = MeshProxy::new(
        &meshes,
        [MeshSource::resource(&handle)],
        MeshLook { selects: Some(SelectableId(7)), ..Default::default() },
    );
    project.load("map/n0000B0A10.nvm", &two_triangles(), &LoadOptions::default());
    project.stage.resources.geometry.flush();
    project.stage.until("it is there", |scene| proxy.is_complete() && scene.iter(RenderSet::Scene).count() == 1);
    assert_eq!(project.stage.pick(10, 10), Some(7));

    let [red, _, blue] = project.stage.draw().at(10, 10);
    assert!(red < 60 && blue > 100, "{red} {blue}");

    settings.Viewport_Collision_Opacity = 0.5;
    assert!(is_see_through(&settings, ProjectType::DS1R));
    project.stage.settings.Viewport_Collision_Opacity = 0.5;
    meshes.set_options(MeshOptions { see_through_collision: true, ..Default::default() });
    project.stage.until("it is blended", |scene| {
        scene.iter(RenderSet::Scene).all(|(_, mesh)| mesh.order == DrawOrder::Transparent)
    });
    let [red, _, blue] = project.stage.draw().at(10, 10);
    assert!(red > 60 && blue > 60, "{red} {blue}");

    assert!(handle.get().unwrap().nvm.is_none());
    drop(proxy);
    project.stage.until("it is gone", |scene| scene.iter(RenderSet::Scene).count() == 0);
    assert_eq!(project.stage.count(RenderSet::Scene), 0);
    assert_eq!(project.stage.draw().at(10, 10), BLACK);
}

#[test]
fn edited_collision_takes_the_place_of_the_loaded_one() {
    let Some(gpu) = gpu() else { return };
    let project = open(&gpu, ProjectType::DS3, ViewportSettings::default());
    let handle = project.resources.default_pool().find::<CollisionResource>("h0000b0a10");
    let (heard, changes) = std::sync::mpsc::channel();
    let _listener = handle.listen(AccessLevel::Drawing, move |change| {
        if let Change::Loaded(resource) = change {
            heard.send(resource.parts().len()).unwrap();
        }
    });
    let other = fixture("collision/ds3_1.hkx");
    // Nothing is there to be replaced
    project.loader.show_edited(&handle, read("DS3", &other)).unwrap();

    let options = LoadOptions { access: AccessLevel::Full, ..Default::default() };
    project.load("map/h0000B0A10.hkx", &fixture("collision/ds3_0.hkx"), &options);
    let before = handle.get().unwrap();
    assert!(before.document.is_some());
    assert_eq!(changes.recv_timeout(LONG).unwrap(), before.parts().len());

    project.loader.show_edited(&handle, read("DS3", &other)).unwrap();
    let count = changes.recv_timeout(LONG).unwrap();
    let after = handle.get().unwrap();
    assert_eq!(count, after.parts().len());
    assert_ne!(after.bounds, before.bounds);
    assert!(after.document.is_some());
    assert!(changes.try_recv().is_err());
}

#[test]
fn a_navmesh_is_drawn_with_its_cost_graph() {
    let Some(gpu) = gpu() else { return };
    let project = open(&gpu, ProjectType::ER, ViewportSettings::default());
    let handle = project.resources.default_pool().find::<HavokNavmeshResource>("n0000b0a10");
    let options = LoadOptions { kinds: Kind::HavokNavmesh.into(), ..Default::default() };
    project.load("map/nav/n0000B0A10.hkx", &fixture("nav/er.hkx"), &options);
    let navmesh = handle.get().unwrap();
    assert_eq!((navmesh.parts().len(), navmesh.document.is_none()), (2, true));

    project.loader.show_edited_navmesh(&handle, read("AC6", &fixture("nav/ac6.hkx")), ProjectType::ER).unwrap();
    until("the edited one is there", || handle.get().is_some_and(|now| now.bounds != navmesh.bounds));
    // A file that can't be read leaves nothing
    project.load("map/nav/n1.hkx", b"nothing", &options);
    assert!(!project.resources.default_pool().find::<HavokNavmeshResource>("n1").is_loaded());
}
