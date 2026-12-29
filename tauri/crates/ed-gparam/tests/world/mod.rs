//! A made-up project for Sekiro, and the commands that the page has for it.

#![allow(dead_code, reason = "not every test uses all of it")]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_gparam::gparam_core::GparamEditor;
use sb_contract::*;
use sb_io::{Color, SoulsFile, Vector4};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Gparam, GparamVersion, Param};
use sb_settings::{GparamEditorSettings, Settings};
use serde_json::{json, Value as Json};

pub const MAP: &str = "param/drawparam/m11_00_0000.gparam.dcx";
pub const OWN: &str = "param/drawparam/m11_00_9999.gparam.dcx";

pub fn values<T: Clone>(values: &[(i32, f32, T)]) -> Vec<FieldValue<T>> {
    values.iter().map(|(id, time_of_day, value)| (*id, *time_of_day, value.clone())).map(value).collect()
}

pub fn value<T>((id, time_of_day, value): (i32, f32, T)) -> FieldValue<T> {
    FieldValue { id, time_of_day, value }
}

/// The sea with a switch, a float and nothing; then a group with colours that no annotation knows, and an empty one.
pub fn sample(version: GparamVersion) -> Gparam {
    let time = if version >= GparamVersion::V5 { 6.5 } else { 0.0 };
    let field = |key: &str, values| Field::new(key, key, values);
    let group = |key: &str, fields| Param { fields, key: key.to_owned(), name: key.to_owned(), comments: Vec::new() };
    let mut gparam = Gparam::new(version);
    gparam.wide_strings = true;
    let color = Vector4::new(0.5, 1.0, 0.0, 2.0);
    let bytes = Color { r: 10, g: 20, b: 30, a: 40 };
    gparam.params = vec![
        group(
            "SeaWave:Editor",
            vec![
                field("Sea Wave  Enable", FieldValues::Byte(values(&[(3, 0.0, 1), (4, 0.0, 0)]))),
                field("depth", FieldValues::Float(values(&[(3, 0.0, 1.5), (3, time, 2.5), (10, 0.0, 3.5)]))),
                field("none", FieldValues::Float(Vec::new())),
            ],
        ),
        group(
            "colors",
            vec![
                field("floats", FieldValues::Vec4(values(&[(0, 0.0, color)]))),
                field("bytes", FieldValues::Color(values(&[(0, 0.0, bytes)]))),
            ],
        ),
        group("empty", vec![field("nothing", FieldValues::Int(Vec::new()))]),
    ];
    gparam
}

/// [`MAP`] in the game, and a changed copy of it and [`OWN`] in the project.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let game = sample(GparamVersion::V5).to_bytes().unwrap();
    let mut changed = sample(GparamVersion::V5);
    changed.params[0].fields[1].values = FieldValues::Float(values(&[(3, 0.0, 9.0), (3, 6.5, 2.5), (10, 0.0, 3.5)]));
    let changed = changed.to_bytes().unwrap();
    vec![(format!("game/{MAP}"), game.clone()), (format!("project/{MAP}"), changed), (format!("project/{OWN}"), game)]
}

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    pub fn new() -> Self {
        Self::of(ProjectType::SDT, &files())
    }

    pub fn of(game: ProjectType, files: &[(String, Vec<u8>)]) -> Self {
        Self::create(game, files, false)
    }

    pub fn with_preview(game: ProjectType, files: &[(String, Vec<u8>)]) -> Self {
        Self::create(game, files, true)
    }

    fn create(game: ProjectType, files: &[(String, Vec<u8>)], preview: bool) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("gparam-ui-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        if preview {
            sb_render::register(&mut registry);
            registry.module("ed-map/scene", ed_map::scene::register);
        }
        ed_gparam::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_gparam_editor: true,
            enable_map_editor: preview,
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
        GparamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    pub fn settings(&self, change: impl FnOnce(&mut GparamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.gparam_editor));
    }

    pub fn try_call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    pub fn call(&self, name: &str, args: Json) -> Json {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error:?}"))
    }

    /// Runs a task to its end.
    pub fn run(&self, name: &str, args: Json) -> std::result::Result<Json, String> {
        let task = self.call(name, args);
        let start = Instant::now();
        loop {
            let result = self.call("task/result", json!({ "task": task }));
            match result["kind"].as_str().unwrap() {
                "Pending" => std::thread::sleep(Duration::from_millis(5)),
                "Done" => return Ok(result["result"].clone()),
                _ => return Err(result["error"]["message"].as_str().unwrap().to_owned()),
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{name} doesn't end");
        }
    }

    pub fn list(&self, name: &str, view: u32) -> Json {
        self.list_with(name, json!({ "view": view }))
    }

    pub fn list_with(&self, name: &str, args: Json) -> Json {
        let args = json!({ "source": format!("gparam/{name}"), "args": args });
        self.call("list/open", args)["list"].clone()
    }

    pub fn rows(&self, name: &str) -> Vec<Json> {
        self.rows_of(&self.list(name, 0))
    }

    pub fn rows_of(&self, list: &Json) -> Vec<Json> {
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 10_000 }));
        window["rows"].as_array().unwrap().clone()
    }

    /// One cell of each row.
    pub fn cells(&self, name: &str, cell: usize) -> Vec<String> {
        self.rows(name).iter().map(|row| row["cells"][cell].as_str().unwrap().to_owned()).collect()
    }

    /// Clicks on the row at this place of a list.
    pub fn select(&self, name: &str, at: usize, mode: &str) {
        let id = self.rows(name)[at]["id"].clone();
        let list = self.list(name, 0);
        self.call("list/select", json!({ "list": list, "rows": { "kind": "One", "id": id }, "mode": mode }));
    }

    /// Shows a file, a group and a field.
    pub fn show(&self, file: &str, group: usize, field: usize) {
        let name = file.rsplit('/').next().unwrap().split('.').next().unwrap();
        let at = self.cells("files", 2).iter().position(|other| other == name).unwrap();
        self.select("files", at, "Replace");
        self.run("gparam/view/open-file", json!({ "view": 0 })).unwrap();
        self.select("groups", group, "Replace");
        self.select("fields", field, "Replace");
    }

    pub fn panel(&self) -> Json {
        self.call("gparam/view", json!({ "view": 0 }))
    }

    pub fn info(&self) -> Json {
        self.call("gparam/field/info", json!({ "view": 0 }))
    }

    pub fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "gparam", "view": 0 }));
    }

    pub fn edit(&self, row: usize, edit: Json) -> Result<Json> {
        let row = self.rows("values")[row]["id"].clone();
        let target = json!({ "source": "gparam/value", "objects": [row] });
        let history = json!({ "editor": "gparam", "view": 0 });
        self.try_call("props/edit", json!({ "target": target, "history": history, "edit": edit }))
    }

    pub fn set(&self, row: usize, path: &str, text: Json) {
        self.edit(row, json!({ "kind": "Set", "path": path, "text": text })).unwrap();
    }

    /// The cells of each value from the ID on.
    pub fn values(&self) -> Vec<Vec<String>> {
        let cells = |row: &Json| serde_json::from_value::<Vec<String>>(row["cells"].clone()).unwrap()[1..].to_vec();
        self.rows("values").iter().map(cells).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
