//! Companion bank integration through the normal map open, field edit, undo and save paths.
#[path = "companion/connections.rs"]
mod connections;
#[path = "companion/legacy.rs"]
mod legacy;
#[path = "companion/markings.rs"]
mod markings;
#[path = "companion/navigation.rs"]
mod navigation;
#[path = "companion/objects.rs"]
mod objects;
#[path = "companion/parity.rs"]
mod parity;

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/companion", ed_map::companion::register);
}

use ed_map::session::*;
use ed_param::bank::ParamBanks;
use sb_contract::*;
use sb_edit::Edit;
use sb_fields::Value;
use sb_maps::read::MapFile;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        Arc,
    },
};

const MAP: &str = "m10_00_00_00";

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(game: ProjectType, maps: &[&str], mut files: Vec<(String, Vec<u8>)>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder =
            std::env::temp_dir().join(format!("map-companion-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        fs::create_dir_all(folder.join("project")).unwrap();
        for name in maps {
            let path = match game {
                ProjectType::DES | ProjectType::DS2 | ProjectType::DS2S => format!("map/{name}/{name}.msb"),
                ProjectType::DS1 | ProjectType::DS1R => format!("map/MapStudio/{name}.msb"),
                _ => format!("map/mapstudio/{name}.msb.dcx"),
            };
            if !files.iter().any(|(file, _)| *file == path) {
                files.push((path, MapFile::new(game).unwrap().to_bytes().unwrap()));
            }
        }
        for (path, bytes) in files {
            // The game file dictionary does not describe our synthetic maps. Discover them
            // through a project copy, keeping the original for comparisons against vanilla.
            for dir in ["project", "game"] {
                let path = folder.join(dir).join(path.trim_start_matches('/'));
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, &bytes).unwrap();
            }
        }
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Descriptor::default()
        };
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &sb_project::vfs::english(), |_| Ok(()))
            .unwrap()
            .0;
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_map::register(&mut registry);
        let host = Host::new(shared, registry);
        let id = host
            .add_project(|project| {
                project.parts.insert(model.files.clone());
                project.parts.insert(model);
                project.parts.insert(ParamBanks::default());
                Ok(())
            })
            .unwrap();
        let world = Self { host, id, folder };
        world.host.shared.editor("map").unwrap().clone().load(&world.cx()).unwrap();
        for map in maps {
            world.open(map);
        }
        world
    }

    fn open(&self, name: &str) {
        self.edit(|project| load_map(project, 0, name, LoadOptions { select: false, at_once: true }));
        let tasks = self.host.shared.tasks();
        while let Some(task) = tasks.list().into_iter().find(|t| t.command == "map/load-file") {
            tasks.wait(task.id).unwrap();
        }
        self.map(name, |_, _| ());
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }
    fn edit<T>(&self, action: impl FnOnce(&mut Project) -> Result<T>) -> T {
        self.host.edit_project(self.id, action).unwrap()
    }
    fn map<T>(&self, name: &str, action: impl FnOnce(&Project, &OpenMap) -> T) -> T {
        self.host
            .read_project(self.id, |p| {
                let map = p.parts.get::<MapSession>()?.find(name).unwrap();
                Ok(action(p, map))
            })
            .unwrap()
    }
    fn set(&self, name: &str, kind: EntityKind, field: &str, value: impl Into<Value>) {
        let id = self.map(name, |_, m| m.of_kind(kind).next().unwrap_or_else(|| panic!("No {kind:?} in {name}")).0);
        self.edit(|p| ed_map::actions::set_field(p, &[id], &field.parse().unwrap(), &value.into())?.unwrap().run(p));
    }
    fn undo(&self) {
        assert!(self.edit(|p| p.undo(history(0))).is_some())
    }
    fn save(&self) {
        let report = save_maps(&self.cx(), None).unwrap();
        assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
    }
    fn outside_change_conflicts(&self, path: &str) {
        let original = self.bytes(path);
        let project = self.folder.join("project").join(path.trim_start_matches('/'));
        // Even a trailing byte ignored by a reader must prevent an undo from removing this file.
        let mut other = original.clone();
        other.push(42);
        fs::write(&project, &other).unwrap();
        let report = save_maps(&self.cx(), None).unwrap();
        assert_eq!(report.failed.len(), 1, "{report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(self.bytes(path), other);
        fs::write(project, original).unwrap();
    }
    fn bytes(&self, path: &str) -> Vec<u8> {
        let path = self.folder.join("project").join(path.trim_start_matches('/'));
        fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }
}
impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
