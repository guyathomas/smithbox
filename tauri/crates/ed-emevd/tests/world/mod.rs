//! A made-up project for Dark Souls III, and what the page asks for.
#![allow(dead_code)] // Each of the tests uses a part of it

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::emevd::{Emevd, Event, Game, Instruction, Parameter, RestBehaviorType};
use serde_json::{json, Value as Json};

pub const MAP: &str = "event/m10_00_00_00.emevd.dcx";

fn line(bank: i32, id: i32, args: &[u8]) -> Instruction {
    Instruction::new(bank, id, args.to_vec())
}

fn with_id(start: [u8; 4], id: i32) -> Vec<u8> {
    [&start[..], &id.to_le_bytes()].concat()
}

/// Initialize Event
fn start(id: i32, args: &[i32]) -> Instruction {
    let words = [&[0, id], args].concat();
    line(2000, 0, &words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<_>>())
}

fn event(id: i64, lines: Vec<Instruction>) -> Event {
    Event { instructions: lines, ..Event::new(id, RestBehaviorType::Default) }
}

fn file(events: Vec<Event>) -> Vec<u8> {
    Emevd { events, ..Emevd::new(Game::DarkSouls3) }.to_bytes().unwrap()
}

/// An event with a condition, a block with an else part, a goto over its label and a map in two arguments.
fn with_blocks() -> Event {
    let lines = vec![
        // IF Player Has/Doesn't Have Item: a good
        line(3, 4, &[1, 3, 0, 0, 100, 0, 0, 0, 1, 0, 0, 0]),
        line(1000, 1, &[2, 1, 1, 0]),
        // END IF Event Flag, whose flag is a parameter
        line(1003, 2, &with_id([0, 1, 0, 0], 0)),
        line(1000, 3, &[1, 0, 0, 0]),
        line(1003, 2, &with_id([0, 1, 0, 0], 71)),
        line(1000, 103, &[1, 0, 0, 0]),
        // IF Player In/Out Map
        line(3, 8, &[1, 1, 10, 0]),
        line(1014, 1, &[]),
        // A label that isn't there, and no layout
        line(1000, 103, &[5, 0, 0, 0]),
        line(4321, 7, &[1, 2, 3, 4, 5, 6, 7, 8]),
    ];
    let parameter = Parameter { instruction_index: 2, target_start_byte: 4, byte_count: 4, ..Parameter::default() };
    Event { parameters: vec![parameter], ..event(10_002_000, lines) }
}

pub fn files() -> Vec<(String, Vec<u8>)> {
    let starts = vec![start(10_002_000, &[71]), start(90, &[0]), start(777, &[0])];
    let of = |last: i32| {
        let flag = line(1003, 2, &with_id([0, 1, 0, 0], last));
        file(vec![event(0, starts.clone()), with_blocks(), event(10_002_100, vec![flag])])
    };
    let common = file(vec![event(0, vec![line(1000, 4, &[0, 0, 0, 0])])]);
    let shared = file(vec![event(90, vec![line(1000, 4, &[1, 0, 0, 0])])]);
    vec![
        ("game/event/common.emevd.dcx".to_owned(), common),
        ("game/event/common_func.emevd.dcx".to_owned(), shared),
        (format!("game/{MAP}"), of(5)),
        ("game/event/m20_00_00_00.emevd.dcx".to_owned(), b"nothing".to_vec()),
        (format!("project/{MAP}"), of(6)),
    ]
}

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    pub fn new() -> Self {
        Self::of(ProjectType::DS3, &files())
    }

    pub fn of(game: ProjectType, files: &[(String, Vec<u8>)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("emevd-ui-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        sb_process::register(&mut registry);
        ed_emevd::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        let extensions = host.shared.services::<dyn ProjectExtension>();
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_emevd_editor: true,
            enable_esd_editor: true,
            enable_map_editor: true,
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<sb_settings::Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            extensions.iter().try_for_each(|extension| extension.opened(&host, project))
        };
        let id = host.add_project(fill).unwrap();
        ed_emevd::emevd_core::load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    /// Shows an event of the map.
    pub fn at(event: &str) -> Self {
        let world = Self::new();
        world.open("m10_00_00_00");
        world.show(event);
        world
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

    pub fn rows(&self, list: &str) -> Vec<Json> {
        let args = json!({ "source": format!("emevd/view-{list}"), "args": { "view": 0 } });
        let list = self.call("list/open", args)["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 10_000 }));
        window["rows"].as_array().unwrap().clone()
    }

    /// The first cell of each row.
    pub fn names(&self, list: &str) -> Vec<String> {
        self.rows(list).iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }

    pub fn row(&self, list: &str, name: &str) -> u32 {
        let rows = self.rows(list);
        let row = rows.iter().find(|row| row["cells"][0] == name).unwrap_or_else(|| panic!("{name} isn't there"));
        row["id"].as_u64().unwrap() as u32
    }

    pub fn open(&self, file: &str) {
        let file = self.row("files", file);
        self.call("emevd/view/select-file", json!({ "view": 0, "file": file }));
        self.run("emevd/view/open-file", json!({ "view": 0 })).unwrap();
    }

    pub fn show(&self, event: &str) {
        let event = self.row("events", event);
        self.call("emevd/view/select-event", json!({ "view": 0, "event": event }));
    }

    pub fn script(&self) -> Json {
        self.call("emevd/view/script", json!({ "view": 0, "nested": true, "inline": false }))
    }

    pub fn line(&self, index: usize) -> u32 {
        self.script()["lines"][index]["line"].as_u64().unwrap() as u32
    }

    pub fn select(&self, index: usize, how: &str) {
        self.call("emevd/view/select-line", json!({ "view": 0, "line": self.line(index), "how": how }));
    }

    /// The places of the selected lines, and that of the active one.
    pub fn selected(&self) -> (Vec<usize>, Option<usize>) {
        let (panel, script) = (self.of_view("emevd/view"), self.script());
        let lines = script["lines"].as_array().unwrap();
        let place = |line: &Json| lines.iter().position(|other| other["line"] == *line);
        let selected = panel["lines"].as_array().unwrap().iter().map(|line| place(line).unwrap()).collect();
        (selected, place(&panel["active"]))
    }

    pub fn search(&self, list: &str, text: &str) {
        let search = json!({ "text": text, "exact": false });
        self.call("emevd/view/search", json!({ "view": 0, "list": list, "search": search }));
    }

    pub fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "emevd", "view": 0 }));
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
