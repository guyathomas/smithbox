//! A made-up project for Dark Souls III, and what the page asks for.
#![allow(dead_code)] // Each of the tests uses a part of it

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::fmg::{Entry, Fmg, FmgVersion};
use sb_settings::{Settings, TextEditorSettings};
use serde_json::{json, Value as Json};

pub const NEWEST: &str = "msg/engus/item_dlc2.msgbnd.dcx";
pub const OLDER: &str = "msg/engus/item_dlc1.msgbnd.dcx";
pub const FRENCH: &str = "msg/frafr/item_dlc2.msgbnd.dcx";

pub type Texts<'a> = &'a [(i32, Option<&'a str>)];

pub fn container(fmgs: &[(i32, &str, Texts)]) -> Vec<u8> {
    let file = |(id, name, texts): &(i32, &str, Texts)| {
        let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
        fmg.entries = texts.iter().map(|(id, text)| Entry { id: *id, text: text.map(str::to_owned) }).collect();
        BinderFile {
            id: *id,
            name: Some(format!(r"N:\FDP\data\INTERROOT_win64\msg\engUS\{name}.fmg")),
            bytes: fmg.to_bytes().unwrap(),
            ..BinderFile::default()
        }
    };
    // The default is the time
    let version = "07D7R6".to_owned();
    Bnd4 { files: fmgs.iter().map(file).collect(), version, ..Bnd4::default() }.to_bytes().unwrap()
}

/// Goods and weapons with what belongs to them. In the project one is changed, one is new and one is deleted.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let goods: Texts = &[(5, Some("Soul"))];
    let summaries: Texts = &[(1, Some("A small blade")), (2, Some("A long blade"))];
    let descriptions: Texts = &[(1, Some("Found in\nthe <font color=\"#ff0000\">fire</font>."))];
    let game: Texts = &[(1, Some("Dagger")), (2, Some("Sword")), (3, None), (4, Some("Axe")), (1000, Some("Up\nDown"))];
    let own: Texts =
        &[(1, Some("Dagger")), (2, Some("Blade")), (3, None), (7, Some("New Blade")), (1000, Some("Up\nDown"))];
    let of = |weapons| {
        container(&[
            (10, "アイテム名", goods),
            (11, "武器名", weapons),
            (21, "武器うんちく", summaries),
            (25, "武器説明", descriptions),
        ])
    };
    let french = container(&[(11, "武器名", &[(1, Some("Dague"))])]);
    vec![
        (format!("game/{OLDER}"), container(&[(11, "武器名", &[(1, Some("Old")), (77, Some("Only here"))])])),
        (format!("game/{NEWEST}"), of(game)),
        (format!("game/{FRENCH}"), french),
        (format!("project/{NEWEST}"), of(own)),
        (format!("mod/{NEWEST}"), of_mod()),
    ]
}

/// What another mod made of the same game: 1 and 2 are changed, 4 is as in the game, 8 is new and 1000 is deleted. It has an FMG
/// that the project doesn't have.
pub fn of_mod() -> Vec<u8> {
    let weapons: Texts = &[(1, Some("Knife")), (2, Some("Claymore")), (3, None), (4, Some("Axe")), (8, Some("Bow"))];
    container(&[(11, "武器名", weapons), (99, "New", &[(1, Some("Nowhere"))])])
}

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("text-ui-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files() {
            fs::create_dir_all(folder.join(&path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_text::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::DS3,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_text_editor: true,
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
        ed_text::text_core::load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    /// The weapons of the newest container.
    pub fn weapons() -> Self {
        let world = Self::new();
        world.open("item_dlc2", "English");
        world.show_file(11);
        world
    }

    pub fn settings(&self, change: impl FnOnce(&mut TextEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.text_editor));
    }

    pub fn try_call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    pub fn call(&self, name: &str, args: Json) -> Json {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error:?}"))
    }

    pub fn of_view(&self, name: &str) -> Json {
        self.call(name, json!({ "view": 0 }))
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

    pub fn containers(&self) -> Vec<Json> {
        let languages = self.of_view("text/view/containers")["languages"].as_array().unwrap().clone();
        let folders = languages.iter().flat_map(|language| language["folders"].as_array().unwrap().clone());
        folders.flat_map(|folder| folder["rows"].as_array().unwrap().clone()).collect()
    }

    pub fn open(&self, name: &str, language: &str) {
        let is_it = |row: &&Json| row["info"]["name"] == name && row["info"]["language"] == language;
        let container = self.containers().iter().find(is_it).unwrap()["info"]["container"].clone();
        self.call("text/view/select-container", json!({ "view": 0, "container": container }));
        self.run("text/view/open-container", json!({ "view": 0 })).unwrap();
    }

    pub fn sections(&self) -> Vec<(Json, Vec<String>)> {
        let sections = self.of_view("text/view/files")["sections"].as_array().unwrap().clone();
        let labels = |section: &Json| {
            let rows = section["rows"].as_array().unwrap().iter();
            (section["title"].clone(), rows.map(|row| row["label"].as_str().unwrap().to_owned()).collect())
        };
        sections.iter().map(labels).collect()
    }

    pub fn show_file(&self, id: i32) {
        let sections = self.of_view("text/view/files")["sections"].as_array().unwrap().clone();
        let mut rows = sections.iter().flat_map(|section| section["rows"].as_array().unwrap());
        let fmg = rows.find(|row| row["info"]["id"] == id).unwrap()["info"]["fmg"].clone();
        self.call("text/view/select-file", json!({ "view": 0, "fmg": fmg }));
    }

    pub fn list(&self) -> Json {
        let args = json!({ "source": "text/view-entries", "args": { "view": 0 } });
        self.call("list/open", args)["list"].clone()
    }

    pub fn rows(&self) -> Vec<Json> {
        let window = self.call("list/window", json!({ "list": self.list(), "first": 0, "count": 10_000 }));
        window["rows"].as_array().unwrap().clone()
    }

    pub fn entries(&self) -> Vec<String> {
        let cells = |row: &Json| format!("{} {}", row["cells"][0].as_str().unwrap(), row["cells"][1].as_str().unwrap());
        self.rows().iter().map(cells).collect()
    }

    pub fn ids(&self) -> Vec<i32> {
        self.rows().iter().map(|row| row["cells"][0].as_str().unwrap().parse().unwrap()).collect()
    }

    /// The selected IDs, the active one last.
    pub fn selected(&self) -> (Vec<String>, Option<String>) {
        let rows = self.rows();
        let of = |what: &str| {
            let rows = rows.iter().filter(|row| row[what] == true);
            rows.map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        (of("selected"), of("active").pop())
    }

    pub fn select(&self, id: i32, mode: &str) {
        let id = id.to_string();
        let row = self.rows().iter().find(|row| row["cells"][0].as_str() == Some(&id)).unwrap()["id"].clone();
        let rows = json!({ "kind": "One", "id": row });
        self.call("list/select", json!({ "list": self.list(), "rows": rows, "mode": mode }));
    }

    pub fn search(&self, list: &str, text: &str) {
        let search = json!({ "text": text, "exact": false });
        self.call("text/view/search", json!({ "view": 0, "list": list, "search": search }));
    }

    pub fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "text", "view": 0 }));
    }

    /// The title, summary and description of an ID, and the last text of all.
    pub fn slots(&self) -> Vec<Json> {
        let entry = self.of_view("text/view")["active"].clone();
        let group = self.call("text/entry", json!({ "entry": entry }))["group"].as_array().unwrap().clone();
        group.iter().map(|slot| slot["entry"]["text"].clone()).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
