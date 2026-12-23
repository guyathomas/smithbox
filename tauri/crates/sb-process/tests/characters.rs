mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{until, FakeGame, Program, WORLD_GLOBAL};
use parking_lot::Mutex;
use sb_contract::{ErrorCode, ProjectType};
use sb_process::game_link::testing::{FakeProcess, FakeProgram, ProcessCall};
use sb_process::game_link::{Activity, ThreadOutcome};
use serde_json::{json, Value};
use ProjectType::{AC6, DS1R, DS3, ER, NR, SDT};

/// The rows of the list, as the page gets them: name, alias, and whether it is included.
fn rows(program: &Program, filter: &str, exact: bool) -> Vec<(u32, [String; 3])> {
    let args = json!({ "source": "game-link/characters", "args": { "filter": filter, "exact": exact } });
    let list = program.call("list/open", args).unwrap();
    let args = json!({ "list": list["list"], "first": 0, "count": 10000 });
    let window = program.call("list/window", args).unwrap();
    let row = |row: &Value| {
        let cells = [0, 1, 2].map(|cell| row["cells"][cell].as_str().unwrap().to_owned());
        (row["id"].as_u64().unwrap() as u32, cells)
    };
    window["rows"].as_array().unwrap().iter().map(row).collect()
}

fn include(program: &Program, names: &[&str]) {
    let all = rows(program, "", false);
    let id = |name: &&str| all.iter().find(|(_, cells)| cells[0] == **name).unwrap_or_else(|| panic!("{name}")).0;
    let ids: Vec<_> = names.iter().map(id).collect();
    program.call("game-link/include-characters", json!({ "characters": ids, "included": true })).unwrap();
}

fn reloader(program: &Program) -> Value {
    program.call("game-link/character-reloader", Value::Null).unwrap()
}

fn text_at(process: &FakeProcess, address: u64) -> String {
    let units =
        process.peek::<64>(address).as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect::<Vec<_>>();
    String::from_utf16(&units[..units.iter().position(|unit| *unit == 0).unwrap()]).unwrap()
}

fn pointer(process: &FakeProcess, address: u64) -> u64 {
    u64::from_le_bytes(process.peek(address))
}

/// Does what the code of the thread would do in the game, from the addresses in it. Gives the names that were asked for.
fn running(game: &FakeGame) -> Arc<Mutex<Vec<String>>> {
    let names = Arc::new(Mutex::new(Vec::new()));
    let asked = names.clone();
    let (function, flag) = (game.request_function, game.player_flag);
    game.process.on_thread(move |process, start| {
        let operand = |at: u64| pointer(process, start + at);
        if process.peek::<2>(start) == [0x53, 0x56] {
            assert_eq!(operand(52), function);
            assert_eq!(pointer(process, operand(29)), pointer(process, FakeProgram::global(WORLD_GLOBAL)));
            assert!([0, flag].contains(&operand(8)));
            asked.lock().push(text_at(process, operand(42)));
        } else {
            let node = operand(2);
            assert_eq!(process.peek::<1>(node + 0x70), [0x1F]);
            asked.lock().push(text_at(process, pointer(process, node + 0x58)));
        }
        ThreadOutcome::Finished(0)
    });
    names
}

// ---------------------------------------------------------------- The reload

#[test]
fn calls_the_function_of_the_game() {
    for game_type in [DS3, SDT, AC6, NR] {
        let program = Program::new(game_type);
        let game = FakeGame::start(&program.computer, game_type, 7);
        let names = running(&game);
        let operation = program.link().begin(Activity::ReloadingCharacters).unwrap();
        operation.reload_characters(["c0000", "c1000"], || Ok(())).unwrap();
        assert_eq!(*names.lock(), ["c0000", "c1000"], "{game_type:?}");

        let calls = game.process.take_calls();
        let ProcessCall::Allocate { address, size: 0x1000, executable: true } = calls[0] else { panic!("{calls:?}") };
        let ProcessCall::Write { bytes, .. } = &calls[2] else { panic!("{calls:?}") };
        assert_eq!(
            calls[1],
            ProcessCall::Write { address: address + 0x100, bytes: b"c\x000\x000\x000\x000\x00".to_vec() }
        );
        assert_eq!(bytes.len(), 77);
        assert_eq!(calls[3..5], [ProcessCall::RunThread { start: address }, ProcessCall::Free { address }]);
        // Nightreign's flag isn't known
        assert_eq!(bytes[8..16] == [0; 8], game_type == NR);
    }
}

#[test]
fn puts_a_request_into_the_list_of_the_game() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let names = running(&game);
    let operation = program.link().begin(Activity::ReloadingCharacters).unwrap();
    operation.reload_characters(["c3250"], || Ok(())).unwrap();
    assert_eq!(*names.lock(), ["c3250"]);

    let calls = game.process.take_calls();
    let allocated: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            ProcessCall::Allocate { address, .. } => Some(*address),
            _ => None,
        })
        .collect();
    let [code, node] = allocated[..] else { panic!("{calls:?}") };
    let place = |wanted: &ProcessCall| calls.iter().position(|call| call == wanted).unwrap();
    let patch = place(&ProcessCall::Write { address: game.crash_patch, bytes: vec![0x48, 0x31, 0xD2] });
    let thread = place(&ProcessCall::RunThread { start: code });
    assert!(patch < thread, "the game would crash on a request that it takes before the patch is there");
    assert_eq!(calls.last(), Some(&ProcessCall::Free { address: code }));
    assert!(!game.process.has_memory(code));
    assert!(game.process.has_memory(node), "the game reads it when its timer runs out");
}

#[test]
fn keeps_what_a_thread_that_did_not_end_may_use() {
    for (game_type, is_done) in [(DS3, false), (ER, true)] {
        let program = Program::new(game_type);
        let game = FakeGame::start(&program.computer, game_type, 7);
        game.process.on_thread(|_, _| ThreadOutcome::TimedOut);
        let operation = program.link().begin(Activity::ReloadingCharacters).unwrap();
        // A queued request may be in the list all the same, so C# counts that as done
        assert_eq!(operation.reload_characters(["c1000"], || Ok(())).is_ok(), is_done);
        let calls = game.process.take_calls();
        assert!(!calls.iter().any(|call| matches!(call, ProcessCall::Free { .. })), "{calls:?}");
    }
}

#[test]
fn frees_everything_when_no_thread_started() {
    for game_type in [DS3, ER] {
        let program = Program::new(game_type);
        let game = FakeGame::start(&program.computer, game_type, 7);
        game.process.on_thread(|_, _| ThreadOutcome::NotStarted(8));
        let operation = program.link().begin(Activity::ReloadingCharacters).unwrap();
        let error = operation.reload_characters(["c1000"], || Ok(())).unwrap_err();
        assert_eq!(error.message, "Failed to reload character.");
        assert_eq!(error.details.as_deref(), Some("The game didn't start a thread (error 8)"));
        let calls = game.process.take_calls();
        let count = |wanted: fn(&&ProcessCall) -> bool| calls.iter().filter(wanted).count();
        let allocated = count(|call| matches!(call, ProcessCall::Allocate { .. }));
        assert_eq!(count(|call| matches!(call, ProcessCall::Free { .. })), allocated);
    }
}

/// C# goes on when a write fails, also when it was the patch.
#[test]
fn asks_for_nothing_when_the_patch_cannot_be_written() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    // The reload finds its addresses, and then the code is gone
    let operation = program.link().begin(Activity::ReloadingCharacters).unwrap();
    operation.reload_characters(["c1000"], || Ok(())).unwrap();
    game.process.take_calls();
    game.process.remove(FakeProgram::CODE);
    assert!(operation.reload_characters(["c1000"], || Ok(())).is_err());
    let calls = game.process.take_calls();
    assert!(!calls.iter().any(|call| matches!(call, ProcessCall::RunThread { .. })), "{calls:?}");
}

#[test]
fn looks_for_the_addresses_once_and_again_after_a_failure() {
    let program = Program::new(DS3);
    let game = FakeGame::start(&program.computer, DS3, 7);
    let link = program.link();
    let reload = || {
        let operation = link.begin(Activity::ReloadingCharacters).unwrap();
        operation.reload_characters(["c1000"], || Ok(())).map_err(|error| error.message)
    };
    let world = FakeProgram::global(WORLD_GLOBAL);
    let object = game.process.peek::<8>(world);

    game.process.block(FakeProgram::CODE);
    let not_found = "Failed to reload character: the WorldChrMan pattern was not found in the game. The game version may not be supported.";
    assert_eq!(reload().unwrap_err(), not_found);
    game.process.unblock(FakeProgram::CODE);
    game.process.poke(world, &[0; 8]);
    let not_loaded = "Failed to reload character: the game hasn't loaded into the world yet.";
    assert_eq!(reload().unwrap_err(), not_loaded);
    game.process.poke(world, &object);
    let scans = game.process.scans();
    assert_eq!(reload(), Ok(()));
    assert_eq!(reload(), Ok(()));
    assert_eq!(game.process.scans(), scans);
}

#[test]
fn says_why_a_character_is_not_reloaded() {
    let failure = |program: &Program, names: &[&str]| {
        let operation = program.link().begin(Activity::ReloadingCharacters).unwrap();
        operation.reload_characters(names.iter().copied(), || Ok(())).unwrap_err()
    };
    let program = Program::new(DS1R);
    assert_eq!(
        failure(&program, &["c1000"]).message,
        "Failed to reload character: no Character Reloader offsets were found for this game."
    );

    let program = Program::new(ER);
    let error = failure(&program, &["c1000"]);
    let not_running = "Failed to reload character: the game isn't running, or Smithbox can't open its process.";
    assert_eq!(error.message, not_running);
    assert_eq!(error.details.as_deref(), Some("The game (eldenring.exe) isn't running."));

    let game = FakeGame::start(&program.computer, ER, 7);
    game.process.poke(game.crash_patch - 1, &[0x99]);
    let error = failure(&program, &["c1000"]);
    assert!(error.message.contains("the crash patch pattern was not found in the game"), "{error}");
    assert_eq!(game.process.take_calls(), []);

    // It wouldn't fit into its memory. The first failure ends it
    let program = Program::new(DS3);
    let game = FakeGame::start(&program.computer, DS3, 7);
    assert_eq!(failure(&program, &[&"c".repeat(0x800), "c1000"]).message, "Failed to reload character.");
    assert_eq!(game.process.take_calls(), []);
}

// ---------------------------------------------------------------- The tool

#[test]
fn lists_every_character_once() {
    let program = Program::with_files(DS3, &["chr/c1000.chrbnd.dcx", "chr/c9999.chrbnd.dcx"]);
    assert_eq!(reloader(&program)["supported"], true);
    let all = rows(&program, "", false);
    let names: Vec<_> = all.iter().map(|(_, cells)| cells[0].clone()).collect();
    assert!(names.is_sorted() && names.len() > 100, "{}", names.len());
    assert_eq!(names.iter().filter(|name| *name == "c1000").count(), 1);
    assert!(names.contains(&"c9999".to_owned()), "one that only the project has");

    let (id, cells) = all.iter().find(|(_, cells)| cells[0] == "c1000").unwrap();
    assert!(!cells[1].is_empty(), "the alias");
    assert_eq!(rows(&program, "c1000", true), [(*id, cells.clone())]);
    assert!(rows(&program, &cells[1], false).iter().any(|(other, _)| other == id));
    assert_eq!(rows(&program, "no such character", false), []);
}

#[test]
fn the_list_of_characters_to_reload() {
    let program = Program::new(DS3);
    let info = reloader(&program);
    assert_eq!((&info["included"], &info["watches"]), (&json!(0), &json!(false)));
    let all = rows(&program, "", false);
    let is_included =
        |id: u32| rows(&program, "", false).iter().any(|(other, cells)| *other == id && cells[2] == "included");
    let change = |ids: Value, included: bool| {
        program.take_changes(&info["docs"][0]);
        program.call("game-link/include-characters", json!({ "characters": ids, "included": included })).unwrap();
        assert_eq!(program.take_changes(&info["docs"][0]).len(), 1);
        reloader(&program)["included"].as_u64().unwrap()
    };
    let (first, second) = (all[0].0, all[1].0);
    assert_eq!(change(json!([first, second, u32::MAX]), true), 2);
    assert_eq!(change(json!([first]), false), 1);
    assert!(is_included(second) && !is_included(first));
    assert_eq!(change(Value::Null, true), all.len() as u64);
    assert_eq!(change(Value::Null, false), 0);
}

#[test]
fn the_button_reloads_the_characters_in_the_list() {
    let program = Program::new(DS3);
    let game = FakeGame::start(&program.computer, DS3, 7);
    let names = running(&game);
    let error = program.task("game-link/reload-characters").unwrap_err();
    assert_eq!((error.code, &*error.message), (ErrorCode::Refused, "No characters are included."));
    assert_eq!(program.computer.looks(), 0);

    include(&program, &["c1070", "c1000"]);
    program.task("game-link/reload-characters").unwrap();
    assert_eq!(*names.lock(), ["c1000", "c1070"]);

    let link = program.link();
    let _operation = link.begin(Activity::Sending).unwrap();
    assert_eq!(program.task("game-link/reload-characters").unwrap_err().code, ErrorCode::Refused);
}

/// Everything about watching in one test, as each step waits for the system.
#[test]
fn reloads_a_character_when_its_files_change() {
    let files = ["chr/c1000.chrbnd.dcx", "chr/c1000.anibnd.dcx", "chr/c1070.chrbnd.dcx", "script/x.txt"];
    let program = Program::with_files(DS3, &files);
    let game = FakeGame::start(&program.computer, DS3, 7);
    let names = running(&game);
    let write = |file: &str| program.folder.put(&format!("project/{file}"), "changed");
    let settle = || std::thread::sleep(Duration::from_millis(700));
    let watch = |on: bool| drop(program.call("game-link/watch-characters", json!(on)).unwrap());

    // Neither without the switch nor for one that isn't in the list
    include(&program, &["c1000"]);
    settle();
    write(files[0]);
    settle();
    watch(true);
    assert_eq!(reloader(&program)["watches"], true);
    settle();
    write(files[2]);
    write(files[3]);
    settle();
    assert_eq!(*names.lock(), [""; 0]);

    // Several changes of its files are one reload, some time after the last
    let start = Instant::now();
    for _ in 0..4 {
        write(files[0]);
        write(files[1]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(*names.lock(), [""; 0]);
    }
    until(|| !names.lock().is_empty());
    assert!(start.elapsed() >= Duration::from_millis(300 + 300));
    settle();
    assert_eq!(*names.lock(), ["c1000"]);

    // A new file and one that got another name count, one that is deleted doesn't
    write("chr/C1000.texbnd.dcx");
    until(|| names.lock().len() == 2);
    settle();
    let path = |file: &str| program.folder.path().join("project").join(file);
    std::fs::rename(path("chr/C1000.texbnd.dcx"), path("chr/c1000.behbnd.dcx")).unwrap();
    until(|| names.lock().len() == 3);
    settle();
    std::fs::remove_file(path("chr/c1000.behbnd.dcx")).unwrap();
    settle();
    assert_eq!(names.lock().len(), 3);

    // The list counts from now on, and one that changes while the game is busy isn't lost
    include(&program, &["c1070"]);
    let link = program.link();
    let operation = link.begin(Activity::Sending).unwrap();
    settle();
    write(files[2]);
    settle();
    assert_eq!(names.lock().len(), 3);
    drop(operation);
    until(|| names.lock().last().is_some_and(|name| name == "c1070"));

    watch(false);
    settle();
    write(files[0]);
    settle();
    assert_eq!(names.lock().len(), 4);
    assert_eq!(reloader(&program)["watches"], false);
}

/// The project's copy of a character's Havok script counts, too.
#[test]
fn watches_the_script_of_a_character() {
    let program = Program::with_files(ER, &["chr/c3250.chrbnd.dcx"]);
    std::fs::create_dir_all(program.folder.path().join("project/action/script")).unwrap();
    let game = FakeGame::start(&program.computer, ER, 7);
    let names = running(&game);
    include(&program, &["c3250"]);
    program.call("game-link/watch-characters", json!(true)).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    program.folder.put("project/action/script/c3251.hks", "another one");
    program.folder.put("project/action/script/C3250.HKS", "changed");
    until(|| !names.lock().is_empty());
    assert_eq!(*names.lock(), ["c3250"]);
}
