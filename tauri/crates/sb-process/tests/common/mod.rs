#![allow(dead_code, reason = "Each test program uses its own part")]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_contract::services::ProjectExtension;
use sb_contract::{Call, Descriptor, Event, Host, Project, ProjectId, ProjectType, Registry, Result, Shared, TaskId};
use sb_process::game_link::testing::{FakeComputer, FakeProcess, FakeProgram, TestFolder};
use sb_process::game_link::{
    CharacterOffsets, CharacterReloader, GameLink, GameLinkOffsets, OffsetGroup, OffsetGroups, Pattern, Processes,
};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::Text;
use sb_settings::{Assets, Settings};
use serde_json::Value;

/// The program with one project open, on a fake computer.
pub struct Program {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub computer: Arc<FakeComputer>,
    pub folder: TestFolder,
    pub events: Arc<Mutex<Vec<Event>>>,
}

impl Program {
    pub fn new(game: ProjectType) -> Self {
        Self::with_files(game, &[])
    }

    /// The project has these files.
    pub fn with_files(game: ProjectType, files: &[&str]) -> Self {
        let computer = Arc::new(FakeComputer::default());
        let program = Self::on(game, files, Some(computer.clone()));
        Self { computer, ..program }
    }

    /// On a system without access to games when there are no `processes`.
    pub fn on(game: ProjectType, files: &[&str], processes: Option<Arc<dyn Processes>>) -> Self {
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_process::register(&mut registry);
        let shared = Shared::default();
        sb_settings::localization::select_language(&shared, "English");
        let host = Host::new(shared, registry);
        if let Some(processes) = processes {
            host.shared.provide(processes);
        }
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = events.clone();
        host.subscribe(Arc::new(move |event: &Event| seen.lock().push(event.clone())));
        Self::open(host, game, files, Arc::default(), events)
    }

    /// The same program with another project open beside this one.
    pub fn another(&self, game: ProjectType) -> Self {
        Self::open(self.host.clone(), game, &[], self.computer.clone(), self.events.clone())
    }

    fn open(
        host: Arc<Host>,
        game: ProjectType,
        files: &[&str],
        computer: Arc<FakeComputer>,
        events: Arc<Mutex<Vec<Event>>>,
    ) -> Self {
        let folder = TestFolder::new();
        for file in files {
            folder.put(&format!("project/{file}"), "");
        }
        folder.put("project/regulation.bin", "");
        folder.put("game/regulation.bin", "");
        let model = model(game, &folder, !files.is_empty());
        let extensions = host.shared.services::<dyn ProjectExtension>();
        let id = host.add_project(|project: &mut Project| {
            project.parts.insert(model);
            extensions.iter().try_for_each(|extension| extension.opened(&host, project))
        });
        Self { id: id.unwrap(), host, computer, folder, events }
    }

    pub fn link(&self) -> GameLink {
        self.host.read_project(self.id, |project| project.parts.get::<GameLink>().cloned()).unwrap()
    }

    pub fn reloader(&self) -> CharacterReloader {
        self.host.read_project(self.id, |project| project.parts.get::<CharacterReloader>().cloned()).unwrap()
    }

    pub fn call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    pub fn start(&self, name: &str) -> TaskId {
        TaskId(self.call(name, Value::Null).unwrap().as_u64().unwrap() as u32)
    }

    pub fn task(&self, name: &str) -> Result<()> {
        self.host.shared.tasks().wait(self.start(name)).map(drop)
    }

    pub fn state(&self) -> Value {
        self.call("game-link/state", Value::Null).unwrap()
    }

    pub fn message(&self) -> String {
        self.state()["message"].as_str().unwrap().to_owned()
    }

    /// The versions that the page was told of for a document since the last time.
    pub fn take_changes(&self, doc: &Value) -> Vec<u32> {
        let events = std::mem::take(&mut *self.events.lock());
        let changes = events.into_iter().filter_map(|event| match event {
            Event::DocChanged(change) if change.docs.iter().any(|changed| doc == changed.0) => Some(change.version),
            _ => None,
        });
        changes.collect()
    }
}

/// Reading the file list of a game takes a moment, so tests that have no files of their own share it.
fn model(game: ProjectType, folder: &TestFolder, has_files: bool) -> ProjectModel {
    static MODELS: OnceLock<Mutex<HashMap<ProjectType, ProjectModel>>> = OnceLock::new();
    let mut models = MODELS.get_or_init(Mutex::default).lock();
    if let Some(model) = models.get(&game).filter(|_| !has_files) {
        return model.clone();
    }
    let path = |name: &str| folder.path().join(name).display().to_string();
    let descriptor = Descriptor {
        project_guid: "test".to_owned(),
        project_type: game,
        project_path: path("project"),
        data_path: path("game"),
        ..Descriptor::default()
    };
    let text: Text = Arc::new(|key, arguments| format!("{key} {arguments:?}"));
    let (model, _) = ProjectModel::open(&descriptor, &Settings::default(), &text, |_| Ok(())).unwrap();
    if !has_files {
        models.insert(game, model.clone());
    }
    model
}

pub fn offsets(game: ProjectType) -> GameLinkOffsets {
    first(&Assets::path("Game Link").join(game.folder()))
}

pub fn character_offsets(game: ProjectType) -> CharacterOffsets {
    first(&Assets::path("Character Reloader").join(game.folder()))
}

fn first<T: OffsetGroup + Clone>(folder: &Path) -> T {
    let groups = OffsetGroups::<T>::load(folder, |file, error| panic!("{file:?}: {error}"));
    let first = groups.iter().next().unwrap().clone();
    first
}

/// A game that has what the offset files of the program look for, with the save in slot 3 and a world loaded.
pub struct FakeGame {
    pub process: Arc<FakeProcess>,
    pub save_request: u64,
    pub load_slot: u64,
    pub current_slot: u64,
    pub quit_flag: u64,
    pub menu_man: u64,
    pub world_chr_man: u64,
    pub crash_patch: u64,
    pub request_function: u64,
    pub player_flag: u64,
}

pub const GAME_MAN_GLOBAL: u64 = 0x100;
pub const MENU_GLOBAL: u64 = 0x108;
pub const WORLD_GLOBAL: u64 = 0x110;
pub const PLAYER_FLAG: u64 = 0x118;
const SAVE_REQUEST: i32 = 0xB80;

impl FakeGame {
    pub fn start(computer: &FakeComputer, game: ProjectType, id: u32) -> Self {
        Self::start_as(computer, game, id, offsets(game).exe_version.as_str())
    }

    pub fn start_as(computer: &FakeComputer, game: ProjectType, id: u32, version: &str) -> Self {
        let link = offsets(game);
        let characters = character_offsets(game);
        let mut program = FakeProgram::new(link.exe_name.as_str(), version);
        let global = FakeProgram::global;
        program.skip_to(0x80);

        if !link.quit_out_aob.is_blank() {
            // The start of the function and, further down, the part that is looked for
            let start = program.matching("48 83 EC 28 48 8B 05 ?? ?? ?? ??", &[("0x7/0xB", global(MENU_GLOBAL))]);
            program.skip_to((start - FakeProgram::CODE) as usize + link.quit_out_aob_offset.hex().unwrap() as usize);
            program.matching(link.quit_out_aob.as_str(), &[]);
        }
        let game_man = [("0x3/0x7", global(GAME_MAN_GLOBAL))];
        if !link.world_load_slot_aob.is_blank() {
            program.matching(link.world_load_slot_aob.as_str(), &game_man);
        }
        if !link.world_current_slot_aob.is_blank() {
            program.matching(link.world_current_slot_aob.as_str(), &game_man);
        }
        if !link.world_save_request_aob.is_blank() {
            let at = program.matching(link.world_save_request_aob.as_str(), &game_man);
            program.put(at + 0xA, &SAVE_REQUEST.to_le_bytes());
        }

        program.skip_to(0x400);
        let request_function = program.code(&[0xC3]);
        program.skip_to(0x500);
        let calls = characters.method.is("Call");
        let mut targets = vec![("0x3/0x7", global(WORLD_GLOBAL))];
        targets.extend(calls.then_some(("0xB/0xF", request_function)));
        program.matching(characters.world_chr_man_aob.as_str(), &targets);
        let mut crash_patch = 0;
        if calls {
            if !characters.player_reload_flag_aob.is_blank() {
                let flag = [("0x2/0x7", global(PLAYER_FLAG))];
                program.matching(characters.player_reload_flag_aob.as_str(), &flag);
            }
        } else {
            let aob = characters.crash_patch_aob.as_str();
            crash_patch = program.matching(aob, &[]) + aob.split_whitespace().count() as u64 - 3;
            // mov rdx,rbx
            program.put(crash_patch, &[0x48, 0x8B, 0xD3]);
        }

        let process = computer.start(program.start(id));
        let objects = process.put_heap(vec![0; 0x3_0000]);
        let (game_man, menu_man, menu) = (objects, objects + 0x2000, objects + 0x3000);
        let world_chr_man = objects + 0x4000;
        for (global, object) in [(GAME_MAN_GLOBAL, game_man), (MENU_GLOBAL, menu_man), (WORLD_GLOBAL, world_chr_man)] {
            process.poke(FakeProgram::global(global), &object.to_le_bytes());
        }
        process.poke(menu_man + 8, &menu.to_le_bytes());
        // The offset of a field stands in the pattern of its function
        let field = |aob: &str| {
            let bytes: Vec<_> = aob.split_whitespace().collect();
            let digits = bytes.get(9..13).map(|bytes| bytes.iter().rev().copied().collect::<String>());
            digits.map_or(0, |digits| u64::from_str_radix(&digits, 16).unwrap())
        };
        let load_slot = game_man + field(link.world_load_slot_aob.as_str());
        let current_slot = game_man + field(link.world_current_slot_aob.as_str());
        process.poke(load_slot, &(-1_i32).to_le_bytes());
        process.poke(current_slot, &3_i32.to_le_bytes());
        Self {
            process,
            save_request: game_man + SAVE_REQUEST as u64,
            load_slot,
            current_slot,
            quit_flag: menu + 0x5D,
            menu_man,
            world_chr_man,
            crash_patch,
            request_function,
            player_flag: FakeProgram::global(PLAYER_FLAG),
        }
    }
}

/// Where the game has this code.
pub fn place(game: &FakeGame, aob: &str) -> u64 {
    let code = game.process.peek::<0x700>(FakeProgram::CODE);
    let pattern = Pattern::parse(aob).unwrap();
    let mut places = pattern.find_all(&code);
    let at = places.next().unwrap();
    assert_eq!(places.next(), None);
    FakeProgram::CODE + at as u64
}

/// Waits for something that another thread does.
#[track_caller]
pub fn until(mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(20), "it didn't happen");
        std::thread::sleep(Duration::from_millis(5));
    }
}
