//! A project of small synthetic Elden Ring maps. Every test gets its own writable copy.
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use sb_contract::*;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde_json::{json, Value};

pub const MAP: &str = "m10_00_00_00";
pub const OTHER: &str = "m60_44_50_00";
pub const MSB: &[u8] =
    include_bytes!("../../../ed-map/tests/fixtures/page_project/project/map/mapstudio/m10_00_00_00.msb.dcx");

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    #[allow(dead_code)] // Some fixture suites only use with_project().
    pub fn new() -> Self {
        Self::with_project(ProjectType::ER, |_| {})
    }

    pub fn with_project(game: ProjectType, setup: impl FnOnce(&std::path::Path)) -> Self {
        let folder = std::env::temp_dir().join(format!("maptools-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::create_dir_all(folder.join("project/map/mapstudio")).unwrap();
        for map in [MAP, OTHER] {
            fs::write(folder.join(format!("project/map/mapstudio/{map}.msb.dcx")), MSB).unwrap();
        }
        setup(&folder.join("project"));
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
        registry.module("sb-core/props", sb_core::props::register);
        ed_map::register(&mut registry);
        ed_maptools::register(&mut registry);
        let host = Host::new(shared, registry);
        let id = host
            .add_project(|project| {
                project.parts.insert(model.files.clone());
                project.parts.insert(ed_preview::composition::CharacterFiles::default());
                project.parts.insert(model);
                Ok(())
            })
            .unwrap();
        let cx = TaskContext::detached(&host, Some(id));
        host.shared.editor("map").unwrap().clone().load(&cx).unwrap();
        Self { host, id, folder }
    }

    pub fn try_call(&self, name: &str, args: Value) -> Result<Value> {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { project: Some(self.id), name: name.into(), args })?;
        if kind == CommandKind::Task {
            let task = serde_json::from_str(&answer.into_json()?)?;
            answer = self.host.shared.tasks().wait(task)?;
        }
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }

    pub fn call(&self, name: &str, args: Value) -> Value {
        self.try_call(name, args).unwrap()
    }

    pub fn open(&self, maps: &[&str]) {
        self.call("map/load-all", json!({"view":0,"maps":maps,"preferred":null}));
        while let Some(task) = self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file")
        {
            self.host.shared.tasks().wait(task.id).unwrap();
        }
    }
}
impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
