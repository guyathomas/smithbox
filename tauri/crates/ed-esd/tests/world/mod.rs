//! A project of Dark Souls III with talk scripts, in a folder of its own that goes away with it.
#![allow(dead_code, reason = "each test program uses other parts")]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_esd::esd_core::bank::EsdEditor;
use ed_esd::esd_core::expr_text::compile;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::esd::{CommandCall, Condition, ConditionId, State};
use sb_scripts::Esd;
use serde_json::{json, Value as Json};

/// `x0`, which other machines run.
pub const SUB: i64 = 0x7FFF_FFFF;

fn code(text: &str) -> Vec<u8> {
    compile(text, None, None).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

fn command(command_bank: i32, command_id: i32, args: &[&str]) -> CommandCall {
    CommandCall { command_bank, command_id, arguments: args.iter().map(|arg| code(arg)).collect() }
}

fn condition(target: i64, test: &str) -> Condition {
    Condition { target_state: Some(target), evaluator: code(test), ..Condition::default() }
}

/// Machine 1 waits for a flag, runs `x0`, sets a flag and starts again. Its state 5 is reached by nothing.
fn talk(flag: i32) -> Esd {
    let mut esd = Esd::new(true, 3);
    esd.conditions = vec![
        condition(1, &format!("f15({flag}) == 1")),
        condition(2, "1"),
        condition(0, "1"),
        Condition { pass_commands: vec![command(1, 11, &["70", "0"])], ..condition(0, "f15(71) == 0 && f15(3) == 1") },
    ];
    let state = |entry: Vec<CommandCall>, conditions: &[usize]| State {
        entry_commands: entry,
        conditions: conditions.iter().map(|index| ConditionId(*index)).collect(),
        ..State::default()
    };
    let main = [
        (0, state(Vec::new(), &[0])),
        (1, state(vec![command(6, SUB as i32, &[])], &[1])),
        (2, state(vec![command(1, 11, &[&flag.to_string(), "1"]), command(1, 1, &["100", "-1", "-1"])], &[2])),
        (5, state(vec![command(1, 99, &["2"])], &[])),
    ];
    let sub = [(0, state(Vec::new(), &[3]))];
    esd.state_groups.insert(1, main.into_iter().collect());
    esd.state_groups.insert(SUB, sub.into_iter().collect());
    esd
}

fn binder(files: &[(&str, i32)]) -> Vec<u8> {
    let mut binder = Bnd4 { version: "17B12F43".to_owned(), ..Bnd4::default() };
    for ((name, flag), id) in files.iter().zip(1..) {
        let name = Some(format!(r"N:\FDP\data\INTERROOT_win64\script\talk\{name}.esd"));
        binder.files.push(BinderFile { id, name, bytes: talk(*flag).to_bytes().unwrap(), ..BinderFile::default() });
    }
    binder.to_bytes().unwrap()
}

pub fn files() -> Vec<(String, Vec<u8>)> {
    let path = |map: &str| format!("game/script/talk/{map}.talkesdbnd.dcx");
    vec![
        (path("m30_00_00_00"), binder(&[("t300000", 70), ("t300100", 71)])),
        (path("m31_00_00_00"), binder(&[("t310000", 70)])),
        (path("m32_00_00_00"), b"nothing".to_vec()),
    ]
}

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    pub fn new() -> Self {
        Self::with_files(files())
    }

    pub fn with_files(entries: Vec<(String, Vec<u8>)>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("esd-ui-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();
        for (path, data) in entries {
            fs::create_dir_all(folder.join(&path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        sb_process::register(&mut registry);
        ed_esd::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        let extensions = host.shared.services::<dyn ProjectExtension>();
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::DS3,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_esd_editor: true,
            enable_emevd_editor: true,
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
        ed_esd::esd_core::bank::load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    /// Shows the first ESD of the first map.
    pub fn at_talk() -> Self {
        let world = Self::new();
        world.open("m30_00_00_00.talkesdbnd");
        world.select_row("files", "t300000");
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

    /// A list of the editor, and its rows.
    pub fn list(&self, source: &str, args: Json) -> (Json, Vec<Json>) {
        let list = self.call("list/open", json!({ "source": source, "args": args }))["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
        (list, window["rows"].as_array().unwrap().clone())
    }

    pub fn rows(&self, list: &str) -> Vec<Json> {
        self.list(&format!("esd/view-{list}"), json!({ "view": 0 })).1
    }

    /// The first cell of each row.
    pub fn names(&self, list: &str) -> Vec<String> {
        self.rows(list).iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }

    pub fn click(&self, source: &str, args: Json, index: usize) {
        let (list, rows) = self.list(source, args);
        let rows = json!({ "kind": "One", "id": rows[index]["id"] });
        self.call("list/select", json!({ "list": list, "rows": rows, "mode": "Replace" }));
    }

    pub fn select_row(&self, list: &str, name: &str) {
        let index = self.names(list).iter().position(|other| other == name);
        let index = index.unwrap_or_else(|| panic!("{name} isn't in {:?}", self.names(list)));
        self.click(&format!("esd/view-{list}"), json!({ "view": 0 }), index);
    }

    /// Shows a binder and reads it.
    pub fn open(&self, container: &str) {
        self.select_row("files", container);
        let row = self.rows("files").into_iter().find(|row| row["cells"][0] == container).unwrap();
        self.call("esd/view/unfold", json!({ "view": 0, "row": row["id"], "open": true }));
        self.run("esd/view/open-container", json!({ "view": 0 })).unwrap();
    }

    pub fn states(&self, code: bool) -> Json {
        self.call("esd/view/states", json!({ "view": 0, "code": code, "names": false }))
    }

    /// The kinds of the rows with their depth, one text for each.
    pub fn looks(&self) -> Vec<String> {
        let states = self.states(false);
        let rows = states["rows"].as_array().unwrap().iter();
        rows.map(|row| {
            format!("{}{}", " ".repeat(row["depth"].as_u64().unwrap() as usize), row["kind"].as_str().unwrap())
        })
        .collect()
    }

    /// The first block of a kind in a state.
    pub fn block(&self, state: &str, kind: &str) -> Json {
        self.blocks(state, kind).into_iter().next().unwrap_or_else(|| panic!("no {kind} in state {state}"))
    }

    pub fn blocks(&self, state: &str, kind: &str) -> Vec<Json> {
        let states = self.states(false);
        let rows = states["rows"].as_array().unwrap().iter();
        let of_state = rows.filter(|row| row["state"] == state && row["kind"] == kind);
        of_state.map(|row| json!({ "block": row["block"], "state": state })).collect()
    }

    pub fn try_edit(&self, block: &Json, edit: Json) -> Result<Json> {
        self.try_call("esd/block/edit", json!({ "view": 0, "block": block, "edit": edit }))
    }

    pub fn edit(&self, block: &Json, edit: Json) {
        self.try_edit(block, edit.clone()).unwrap_or_else(|error| panic!("{edit}: {error:?}"));
    }

    pub fn select(&self, block: &Json) {
        self.call("esd/view/select", json!({ "view": 0, "block": block }));
    }

    /// The details of a block.
    pub fn details(&self, block: &Json) -> Json {
        self.select(block);
        self.of_view("esd/details")
    }

    /// How many binders and loose files there are.
    pub fn binders(&self) -> usize {
        self.rows("files").iter().filter(|row| row["depth"] == 1).count()
    }

    pub fn navigate(&self, command: &[&str]) {
        self.host.edit_project(self.id, |project| EsdEditor.navigate(project, command)).unwrap();
    }

    pub fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "esd", "view": 0 }));
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
