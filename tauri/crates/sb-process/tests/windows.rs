//! The link on real processes. The game is this program itself, started a second time under the game's name: it has the
//! code that the offset files look for, and answers requests as the game does.
#![cfg(all(windows, target_arch = "x86_64"))]

mod common;

use std::arch::global_asm;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::SeqCst};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use common::{until, Program};
use sb_contract::{Host, ProjectType, Registry, Shared};
use sb_process::game_link::testing::TestFolder;
use sb_process::game_link::{Activity, Pattern, Process, Processes, Region, ThreadOutcome};
use serde_json::json;
use ProjectType::{DS3, ER};

const AS_GAME: &str = "SB_PROCESS_AS_GAME";

// ---------------------------------------------------------------- The game

static GAME_MAN: AtomicU64 = AtomicU64::new(0);
static MENU_MAN: AtomicU64 = AtomicU64::new(0);
static WORLD_CHR_MAN: AtomicU64 = AtomicU64::new(0);
static PLAYER_FLAG: AtomicU8 = AtomicU8::new(0);
static TEXT: [u8; 25] = *b"\0A text of the stand-in.\0";

global_asm!(
    ".globl stand_in_code",
    "stand_in_code:",
    // Elden Ring: quit out
    ".byte 0x48, 0x83, 0xEC, 0x28",
    "mov rax, qword ptr [rip + {menu_man}]",
    ".fill 0x3E - 11, 1, 0xCC",
    ".byte 0x48, 0x8B, 0x40, 0x08, 0xC6, 0x40, 0x5D, 0x01, 0x48, 0x83, 0xC4, 0x28, 0xE9, 0, 0, 0, 0",
    // Load slot, current slot, save request
    "mov rax, qword ptr [rip + {game_man}]",
    ".byte 0x8B, 0x80, 0x78, 0x0B, 0, 0, 0xC3",
    "mov rax, qword ptr [rip + {game_man}]",
    ".byte 0x8B, 0x80, 0xC0, 0x0A, 0, 0, 0xC3",
    "mov rax, qword ptr [rip + {game_man}]",
    ".byte 0x0F, 0xB6, 0x98, 0x80, 0x0B, 0, 0, 0xE8, 0, 0, 0, 0, 0x33, 0xFF, 0x84, 0xC0, 0x0F, 0x45, 0xDF",
    // WorldChrMan, and where the crash patch goes
    "mov rax, qword ptr [rip + {world_chr_man}]",
    ".byte 0x48, 0x85, 0xC0, 0x74, 0x0F, 0x48, 0x39, 0x88, 0, 0, 0, 0, 0x75, 0x06, 0x89, 0xB1, 0, 0, 0, 0",
    ".byte 0x80, 0x65, 0, 0xFD, 0x48, 0xC7, 0x45, 0, 7, 0, 0, 0, 0x48, 0x8D, 0x45, 0x48, 0x4C, 0x89, 0x60, 0",
    ".byte 0x48, 0x83, 0x78, 0, 8, 0x72, 3, 0x48, 0x8B, 0, 0x66, 0x44, 0x89, 0x20, 0x49, 0x8B, 0x8F, 0, 0, 0, 0",
    ".byte 0x48, 0x8B, 0x01, 0x48, 0x8B, 0xD3",
    // Dark Souls III: a call of RequestReloadChr, and the player's flag
    "mov rcx, qword ptr [rip + {world_chr_man}]",
    ".byte 0x48, 0x8B, 0xD3",
    "call {request}",
    "cmp qword ptr [rip + {world_chr_man}], 0",
    "cmp byte ptr [rip + {player_flag}], 0",
    ".byte 0x0F, 0x84, 0, 0, 0, 0, 0x49, 0x8B, 0xBF, 0, 0, 0, 0, 0x48, 0x8B, 0x1F",
    menu_man = sym MENU_MAN,
    game_man = sym GAME_MAN,
    world_chr_man = sym WORLD_CHR_MAN,
    player_flag = sym PLAYER_FLAG,
    request = sym request_reload_chr,
);

extern "C" {
    fn stand_in_code();
}

/// The game copies the name into a request of its own.
unsafe extern "system" fn request_reload_chr(world: u64, name: *const u16) {
    let is_world = world == WORLD_CHR_MAN.load(SeqCst);
    // SAFETY: The link gives a text that ends with a 0.
    println!("game: called {} {is_world} {}", unsafe { text(name) }, PLAYER_FLAG.load(SeqCst));
}

unsafe fn text(name: *const u16) -> String {
    // SAFETY: The caller has a text that ends with a 0.
    let length = (0..).take_while(|at| unsafe { *name.add(*at) } != 0).count();
    // SAFETY: That many were just read.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, length) })
}

/// Memory that stays, as the objects of a game do.
fn object(size: usize) -> u64 {
    Box::leak(vec![0_u64; size / 8].into_boxed_slice()).as_mut_ptr() as u64
}

/// Runs in the second process, until it is killed.
#[test]
fn as_game() {
    if std::env::var_os(AS_GAME).is_none() {
        return;
    }
    let (game_man, menu_man, menu, world) = (object(0x1000), object(0x100), object(0x100), object(0x2_0000));
    let list_head = object(0x100);
    // SAFETY: All of it lies in the objects from above, which stay. Another process changes them at any time, so each access
    // is volatile.
    unsafe {
        let field = |object: u64, at: u64| (object + at) as *mut u64;
        ptr::write_volatile((game_man + 0xB78) as *mut i32, -1);
        ptr::write_volatile((game_man + 0xAC0) as *mut i32, 4);
        ptr::write_volatile(field(menu_man, 8), menu);
        // An empty std::list
        ptr::write_volatile(field(world, 0x1E678), list_head);
        ptr::write_volatile(field(list_head, 0), list_head);
        ptr::write_volatile(field(list_head, 8), list_head);
        GAME_MAN.store(game_man, SeqCst);
        MENU_MAN.store(menu_man, SeqCst);
        WORLD_CHR_MAN.store(world, SeqCst);
        println!("game: ready {:X} {:X}", stand_in_code as *const () as usize, TEXT.as_ptr() as usize + 1);
        loop {
            std::thread::sleep(Duration::from_millis(5));
            let save = (game_man + 0xB80) as *mut u8;
            if ptr::read_volatile(save) == 1 {
                println!("game: save");
                ptr::write_volatile(save, 0);
            }
            let load = (game_man + 0xB78) as *mut i32;
            if ptr::read_volatile(load) != -1 {
                println!("game: load {}", ptr::read_volatile(load));
                ptr::write_volatile(load, -1);
            }
            let quit = (menu + 0x5D) as *mut u8;
            if ptr::read_volatile(quit) == 1 {
                println!("game: quit");
                ptr::write_volatile(quit, 0);
            }
            let timer = (world + 0x1E688) as *mut f32;
            let left = ptr::read_volatile(timer);
            if left > 0.0 {
                ptr::write_volatile(timer, left - 1.0);
                if left == 1.0 {
                    let mut node = ptr::read_volatile(field(list_head, 0));
                    while node != list_head {
                        let name = ptr::read_volatile(field(node, 0x58)) as *const u16;
                        let count = ptr::read_volatile(field(world, 0x1E680));
                        println!("game: queued {} {count}", text(name));
                        node = ptr::read_volatile(field(node, 0));
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- The other side

struct Started {
    child: Child,
    lines: mpsc::Receiver<String>,
    /// Where its code and its text are.
    code: u64,
    text: u64,
    _folder: TestFolder,
}

impl Started {
    fn new(exe_name: &str) -> Self {
        let folder = TestFolder::new();
        let file: PathBuf = folder.path().join(exe_name);
        std::fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
        let mut child = Command::new(&file)
            .args(["--exact", "as_game", "--nocapture", "--test-threads=1"])
            .env(AS_GAME, "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if let Some(at) = line.find("game: ") {
                    let _ = sender.send(line[at + 6..].to_owned());
                }
            }
        });
        let mut started = Self { child, lines, code: 0, text: 0, _folder: folder };
        let ready = started.line();
        let mut addresses =
            ready.strip_prefix("ready ").unwrap().split(' ').map(|text| u64::from_str_radix(text, 16).unwrap());
        (started.code, started.text) = (addresses.next().unwrap(), addresses.next().unwrap());
        started
    }

    fn line(&self) -> String {
        self.lines.recv_timeout(Duration::from_secs(20)).expect("the game says something")
    }

    /// The project's program, whose link sees this process only: a real game may be running, too.
    fn program(&self, game: ProjectType) -> Program {
        Program::on(game, &[], Some(Arc::new(Only(processes(), self.child.id()))))
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What the crate provides on this system.
fn processes() -> Arc<dyn Processes> {
    let mut registry = Registry::default();
    sb_process::register(&mut registry);
    Host::new(Shared::default(), registry).shared.service().unwrap()
}

struct Only(Arc<dyn Processes>, u32);

impl Processes for Only {
    fn find(&self, exe_name: &str) -> Vec<u32> {
        self.0.find(exe_name).into_iter().filter(|id| *id == self.1).collect()
    }
    fn open(&self, id: u32) -> Result<Arc<dyn Process>, u32> {
        self.0.open(id)
    }
}

#[test]
fn reads_changes_and_runs_code_in_another_process() {
    // Asked for in other case than the file has
    let mut game = Started::new("EldenRing.EXE");
    let program = game.program(ER);
    let link = program.link();
    let id = {
        let mut access = link.lock();
        let attached = access.attach().unwrap();
        assert_eq!(attached.process().id(), game.child.id());
        assert_eq!(attached.version(), "0.0.0.0", "it has none");
        let module = attached.module();
        assert_eq!(attached.read(module.base, 2).unwrap(), b"MZ");
        assert!(module.base < game.code && game.code < module.base + u64::from(module.size));

        // Code and data of the program
        let quit_out = Pattern::parse("48 83 EC 28 48 8B 05 ?? ?? ?? ?? CC CC CC CC").unwrap();
        assert_eq!(attached.scan_one(&quit_out).unwrap().address, game.code);
        assert_eq!(attached.find_in_data(&TEXT[1..]).unwrap(), [game.text]);
        let region = attached.process().region(game.code).unwrap();
        assert!(region.is_executable() && !region.is_heap());
        assert!(attached.read(0, 1).is_err() && attached.write(0x10, &[1]).is_err());

        // Memory of ours in it
        let buffers = attached.buffers();
        let data = buffers.allocate(0x2000, false).unwrap();
        let text = b"written by the test of sb-process";
        attached.write(data + 0xFF8, text).unwrap();
        assert_eq!(attached.read(data + 0xFF8, text.len()).unwrap(), text);
        let region = attached.process().region(data).unwrap();
        assert_eq!((region.base, region.protect), (data, Region::READ_WRITE));
        assert!(attached.find_in_heap(text).unwrap().0.contains(&(data + 0xFF8)));

        // mov eax,1234h; ret
        let code = buffers.allocate(0x100, true).unwrap();
        attached.write(code, &[0xB8, 0x34, 0x12, 0, 0, 0xC3]).unwrap();
        assert_eq!(buffers.run_thread(code, Duration::from_secs(20)), ThreadOutcome::Finished(0x1234));
        assert!(!attached.process().has_unfinished_thread());
        drop(buffers);
        assert_ne!(attached.process().region(code).unwrap().state, Region::COMMITTED, "it was freed");

        // Waits for a byte: mov rax,flag; pause; cmp byte ptr [rax],0; je -7; ret
        let buffers = attached.buffers();
        let code = buffers.allocate(0x100, true).unwrap();
        let mut waiting = vec![0x48, 0xB8];
        waiting.extend((code + 0x80).to_le_bytes());
        waiting.extend([0xF3, 0x90, 0x80, 0x38, 0x00, 0x74, 0xF9, 0xC3]);
        attached.write(code, &waiting).unwrap();
        assert_eq!(buffers.run_thread(code, Duration::from_millis(100)), ThreadOutcome::TimedOut);
        drop(buffers);
        assert_eq!(attached.read(code, 2).unwrap(), [0x48, 0xB8], "its thread is still running");
        assert!(attached.process().has_unfinished_thread());
        attached.write(code + 0x80, &[1]).unwrap();
        until(|| !attached.process().has_unfinished_thread());
        attached.attach_id()
    };
    assert!(program.message().starts_with("Connected to eldenring.exe (process "), "{}", program.message());

    game.child.kill().unwrap();
    game.child.wait().unwrap();
    until(|| link.lock().game(id).is_none());
    assert_eq!(program.message(), "The game (eldenring.exe) isn't running.");
    assert!(link.lock().attach().is_err());
}

#[test]
fn reloads_the_world_and_queues_characters() {
    let game = Started::new("eldenring.exe");
    let program = game.program(ER);
    program.task("game-link/reload-world").unwrap();
    let message = program.state()["lastWorldReload"].as_str().unwrap().to_owned();
    assert!(message.ends_with("  Saved; reloading the world."), "{message}");
    assert_eq!([game.line(), game.line()], ["save", "load 4"]);
    program.task("game-link/quit-out").unwrap();
    assert_eq!(game.line(), "quit");

    let link = program.link();
    let operation = link.begin(Activity::ReloadingCharacters).unwrap();
    operation.reload_characters(["c3250", "c0000"], || Ok(())).unwrap();
    assert_eq!([game.line(), game.line()], ["queued c3250 2", "queued c0000 2"]);
    let mut access = link.lock();
    let attached = access.attach().unwrap();
    let patched = Pattern::parse("66 44 89 20 49 8B 8F 00 00 00 00 48 8B 01 48 31 D2").unwrap();
    attached.scan_one(&patched).unwrap();
}

#[test]
fn calls_the_function_that_reloads_a_character() {
    let game = Started::new("DarkSoulsIII.exe");
    let program = game.program(DS3);
    program.call("game-link/include-characters", json!({ "characters": null, "included": true })).unwrap();
    let operation = program.link().begin(Activity::ReloadingCharacters).unwrap();
    operation.reload_characters(["c0000", "c1000"], || Ok(())).unwrap();
    // The flag is set for the call only, or it would be 1 from the second on
    assert_eq!([game.line(), game.line()], ["called c0000 true 1", "called c1000 true 1"]);
}

#[test]
fn finds_a_program_by_its_name() {
    let mut child = Command::new("cmd.exe").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let processes = processes();
    until(|| processes.open(child.id()).is_ok());
    let process = processes.open(child.id()).unwrap();
    assert!(process.exe_name().eq_ignore_ascii_case("cmd.exe"));
    assert!(processes.find("CMD.exe").contains(&child.id()));

    assert!(!process.has_ended());
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(process.has_ended());
    assert!(!processes.find("cmd.exe").contains(&child.id()));
    // ERROR_INVALID_PARAMETER: there is no such process
    assert_eq!(processes.open(u32::MAX - 3).err(), Some(87));
}
