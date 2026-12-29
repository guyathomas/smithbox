//! A project of Dark Souls III with AI scripts, in a folder of its own that goes away with it.
#![allow(dead_code, reason = "each test program uses other parts")]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_lua::editor::LuaEditor;
use ed_param::bank::ParamEditor;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_lua::lua_lang::compile::to_bytecode;
use sb_project::project_model::{FileData, FileEntry, Locator, ProjectModel};
use sb_project::vfs::{english, VfsPath};
use sb_scripts::luagnl::LuaGnl;
use sb_scripts::luainfo::{Goal, LuaInfo};
use serde_json::{json, Value as Json};

pub const FOLDER: &str = r"N:\FDP\data\INTERROOT_win64\script\ai\out\bin\";

pub const KNIGHT: &str = r#"REGISTER_GOAL(GOAL_Knight430000_Battle, "Knight430000Battle")

function Knight430000Battle_Activate(ai, goal)
    local dist = ai:GetDist(TARGET_ENE_0)
    if ai:HasSpecialEffectId(TARGET_SELF, 5020) then
        goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3004, TARGET_ENE_0, 2)
    end
    Knight430000_Act01(ai, goal)
end

function Knight430000_Act01(ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3004, TARGET_ENE_0, 2)
end
"#;
pub const LOGIC: &str = "function Knight430000_Logic(ai)\n    COMMON_Initialize(ai)\nend\n";
pub const GOAL_LIST: &str =
    "GOAL_COMMON_Attack = 2100\nGOAL_Knight430000_Battle = 430000\nGOAL_Rat500000_Battle = 500000\nGOAL_Rat500100_Battle = 500100\n";
pub const COMMON: &str = "function COMMON_Initialize(ai, name)\n    ai:SetNumber(0, 1)\nend\n";
pub const RAT: &str = "function Rat500000Battle_Activate(ai, goal)\n    goal:ClearSubGoal()\nend\n";
pub const RAT_2: &str = "function Rat500100Battle_Activate(ai, goal)\n    ai:GetDist(1)\n    ai:GetDist(2)\nend\n";

fn goal(id: i32, name: &str) -> Goal {
    Goal { id, name: name.to_owned(), battle_interrupt: false, logic_interrupt: false, logic_interrupt_name: None }
}

fn file(id: i32, name: &str, bytes: Vec<u8>) -> BinderFile {
    BinderFile { id, name: Some(format!("{FOLDER}{name}")), bytes, ..BinderFile::default() }
}

/// With its scripts as compiled Lua.
fn binder(name: &str, scripts: &[(&str, &str)], goals: &[Goal]) -> Vec<u8> {
    let mut binder = Bnd4 { version: "17B12F43".to_owned(), unicode: true, ..Bnd4::default() };
    for ((entry, text), id) in scripts.iter().zip(1000..) {
        binder.files.push(file(id, entry, to_bytecode(text, entry).unwrap()));
    }
    binder.files.push(file(1_000_000, &format!("{name}.luagnl"), LuaGnl::new(false, true).to_bytes().unwrap()));
    if !goals.is_empty() {
        let info = LuaInfo { goals: goals.to_vec(), ..LuaInfo::new(false, true) };
        binder.files.push(file(1_000_001, &format!("{name}.luainfo"), info.to_bytes().unwrap()));
    }
    binder.to_bytes().unwrap()
}

pub fn files() -> Vec<(&'static str, Vec<u8>)> {
    let battle = binder("430000_battle", &[("430000_battle.lua", KNIGHT)], &[goal(430_000, "Knight430000Battle")]);
    let logic = binder("430000_logic", &[("430000_logic.lua", LOGIC)], &[goal(430_000, "Knight430000_Logic")]);
    let common =
        [("goal_list.lua", GOAL_LIST), ("logic_list.lua", "LOGIC_ID_Knight = 430000\n"), ("common.lua", COMMON)];
    let rats = [("500000_battle.lua", RAT), ("500100_battle.lua", RAT_2)];
    let goals = [goal(500_000, "Rat500000Battle"), goal(500_100, "Rat500100Battle")];
    vec![
        ("430000_battle", battle),
        ("430000_logic", logic),
        ("213000_battle", b"nothing".to_vec()),
        ("aicommon", binder("aicommon", &common, &[])),
        ("m30_00_00_00", binder("m30_00_00_00", &rats, &goals)),
    ]
}

/// The params of the game, which say who uses a goal.
fn params() -> Vec<u8> {
    let text = include_str!("../fixtures/sim/npc_ds3.json");
    let cases: Json = serde_json::from_str(text).unwrap();
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|other| *other == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in cases[0]["File"].as_str().unwrap().trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

/// The game of the tests has other binders than the real one.
fn list_only_ours(locator: &mut Locator) {
    let is_binder = |entry: &&FileEntry| entry.path.as_str().ends_with(".luabnd.dcx");
    let others: Vec<_> = locator.files().iter().filter(is_binder).map(|entry| entry.path.clone()).collect();
    others.iter().for_each(|path| locator.remove(path));
    let entry = |(name, _): (&str, Vec<u8>)| {
        FileEntry::from(FileData {
            path: VfsPath::new(&format!("/script/{name}.luabnd.dcx")).unwrap(),
            name: name.to_owned(),
            extension: "luabnd".into(),
            archive: "data1".into(),
            is_added: false,
        })
    };
    locator.add(files().into_iter().map(entry).collect());
}

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    pub fn new() -> Self {
        Self::with_files(|_| {})
    }

    pub fn with_files(prepare: impl FnOnce(&std::path::Path)) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("lua-editor-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();
        fs::create_dir_all(folder.join("game/script")).unwrap();
        for (name, data) in files() {
            fs::write(folder.join(format!("game/script/{name}.luabnd.dcx")), data).unwrap();
        }
        fs::write(folder.join("game/Data0.bdt"), params()).unwrap();
        prepare(&folder);
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_param::register(&mut registry);
        ed_lua::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        let extensions = host.shared.services::<dyn ProjectExtension>();
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::DS3,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_lua_editor: true,
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<sb_settings::Settings>();
            let (mut model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            list_only_ours(&mut model.locator);
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            extensions.iter().try_for_each(|extension| extension.opened(&host, project))
        };
        let id = host.add_project(fill).unwrap();
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        ed_lua::editor::load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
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

    pub fn list(&self, source: &str, args: Json) -> (Json, Vec<Json>) {
        let list = self.call("list/open", json!({ "source": source, "args": args }))["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 }));
        (list, window["rows"].as_array().unwrap().clone())
    }

    /// The rows of the files, each as its name with its depth.
    pub fn files(&self) -> Vec<String> {
        let rows = self.list("lua/files", json!({})).1;
        let text = |row: &Json, cell: usize| row["cells"][cell].as_str().unwrap_or_default().to_owned();
        let depth = |row: &Json| row["depth"].as_u64().unwrap_or_default() as usize;
        rows.iter().map(|row| format!("{}{}{}", " ".repeat(depth(row)), text(row, 0), text(row, 1))).collect()
    }

    pub fn row(&self, name: &str) -> Json {
        let rows = self.list("lua/files", json!({})).1;
        let found = rows.into_iter().find(|row| row["cells"][0] == name);
        found.unwrap_or_else(|| panic!("{name} isn't in {:?}", self.files()))
    }

    /// Compared with the game's in the background.
    pub fn wait_for_status(&self, name: &str, status: &str) {
        let start = Instant::now();
        while self.row(name)["vanilla"] != status {
            assert!(start.elapsed() < Duration::from_secs(20), "{}", self.row(name));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn click(&self, source: &str, args: Json, row: &Json) {
        let list = self.list(source, args).0;
        let rows = json!({ "kind": "One", "id": row["id"] });
        self.call("list/select", json!({ "list": list, "rows": rows, "mode": "Replace" }));
    }

    pub fn unfold(&self, name: &str) {
        self.call("lua/files/unfold", json!({ "row": self.row(name)["id"], "open": true }));
    }

    /// Shows a binder or script of the list, and reads it. The answer is the id of the script.
    pub fn show(&self, name: &str) -> Json {
        self.click("lua/files", json!({}), &self.row(name));
        self.run("lua/view/open", json!(null)).unwrap();
        self.shown()["script"].clone()
    }

    /// The script that is shown.
    pub fn shown(&self) -> Json {
        self.call("lua/view", json!(null))["script"].clone()
    }

    pub fn script(&self, script: &Json) -> Json {
        self.call("lua/script", json!({ "script": script }))
    }

    pub fn text(&self, script: &Json) -> String {
        self.script(script)["text"].as_str().unwrap().to_owned()
    }

    pub fn apply(&self, script: &Json, text: &str) {
        let revision = self.script(script)["revision"].clone();
        let args = json!({ "script": script, "text": text, "revision": revision, "follows": false });
        self.call("lua/script/apply", args);
    }

    pub fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "lua", "view": 0 }));
    }

    pub fn redo(&self) {
        self.call("edit/redo", json!({ "editor": "lua", "view": 0 }));
    }

    pub fn steps(&self) -> usize {
        let steps = self.call("edit/steps", json!({ "editor": "lua", "view": 0 }));
        steps["undo"].as_array().unwrap_or_else(|| panic!("{steps}")).len()
    }

    pub fn save(&self) -> SaveReport {
        LuaEditor.save(&TaskContext::detached(&self.host, Some(self.id)), SaveScope::All).unwrap()
    }

    /// The names of the files that aren't saved.
    pub fn unsaved(&self) -> Vec<String> {
        let read = |project: &Project| Ok(LuaEditor.unsaved(project).into_iter().map(|file| file.name).collect());
        self.host.read_project(self.id, read).unwrap()
    }

    pub fn navigate(&self, command: &[&str]) -> Result<()> {
        self.host.edit_project(self.id, |project| LuaEditor.navigate(project, command))
    }

    pub fn path(&self, binder: &str) -> PathBuf {
        self.folder.join(format!("project/script/{binder}.luabnd.dcx"))
    }

    /// The entries of a binder of the project, without their folders.
    pub fn saved(&self, binder: &str) -> Vec<BinderFile> {
        let mut read = Bnd4::from_bytes(&fs::read(self.path(binder)).unwrap()).unwrap().files;
        for file in &mut read {
            let name = file.name.take().unwrap();
            file.name = Some(name.strip_prefix(FOLDER).unwrap_or_else(|| panic!("{name}")).to_owned());
        }
        read
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
