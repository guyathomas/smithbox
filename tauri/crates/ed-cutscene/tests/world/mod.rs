//! A project with one of the small cutscenes of `tests/fixtures/cutscene_core`.
#![allow(dead_code, reason = "each test program uses a part of it")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_cutscene::core::bank::{self, CutsceneBank, CutsceneEditor};
use ed_cutscene::core::Content;
use ed_project::metadata_ui;
use sb_contract::*;
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_resources::animation_data::AnimationReader;
use sb_settings::Settings;
use serde_json::Value as Json;

pub const VIEW: u32 = 0;

pub fn fixture(name: &str) -> Vec<Json> {
    match fixture_value(name) {
        Json::Array(values) => values,
        value => panic!("{value}"),
    }
}

pub fn fixture_value(name: &str) -> Json {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cutscene_core").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

pub fn text(value: &Json) -> &str {
    value.as_str().unwrap()
}

pub fn list(value: &Json) -> &[Json] {
    value.as_array().unwrap()
}

pub fn game_of(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| game.folder() == name).unwrap()
}

pub fn name_of(path: &str) -> String {
    let (_, name) = path.rsplit_once('/').unwrap();
    name.split('.').next().unwrap().to_owned()
}

/// A project in a folder of its own, with the editor loaded.
pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
    /// The world that made the folder removes it.
    is_first: bool,
}

impl World {
    /// The files begin with `game/` or `project/`.
    pub fn new(game: ProjectType, files: &[(&str, &[u8])]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("cutscene-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        Self::in_folder(game, folder, true)
    }

    pub fn in_folder(game: ProjectType, folder: PathBuf, is_first: bool) -> Self {
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", sb_core::props::register);
        registry.module("ed-project/metadata_ui", metadata_ui::register);
        ed_cutscene::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        // The random edits make cutscenes that no game can play
        host.shared.update::<Settings, _>(|settings| settings.project.Project_Check_Files_On_Save = false);
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_cutscene_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder, is_first };
        metadata_ui::ProjectEditor.load(&world.cx()).unwrap();
        CutsceneEditor.load(&world.cx()).unwrap();
        world
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn open(&self, name: &str) -> DocId {
        let doc = self.read(|_, bank| bank.find(name).unwrap_or_else(|| panic!("no {name}")).doc);
        bank::open(&self.cx(), doc).unwrap();
        doc
    }

    pub fn project<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &CutsceneBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<CutsceneBank>()?))).unwrap()
    }

    pub fn content(&self, doc: DocId) -> Arc<Content> {
        self.read(|_, bank| bank.content(doc).unwrap().clone())
    }

    pub fn reader(&self) -> AnimationReader {
        self.read(|project, _| bank::animation_reader(project).unwrap())
    }

    pub fn undo(&self) -> bool {
        self.project(|project| project.undo(bank::history(VIEW))).unwrap().is_some()
    }

    pub fn redo(&self) -> bool {
        self.project(|project| project.redo(bank::history(VIEW))).unwrap().is_some()
    }

    pub fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| CutsceneEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    pub fn save(&self) -> SaveReport {
        CutsceneEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    pub fn try_call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }

    #[track_caller]
    pub fn call(&self, name: &str, args: Json) -> Json {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub fn try_task(&self, name: &str, args: Json) -> Result<Json> {
        let task = serde_json::from_value(self.try_call(name, args)?)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    #[track_caller]
    pub fn task(&self, name: &str, args: Json) -> Json {
        self.try_task(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub fn saved(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.folder.join("project").join(path)).ok()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if self.is_first {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }
}

pub fn world_of(case: &Json) -> (World, DocId) {
    let path = text(&case["Path"]);
    let world =
        World::new(game_of(text(&case["Game"])), &[(&format!("game/{path}"), &from_base64(text(&case["Data"])))]);
    let doc = world.open(&name_of(path));
    (world, doc)
}
