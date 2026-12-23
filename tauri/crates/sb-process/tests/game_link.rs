mod common;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use common::{FakeGame, Program};
use sb_contract::{assert_bindings, AppError, ErrorCode, ProjectType};
use sb_process::game_link::testing::{FakeProcess, FakeProgram, ProcessCall};
use sb_process::game_link::{Activity, Field, LinkState, Pattern, Waited};
use serde_json::{json, Value};
use ProjectType::{AC6, DES, DS1R, DS3, ER, NR};

#[test]
fn bindings_are_current() {
    assert_bindings("sb-process/game_link", sb_process::game_link::register);
}

/// Has the game take every request, one turn after it was made. Gives the slots that were loaded, each with whether the
/// game had saved before.
fn answering(game: &FakeGame) -> mpsc::Receiver<(i32, bool)> {
    let (sender, loads) = mpsc::channel();
    let (save, load) = (game.save_request, game.load_slot);
    let mut has_saved = false;
    game.process.on_turn(move |process| {
        if process.peek::<1>(save) == [1] {
            has_saved = true;
            process.poke(save, &[0]);
        }
        let slot = process.peek_i32(load);
        if slot != -1 {
            let _ = sender.send((slot, std::mem::take(&mut has_saved)));
            process.poke(load, &(-1_i32).to_le_bytes());
        }
    });
    loads
}

fn write(address: u64, bytes: &[u8]) -> ProcessCall {
    ProcessCall::Write { address, bytes: bytes.to_vec() }
}

fn last_reload(program: &Program) -> String {
    program.state()["lastWorldReload"].as_str().unwrap().to_owned()
}

// ---------------------------------------------------------------- The connection

#[test]
fn nobody_looks_for_the_game_until_a_tool_does() {
    let program = Program::new(ER);
    FakeGame::start(&program.computer, ER, 7);
    let state = program.state();
    assert_eq!(
        state,
        json!({
            "available": true,
            "supported": true,
            "state": "NotRunning",
            "message": "Not connected yet.",
            "activity": null,
            "offersWorldReload": true,
            "worldReloadSaves": true,
            "offersQuitOut": true,
            "lastWorldReload": null,
            "lastQuitOut": null,
            "version": state["version"],
            "docs": [program.link().doc().0],
        })
    );
    program.call("game-link/character-reloader", Value::Null).unwrap();
    assert_eq!(program.computer.looks(), 0);
}

#[test]
fn says_which_actions_a_game_has() {
    let offers = |game| {
        let state = Program::new(game).state();
        ["supported", "offersWorldReload", "worldReloadSaves", "offersQuitOut"].map(|key| state[key].as_bool().unwrap())
    };
    assert_eq!(offers(NR), [true, true, true, false]);
    assert_eq!(offers(AC6), [true, true, false, false]);
    assert_eq!(offers(DS1R), [true, false, false, false]);
    assert_eq!(offers(DES), [false; 4]);
}

#[test]
fn a_system_without_access_to_games_says_so() {
    let program = Program::on(ER, &[], None);
    // The crate has one for Windows
    if cfg!(windows) {
        return;
    }
    let state = program.state();
    assert_eq!(state["available"], false);
    let message = state["message"].as_str().unwrap();
    assert!(message.starts_with("Reloading changes into a running game isn't available on "), "{message}");
    program.task("game-link/reload-world").unwrap();
    assert_eq!(last_reload(&program), message);
    assert_eq!(program.link().lock().attach().err().unwrap().message, message);
}

#[test]
fn shows_why_there_is_no_connection() {
    let program = Program::new(DES);
    assert!(program.link().lock().attach().is_err());
    assert_eq!(program.state()["state"], "Failed");
    assert_eq!(program.message(), "Connecting to the running game isn't supported for this game.");

    let program = Program::new(ER);
    let link = program.link();
    assert_eq!(link.lock().attach().err().unwrap().code, ErrorCode::Refused);
    assert_eq!(program.state()["state"], "NotRunning");
    assert_eq!(program.message(), "The game (eldenring.exe) isn't running.");

    let game = FakeGame::start(&program.computer, ER, 7);
    game.process.refuse(5);
    assert!(link.lock().attach().is_err());
    assert_eq!(program.state()["state"], "Failed");
    assert!(program.message().starts_with("Couldn't open the game process (error 5)."), "{}", program.message());
}

#[test]
fn attaches_once_and_finds_its_addresses_once() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let link = program.link();
    let first = link.lock().attach().unwrap().attach_id();
    assert_eq!(program.message(), "Connected to eldenring.exe (process 7).");
    assert!(link.status().can_quit_out && link.status().world_reload_saves == Some(true));

    let scans = game.process.scans();
    assert!(scans > 0);
    for _ in 0..3 {
        assert_eq!(link.lock().attach().unwrap().attach_id(), first);
    }
    answering(&game);
    program.task("game-link/reload-world").unwrap();
    program.task("game-link/reload-world").unwrap();
    assert_eq!(game.process.scans(), scans);
    assert_eq!(program.computer.looks(), 1);

    program.task("game-link/detach").unwrap();
    assert!(link.lock().game(first).is_none());
    assert_eq!(program.state()["state"], "NotRunning");
    assert_eq!(program.message(), "Not connected yet.");
    assert!(!link.status().can_quit_out);
    assert_eq!(link.lock().attach().unwrap().attach_id(), first + 1);
    assert!(game.process.scans() > scans);
}

#[test]
fn an_id_that_belongs_to_another_program_now_is_not_used() {
    let program = Program::new(ER);
    let other = program.computer.start(FakeProgram::new("notepad.exe", "1.0.0.0").start(7));
    program.computer.pretend_ids(&[7]);
    assert!(program.link().lock().attach().is_err());
    assert_eq!(program.state()["state"], "NotRunning");
    assert_eq!(other.take_calls(), []);
    assert_eq!(other.scans(), 0);

    // The second one is the game
    let game = FakeGame::start(&program.computer, ER, 8);
    program.computer.pretend_ids(&[7, 8, 9]);
    assert_eq!(program.link().lock().attach().unwrap().process().id(), 8);
    assert!(game.process.scans() > 0);
}

/// The new one has the id and the name of the old.
#[test]
fn addresses_of_a_game_that_ended_are_not_used_in_the_next() {
    let program = Program::new(ER);
    let old = FakeGame::start(&program.computer, ER, 7);
    let link = program.link();
    let first = link.lock().attach().unwrap().attach_id();
    old.process.end();
    assert!(link.lock().game(first).is_none());
    assert_eq!(program.message(), "The game (eldenring.exe) isn't running.");
    assert_eq!(program.state()["state"], "NotRunning");

    let new = FakeGame::start(&program.computer, ER, 7);
    let loads = answering(&new);
    let second = link.lock().attach().unwrap().attach_id();
    assert_ne!(first, second);
    assert!(link.lock().game(first).is_none() && link.lock().game(second).is_some());
    program.task("game-link/reload-world").unwrap();
    assert_eq!(loads.try_recv(), Ok((3, true)));
    assert_eq!(old.process.take_calls(), []);
}

#[test]
fn tells_the_page_when_the_state_changes() {
    let program = Program::new(ER);
    let link = program.link();
    let before = program.state();
    let doc = &before["docs"][0];
    program.take_changes(doc);

    let game = FakeGame::start(&program.computer, ER, 7);
    link.lock().attach().unwrap();
    let changes = program.take_changes(doc);
    assert_eq!(changes.len(), 1);
    assert!(before["version"].as_u64().unwrap() < u64::from(changes[0]));
    assert_eq!(program.state()["version"], changes[0]);

    // Using the connection changes nothing
    link.lock().attach().unwrap();
    drop(link.lock());
    assert_eq!(program.take_changes(doc), [0; 0]);

    let operation = link.begin(Activity::Sending).unwrap();
    assert_eq!(program.take_changes(doc).len(), 1);
    assert_eq!(program.state()["activity"], "Sending");
    drop(operation);
    assert_eq!(program.take_changes(doc).len(), 1);
    assert_eq!(program.state()["activity"], Value::Null);

    link.lock().fail("The game's texts can't be read.");
    assert_eq!(program.take_changes(doc).len(), 1);
    assert_eq!(
        (program.state()["state"].as_str().unwrap(), &*program.message()),
        ("Failed", "The game's texts can't be read.")
    );

    link.lock().attach().unwrap();
    program.take_changes(doc);
    game.process.end();
    drop(link.lock());
    assert_eq!(program.take_changes(doc).len(), 1);
}

#[test]
fn a_tool_waits_for_the_game_with_the_link_free_in_between() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let link = program.link();
    let id = link.lock().attach().unwrap().attach_id();
    let flag = game.quit_flag;
    let mut turns = 0;
    let second = link.clone();
    game.process.on_turn(move |process| {
        turns += 1;
        // Would never return if the waiting tool kept it
        second.lock().attach().unwrap();
        if turns == 3 {
            process.poke(flag, &[9]);
        }
    });
    let wait =
        |timeout: u64| {
            link.wait_for(id, Duration::from_millis(timeout), Duration::from_millis(50), |game| {
                Ok(game.read_u8(flag)? == 9)
            })
        };
    assert_eq!(wait(100), Ok(Waited::TimedOut));
    assert_eq!(wait(100), Ok(Waited::Met));
    assert_eq!(program.computer.slept(), Duration::from_millis(150));
    let failing =
        link.wait_for(id, Duration::from_secs(1), Duration::from_millis(50), |game| Ok(game.read_u8(0)? == 0));
    assert_eq!(failing.unwrap_err().message, "Could not read 1 bytes at 0x0");
    game.process.end();
    assert_eq!(wait(100), Ok(Waited::GameEnded));
}

// ---------------------------------------------------------------- One at a time

#[test]
fn only_one_action_runs_at_a_time() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let (go, wait) = mpsc::channel::<()>();
    let (started, has_started) = mpsc::channel();
    game.process.on_turn(move |_| {
        let _ = started.send(());
        let _ = wait.recv();
    });
    let task = program.start("game-link/reload-world");
    has_started.recv().unwrap();
    assert_eq!(program.state()["activity"], "ReloadingWorld");
    let writes = game.process.take_calls();

    let link = program.link();
    let busy = "The game link is busy with another tool: a material or text reload, or a quit out.";
    for command in ["game-link/reload-world", "game-link/quit-out"] {
        let error = program.task(command).unwrap_err();
        assert_eq!((error.code, &*error.message), (ErrorCode::Refused, busy));
    }
    assert!(link.begin(Activity::Sending).is_err());
    assert_eq!(game.process.take_calls(), []);
    assert_eq!(writes, [write(game.save_request, &[1])]);

    // One that must not get lost waits, unless it is stopped
    let stopped = link.begin_when_free(Activity::Sending, || Err(AppError::cancelled()));
    assert_eq!(stopped.err().unwrap().code, ErrorCode::Cancelled);
    let has_begun = Arc::new(AtomicBool::new(false));
    let waiting = {
        let (link, has_begun) = (link.clone(), has_begun.clone());
        std::thread::spawn(move || {
            let operation = link.begin_when_free(Activity::Sending, || Ok(())).unwrap();
            has_begun.store(true, SeqCst);
            operation.link().status().activity
        })
    };
    std::thread::sleep(Duration::from_millis(50));
    assert!(!has_begun.load(SeqCst));
    drop(go);
    program.host.shared.tasks().wait(task).unwrap();
    assert_eq!(waiting.join().unwrap(), Some(Activity::Sending));
    assert_eq!(program.state()["activity"], Value::Null);
}

#[test]
fn a_tool_loads_the_world_within_its_own_action() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let link = program.link();
    let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let (watched, load, turns) = (link.clone(), game.load_slot, seen.clone());
    let save = game.save_request;
    game.process.on_turn(move |process| {
        turns.lock().push(watched.status().activity);
        process.poke(save, &[0]);
        process.poke(load, &(-1_i32).to_le_bytes());
    });
    let operation = link.begin(Activity::Sending).unwrap();
    operation.reload_world().unwrap();
    assert_eq!(link.status().activity, Some(Activity::Sending));
    drop(operation);
    assert_eq!(*seen.lock(), [Some(Activity::ReloadingWorld); 2]);
    assert_eq!(link.status().activity, None);
}

// ---------------------------------------------------------------- Reloading the world

#[test]
fn saves_and_then_loads_the_current_slot() {
    for game_type in [ER, NR] {
        let program = Program::new(game_type);
        let game = FakeGame::start(&program.computer, game_type, 7);
        let loads = answering(&game);
        program.task("game-link/reload-world").unwrap();
        assert_eq!(loads.try_iter().collect::<Vec<_>>(), [(3, true)]);
        assert_eq!(
            game.process.take_calls(),
            [write(game.save_request, &[1]), write(game.load_slot, &3_i32.to_le_bytes())]
        );
        let message = last_reload(&program);
        assert!(message.ends_with("  Saved; reloading the world."), "{message}");
        assert_eq!(message.find("  "), Some("12:34:56".len()));
        assert_eq!(program.computer.slept(), Duration::from_millis(200));
    }
}

#[test]
fn loads_the_last_save_where_the_game_cannot_be_told_to_save() {
    let program = Program::new(AC6);
    let game = FakeGame::start(&program.computer, AC6, 7);
    let loads = answering(&game);
    program.task("game-link/reload-world").unwrap();
    assert_eq!(loads.try_iter().collect::<Vec<_>>(), [(0, false)]);
    assert_eq!(game.process.take_calls(), [write(game.load_slot, &0_i32.to_le_bytes())]);
    assert!(last_reload(&program).ends_with("  Loading the last save."));
}

#[test]
fn withdraws_a_save_that_the_game_does_not_take() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    program.task("game-link/reload-world").unwrap();
    assert_eq!(game.process.take_calls(), [write(game.save_request, &[1]), write(game.save_request, &[0])]);
    assert_eq!(program.computer.slept(), Duration::from_secs(10));
    assert!(last_reload(&program).starts_with("The game didn't save within 10 seconds"));
}

#[test]
fn withdraws_a_load_that_the_game_does_not_take() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let save = game.save_request;
    game.process.on_turn(move |process| process.poke(save, &[0]));
    program.task("game-link/reload-world").unwrap();
    assert_eq!(game.process.peek_i32(game.load_slot), -1);
    assert_eq!(game.process.take_calls().last(), Some(&write(game.load_slot, &(-1_i32).to_le_bytes())));
    assert_eq!(program.computer.slept(), Duration::from_millis(10_100));
    assert_eq!(last_reload(&program), "The game didn't start loading within 10 seconds, so the request was withdrawn.");
}

/// C# leaves the request in the game then: it can't reach the game any more once the link is closed.
#[test]
fn withdraws_a_request_after_another_tool_closed_the_link() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let link = program.link();
    game.process.on_turn(move |_| link.lock().fail("The game's materials can't be read."));
    program.task("game-link/reload-world").unwrap();
    assert_eq!(game.process.peek(game.save_request), [0]);
    assert_eq!(game.process.take_calls(), [write(game.save_request, &[1]), write(game.save_request, &[0])]);
    assert_eq!(program.message(), "The game's materials can't be read.");
}

#[test]
fn withdraws_a_request_when_the_action_breaks_off() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    game.process.on_turn(|_| panic!("a panic while a request is out"));
    assert_eq!(program.task("game-link/reload-world").unwrap_err().code, ErrorCode::Internal);
    assert_eq!(game.process.peek(game.save_request), [0]);
    assert_eq!(program.state()["activity"], Value::Null, "and the next one can begin");
}

#[test]
fn does_not_load_without_a_save_or_during_another_load() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let reload = || {
        program.task("game-link/reload-world").unwrap();
        assert_eq!(game.process.take_calls(), []);
        last_reload(&program)
    };
    let no_save = "Couldn't reload the world: no save is loaded.";
    for slot in [-1, 10] {
        game.process.poke(game.current_slot, &i32::to_le_bytes(slot));
        assert_eq!(reload(), no_save, "slot {slot}");
    }
    game.process.poke(game.current_slot, &9_i32.to_le_bytes());
    game.process.poke(game.load_slot, &2_i32.to_le_bytes());
    assert_eq!(reload(), "Couldn't reload the world: a load is already pending.");
    game.process.poke(FakeProgram::global(common::GAME_MAN_GLOBAL), &[0; 8]);
    assert_eq!(reload(), no_save);
    game.process.poke(FakeProgram::global(common::GAME_MAN_GLOBAL), &[1; 8]);
    assert_eq!(reload(), "Failed to reload the world: Could not read 4 bytes at 0x101010101010BC1");
}

#[test]
fn says_that_the_game_ended_during_a_reload() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    game.process.on_turn(FakeProcess::end);
    program.task("game-link/reload-world").unwrap();
    assert_eq!(last_reload(&program), "The game (eldenring.exe) isn't running.");
    assert_eq!(program.state()["state"], "NotRunning");
}

#[test]
fn an_action_that_is_not_in_this_version_is_unavailable() {
    let program = Program::new(ER);
    program.computer.start(FakeProgram::new("eldenring.exe", "9.0.0.0").start(7));
    program.task("game-link/reload-world").unwrap();
    assert_eq!(
        last_reload(&program),
        "Couldn't reload the world: the game's load request wasn't found in this version."
    );
    program.task("game-link/quit-out").unwrap();
    assert_eq!(
        program.state()["lastQuitOut"],
        "Couldn't quit out: the game's quit request wasn't found in this version."
    );
    assert_eq!(program.state()["state"], "Attached");
}

/// The program may attach while the game is still starting.
#[test]
fn an_action_that_was_not_there_at_first_is_looked_for_when_it_is_used() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let link = program.link();
    game.process.block(FakeProgram::CODE);
    let first = link.lock().attach().unwrap().attach_id();
    assert!(!link.status().can_quit_out && link.status().world_reload_saves.is_none());
    game.process.unblock(FakeProgram::CODE);

    let loads = answering(&game);
    program.task("game-link/reload-world").unwrap();
    assert_eq!(loads.try_iter().count(), 1);
    assert_eq!(link.status().world_reload_saves, Some(true));
    let flag = game.quit_flag;
    game.process.on_turn(move |process| process.poke(flag, &[0]));
    program.task("game-link/quit-out").unwrap();
    assert_eq!(game.process.take_calls().last(), Some(&write(flag, &[1])));
    assert!(link.status().can_quit_out);
    assert_eq!(link.lock().attach().unwrap().attach_id(), first);
}

/// Anything else would write to a wrong place in the game.
#[test]
fn an_action_needs_code_that_is_there_once_and_fits_together() {
    let offsets = common::offsets(ER);
    let is_there = |change: &dyn Fn(&FakeGame)| {
        let program = Program::new(ER);
        let game = FakeGame::start(&program.computer, ER, 7);
        change(&game);
        let link = program.link();
        link.lock().attach().unwrap();
        (link.status().world_reload_saves.is_some(), link.status().can_quit_out)
    };
    assert_eq!(is_there(&|_| {}), (true, true));

    // The same code once more, behind the right one
    let double = |aob: &Field| {
        let aob = aob.as_str().to_owned();
        move |game: &FakeGame| {
            let code = game.process.peek::<0x20>(common::place(game, &aob));
            let length = aob.split_whitespace().count();
            game.process.poke(FakeProgram::CODE + 0x300, &code[..length]);
        }
    };
    assert_eq!(is_there(&double(&offsets.world_load_slot_aob)), (false, true));
    assert_eq!(is_there(&double(&offsets.world_save_request_aob)), (false, true));
    assert_eq!(is_there(&double(&offsets.world_current_slot_aob)), (false, true));
    assert_eq!(is_there(&double(&offsets.quit_out_aob)), (true, false));

    // A field of something else than GameMan
    let elsewhere = |aob: &Field| {
        let aob = aob.as_str().to_owned();
        move |game: &FakeGame| {
            let distance = common::place(game, &aob) + 3;
            game.process.poke(distance, &(game.process.peek_i32(distance) + 8).to_le_bytes());
        }
    };
    assert_eq!(is_there(&elsewhere(&offsets.world_save_request_aob)), (false, true));
    assert_eq!(is_there(&elsewhere(&offsets.world_current_slot_aob)), (false, true));
}

/// The patterns usually hold for later versions, too.
#[test]
fn a_version_that_is_not_listed_uses_the_newest_offsets() {
    let program = Program::new(ER);
    let game = FakeGame::start_as(&program.computer, ER, 7, "9.0.0.0");
    let loads = answering(&game);
    program.task("game-link/reload-world").unwrap();
    assert_eq!(loads.try_iter().count(), 1);
}

// ---------------------------------------------------------------- Quitting out

#[test]
fn quits_to_the_title_screen() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    let flag = game.quit_flag;
    game.process.on_turn(move |process| process.poke(flag, &[0]));
    program.task("game-link/quit-out").unwrap();
    assert_eq!(game.process.take_calls(), [write(flag, &[1])]);
    let message = program.state()["lastQuitOut"].as_str().unwrap().to_owned();
    assert!(message.ends_with("  Quitting to the title screen. Choose Continue to load back in."), "{message}");
}

#[test]
fn withdraws_a_quit_out_that_the_game_does_not_take() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    program.task("game-link/quit-out").unwrap();
    assert_eq!(game.process.take_calls(), [write(game.quit_flag, &[1]), write(game.quit_flag, &[0])]);
    assert_eq!(program.computer.slept(), Duration::from_secs(5));
    let message = program.state()["lastQuitOut"].as_str().unwrap().to_owned();
    assert!(message.starts_with("The game didn't respond to the quit request within 5 seconds"), "{message}");

    game.process.poke(game.menu_man + 8, &[0; 8]);
    program.task("game-link/quit-out").unwrap();
    assert_eq!(program.state()["lastQuitOut"], "Couldn't quit out: the game's menu isn't set up yet.");
    assert_eq!(game.process.take_calls(), []);
}

#[test]
fn quitting_out_checks_the_function_it_was_found_in() {
    let program = Program::new(ER);
    let game = FakeGame::start(&program.computer, ER, 7);
    // The first byte of its start
    let start = Pattern::parse("48 83 EC 28 48 8B 05").unwrap();
    let code = game.process.peek::<0x100>(FakeProgram::CODE);
    let at = FakeProgram::CODE + start.find_all(&code).next().unwrap() as u64;
    game.process.poke(at, &[0x90]);
    program.task("game-link/quit-out").unwrap();
    assert!(!program.link().status().can_quit_out);
    assert_eq!(game.process.take_calls(), []);
}

// ---------------------------------------------------------------- What the project has to do with it

/// The end of the program closes the projects and waits for no task. A request that stayed would be carried out in the next
/// session, as soon as the game loads.
#[test]
fn no_request_stays_in_the_game_when_the_project_closes() {
    type Address = fn(&FakeGame) -> u64;
    let cases: [(&str, u32, Address, &[u8]); 3] = [
        ("game-link/reload-world", 1, |game| game.save_request, &[0]),
        ("game-link/reload-world", 2, |game| game.load_slot, &[0xFF; 4]),
        ("game-link/quit-out", 1, |game| game.quit_flag, &[0]),
    ];
    for (command, turn, address, none) in cases {
        let program = Program::new(ER);
        let game = FakeGame::start(&program.computer, ER, 7);
        let (go, wait) = mpsc::channel::<()>();
        let (started, has_started) = mpsc::channel();
        let save = game.save_request;
        let mut turns = 0;
        game.process.on_turn(move |process| {
            turns += 1;
            if turns == turn {
                started.send(()).unwrap();
                let _ = wait.recv();
            } else {
                process.poke(save, &[0]);
            }
        });
        let task = program.start(command);
        has_started.recv().unwrap();
        let address = address(&game);
        let is_withdrawn = || game.process.peek::<4>(address).starts_with(none);
        assert!(!is_withdrawn(), "{command}");

        // Something may use the connection for long, such as a search
        let link = program.link();
        let access = link.lock();
        program.host.close_project(program.id, |_| Ok(())).unwrap();
        assert!(is_withdrawn(), "{command}");
        assert_eq!(game.process.take_calls().last(), Some(&write(address, none)));
        drop(access);

        // The task goes on for a moment, and asks for nothing more
        drop(go);
        program.host.shared.tasks().wait(task).unwrap();
        assert_eq!(game.process.take_calls(), []);
        assert_eq!(link.lock().attach().err().unwrap().code, ErrorCode::Cancelled);
    }
}

#[test]
fn each_project_has_its_own_link() {
    let (first, second) = (Program::new(ER), Program::new(DS3));
    FakeGame::start(&first.computer, ER, 7);
    first.link().lock().attach().unwrap();
    assert_eq!(second.link().status().state, LinkState::NotRunning);
    let _operation = first.link().begin(Activity::Sending).unwrap();
    assert!(second.link().begin(Activity::Sending).is_ok());
}
