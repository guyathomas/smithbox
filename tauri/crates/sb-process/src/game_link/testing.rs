//! A game made of byte arrays, for the tests of everything that uses the link.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use super::pattern::{Pattern, Relative};
use super::process::{Module, Process, Processes, Region, ThreadOutcome};

const PAGE: u64 = 0x1000;

/// A computer whose programs are all fake. Give it with `shared.provide::<dyn Processes>(..)`.
#[derive(Default)]
pub struct FakeComputer {
    running: Mutex<Vec<Arc<FakeProcess>>>,
    /// What `find` says instead of the truth, for an id that was given away in between.
    stale: Mutex<Option<Vec<u32>>>,
    slept: Mutex<Duration>,
    looks: AtomicU32,
}

impl FakeComputer {
    pub fn start(&self, process: FakeProcess) -> Arc<FakeProcess> {
        let process = Arc::new(process);
        self.running.lock().push(process.clone());
        process
    }

    /// `find` gives these ids from now on.
    pub fn pretend_ids(&self, ids: &[u32]) {
        *self.stale.lock() = Some(ids.to_vec());
    }

    /// How long was waited for the game. It took no time.
    pub fn slept(&self) -> Duration {
        *self.slept.lock()
    }

    /// How often the game was looked for.
    pub fn looks(&self) -> u32 {
        self.looks.load(Relaxed)
    }

    fn alive(&self) -> Vec<Arc<FakeProcess>> {
        self.running.lock().iter().filter(|process| !process.has_ended()).cloned().collect()
    }
}

impl Processes for FakeComputer {
    fn find(&self, exe_name: &str) -> Vec<u32> {
        self.looks.fetch_add(1, Relaxed);
        if let Some(ids) = &*self.stale.lock() {
            return ids.clone();
        }
        let same_name = |process: &Arc<FakeProcess>| process.exe_name.eq_ignore_ascii_case(exe_name);
        self.alive().into_iter().filter(same_name).map(|process| process.id).collect()
    }

    fn open(&self, id: u32) -> Result<Arc<dyn Process>, u32> {
        // ERROR_INVALID_PARAMETER
        let process = self.alive().into_iter().find(|process| process.id == id).ok_or(87_u32)?;
        let refused = process.state.lock().open_error;
        refused.map_or(Ok(process), Err)
    }

    /// Lets the game run for one turn.
    fn sleep(&self, duration: Duration) {
        *self.slept.lock() += duration;
        for process in self.alive() {
            process.turn();
        }
    }
}

type Turn = Box<dyn FnMut(&FakeProcess) + Send>;
type Thread = Box<dyn FnMut(&FakeProcess, u64) -> ThreadOutcome + Send>;

/// One process. It has the sections of a program, and whatever else a test puts into its memory.
pub struct FakeProcess {
    id: u32,
    exe_name: String,
    version: String,
    module: Module,
    state: Mutex<State>,
    turn: Mutex<Option<Turn>>,
    thread: Mutex<Option<Thread>>,
}

#[derive(Default)]
struct State {
    memory: BTreeMap<u64, Memory>,
    next_address: u64,
    has_ended: bool,
    open_error: Option<u32>,
    has_unfinished_thread: bool,
    calls: Vec<ProcessCall>,
    scans: u32,
}

struct Memory {
    bytes: Vec<u8>,
    kind: u32,
    protect: u32,
    is_readable: bool,
}

/// What was done to a process, in order. Reading isn't listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessCall {
    Write { address: u64, bytes: Vec<u8> },
    Allocate { address: u64, size: usize, executable: bool },
    Free { address: u64 },
    RunThread { start: u64, timeout: Duration },
}

/// The program's file: where its sections are and what is in them.
pub struct FakeProgram {
    exe_name: String,
    version: String,
    code: Vec<u8>,
    data: Vec<u8>,
}

impl FakeProgram {
    pub const BASE: u64 = 0x1_4000_0000;
    pub const CODE: u64 = Self::BASE + PAGE;

    pub fn new(exe_name: &str, version: &str) -> Self {
        Self { exe_name: exe_name.to_owned(), version: version.to_owned(), code: Vec::new(), data: vec![0; 0x2000] }
    }

    /// Fills the code up to this distance from its start, with what no pattern matches.
    pub fn skip_to(&mut self, distance: usize) -> &mut Self {
        self.code.resize(distance.max(self.code.len()), 0xCC);
        self
    }

    /// Adds these bytes to the code and gives their address.
    pub fn code(&mut self, bytes: &[u8]) -> u64 {
        let address = Self::CODE + self.code.len() as u64;
        self.code.extend(bytes);
        address
    }

    /// Changes code that is there already, such as a wildcard that has to be a certain number.
    pub fn put(&mut self, address: u64, bytes: &[u8]) {
        let at = (address - Self::CODE) as usize;
        self.code[at..at + bytes.len()].copy_from_slice(bytes);
    }

    /// Adds code that a pattern matches: 0 for its wildcards, and these distances to other addresses in it.
    pub fn matching(&mut self, pattern: &str, targets: &[(&str, u64)]) -> u64 {
        assert!(Pattern::parse(pattern).is_some(), "{pattern}");
        let byte = |token: &str| u8::from_str_radix(token, 16).unwrap_or(0);
        let mut bytes: Vec<u8> = pattern.split_whitespace().map(byte).collect();
        let address = Self::CODE + self.code.len() as u64;
        for (relative, target) in targets {
            let Relative { start, end } = Relative::parse(relative).unwrap();
            let distance = target.wrapping_sub(address + end as u64) as u32;
            bytes[start as usize..start as usize + 4].copy_from_slice(&distance.to_le_bytes());
        }
        self.code(&bytes)
    }

    /// Replaces the data section, which begins at [`data_start`](Self::data_start) when the code is complete.
    pub fn data(&mut self, bytes: Vec<u8>) -> &mut Self {
        self.data = bytes;
        self
    }

    /// An address in the data section, wherever the code ends. 16 MB are more than any test has.
    pub fn global(at: u64) -> u64 {
        Self::BASE + 0x100_0000 + at
    }

    pub fn start(self, id: u32) -> FakeProcess {
        let mut code = self.code;
        // Patterns must not run into the end by accident
        code.extend([0xCC; 0x40]);
        let data_start = (Self::global(0) - Self::BASE) as u32;
        assert!((code.len() as u64) < Self::global(0) - Self::CODE);
        let module =
            Module { base: Self::BASE, size: data_start + self.data.len().next_multiple_of(PAGE as usize) as u32 };

        let mut header = vec![0; PAGE as usize];
        let mut put = |at: usize, bytes: &[u8]| header[at..at + bytes.len()].copy_from_slice(bytes);
        put(0x3C, &0x80_u32.to_le_bytes());
        put(0x80 + 6, &2_u16.to_le_bytes());
        put(0x80 + 20, &0xF0_u16.to_le_bytes());
        let sections = [(PAGE as u32, code.len(), 0x6000_0020_u32), (data_start, self.data.len(), 0xC000_0040)];
        for (index, (start, size, characteristics)) in sections.into_iter().enumerate() {
            let at = 0x80 + 24 + 0xF0 + index * 40;
            put(at + 8, &(size as u32).to_le_bytes());
            put(at + 12, &start.to_le_bytes());
            put(at + 36, &characteristics.to_le_bytes());
        }

        let process = FakeProcess {
            id,
            exe_name: self.exe_name,
            version: self.version,
            module,
            state: Mutex::new(State { next_address: 0x2_0000_0000, ..State::default() }),
            turn: Mutex::default(),
            thread: Mutex::default(),
        };
        const IMAGE: u32 = 0x100_0000;
        process.put_region(Self::BASE, header, IMAGE, 0x02);
        process.put_region(Self::CODE, code, IMAGE, Region::EXECUTE_READ);
        process.put_region(Self::global(0), self.data, IMAGE, Region::READ_WRITE);
        process
    }
}

impl FakeProcess {
    /// Adds a region with any kind and protection.
    pub fn put_region(&self, address: u64, bytes: Vec<u8>, kind: u32, protect: u32) {
        let mut bytes = bytes;
        bytes.resize(bytes.len().next_multiple_of(PAGE as usize), 0);
        self.state.lock().memory.insert(address, Memory { bytes, kind, protect, is_readable: true });
    }

    /// Memory that the game itself allocated, as [`Process::allocate`] would.
    pub fn put_heap(&self, bytes: Vec<u8>) -> u64 {
        let address = self.next_address(bytes.len());
        self.put_region(address, bytes, Region::PRIVATE, Region::READ_WRITE);
        address
    }

    /// Makes reading fail in the region that begins there.
    pub fn block(&self, address: u64) {
        self.state.lock().memory.get_mut(&address).unwrap().is_readable = false;
    }

    pub fn unblock(&self, address: u64) {
        self.state.lock().memory.get_mut(&address).unwrap().is_readable = true;
    }

    /// Takes the region away that begins there.
    pub fn remove(&self, address: u64) {
        self.state.lock().memory.remove(&address);
    }

    /// `f` runs whenever the link waits for the game.
    pub fn on_turn(&self, f: impl FnMut(&Self) + Send + 'static) {
        *self.turn.lock() = Some(Box::new(f));
    }

    /// `f` runs instead of the code of a new thread. Without it, threads finish with 0 and do nothing.
    pub fn on_thread(&self, f: impl FnMut(&Self, u64) -> ThreadOutcome + Send + 'static) {
        *self.thread.lock() = Some(Box::new(f));
    }

    pub fn end(&self) {
        self.state.lock().has_ended = true;
    }

    /// The threads that didn't end in time have ended now.
    pub fn finish_threads(&self) {
        self.state.lock().has_unfinished_thread = false;
    }

    /// Opening it fails with this error.
    pub fn refuse(&self, error: u32) {
        self.state.lock().open_error = Some(error);
    }

    pub fn take_calls(&self) -> Vec<ProcessCall> {
        std::mem::take(&mut self.state.lock().calls)
    }

    /// How often the code was read from its start on, so how often something was looked for in it.
    pub fn scans(&self) -> u32 {
        self.state.lock().scans
    }

    pub fn peek<const N: usize>(&self, address: u64) -> [u8; N] {
        let mut bytes = [0; N];
        assert!(self.read(address, &mut bytes), "0x{address:X}");
        bytes
    }

    pub fn peek_i32(&self, address: u64) -> i32 {
        i32::from_le_bytes(self.peek(address))
    }

    /// Changes the memory as the game does, so it isn't one of the calls.
    pub fn poke(&self, address: u64, bytes: &[u8]) {
        assert!(self.state.lock().write(address, bytes), "0x{address:X}");
    }

    /// Whether memory that was allocated is still there.
    pub fn has_memory(&self, address: u64) -> bool {
        self.state.lock().memory.contains_key(&address)
    }

    fn turn(&self) {
        // Not under the lock, as it reads and writes
        let turn = self.turn.lock().take();
        if let Some(mut turn) = turn {
            turn(self);
            self.turn.lock().get_or_insert(turn);
        }
    }

    fn next_address(&self, size: usize) -> u64 {
        let mut state = self.state.lock();
        let address = state.next_address;
        // With a gap behind it
        state.next_address += size.next_multiple_of(PAGE as usize) as u64 + PAGE;
        address
    }
}

impl State {
    fn find(&mut self, address: u64, length: usize) -> Option<(&mut Memory, usize)> {
        if self.has_ended {
            return None;
        }
        let (start, memory) = self.memory.range_mut(..=address).next_back()?;
        let at = usize::try_from(address - start).ok()?;
        (at.checked_add(length)? <= memory.bytes.len()).then_some((memory, at))
    }

    fn write(&mut self, address: u64, bytes: &[u8]) -> bool {
        let Some((memory, at)) = self.find(address, bytes.len()) else { return false };
        memory.bytes[at..at + bytes.len()].copy_from_slice(bytes);
        true
    }
}

impl Process for FakeProcess {
    fn id(&self) -> u32 {
        self.id
    }
    fn exe_name(&self) -> &str {
        &self.exe_name
    }
    fn version(&self) -> &str {
        &self.version
    }
    fn module(&self) -> Module {
        self.module
    }
    fn has_ended(&self) -> bool {
        self.state.lock().has_ended
    }

    fn read(&self, address: u64, buffer: &mut [u8]) -> bool {
        // Over several regions that touch, as Windows does it
        let mut state = self.state.lock();
        state.scans += u32::from(address == FakeProgram::CODE && buffer.len() > 0x40);
        let mut done = 0;
        while done < buffer.len() {
            let Some((memory, at)) = state.find(address + done as u64, 1) else { return false };
            if !memory.is_readable {
                return false;
            }
            let length = (memory.bytes.len() - at).min(buffer.len() - done);
            buffer[done..done + length].copy_from_slice(&memory.bytes[at..at + length]);
            done += length;
        }
        true
    }

    fn write(&self, address: u64, bytes: &[u8]) -> bool {
        let mut state = self.state.lock();
        let is_written = state.write(address, bytes);
        if is_written {
            state.calls.push(ProcessCall::Write { address, bytes: bytes.to_vec() });
        }
        is_written
    }

    fn region(&self, address: u64) -> Option<Region> {
        let state = self.state.lock();
        if state.has_ended {
            return None;
        }
        let before = state.memory.range(..=address).next_back();
        if let Some((start, memory)) = before.filter(|(start, memory)| address - **start < memory.bytes.len() as u64) {
            let size = memory.bytes.len() as u64;
            return Some(Region {
                base: *start,
                size,
                state: Region::COMMITTED,
                kind: memory.kind,
                protect: memory.protect,
            });
        }
        let start = before.map_or(0, |(start, memory)| start + memory.bytes.len() as u64);
        let (next, _) = state.memory.range(address..).next()?;
        // MEM_FREE, PAGE_NOACCESS
        Some(Region { base: start, size: next - start, state: 0x10000, kind: 0, protect: 1 })
    }

    fn allocate(&self, size: usize, executable: bool) -> Option<u64> {
        if self.has_ended() {
            return None;
        }
        let address = self.next_address(size);
        let protect = if executable { Region::EXECUTE_READ_WRITE } else { Region::READ_WRITE };
        self.put_region(address, vec![0; size], Region::PRIVATE, protect);
        self.state.lock().calls.push(ProcessCall::Allocate { address, size, executable });
        Some(address)
    }

    fn free(&self, address: u64) {
        let mut state = self.state.lock();
        assert!(state.memory.remove(&address).is_some(), "0x{address:X} is freed twice, or was never allocated");
        state.calls.push(ProcessCall::Free { address });
    }

    fn run_thread(&self, start: u64, timeout: Duration) -> ThreadOutcome {
        self.state.lock().calls.push(ProcessCall::RunThread { start, timeout });
        let thread = self.thread.lock().take();
        let Some(mut thread) = thread else { return ThreadOutcome::Finished(0) };
        let outcome = thread(self, start);
        self.thread.lock().get_or_insert(thread);
        self.state.lock().has_unfinished_thread |= outcome == ThreadOutcome::TimedOut;
        outcome
    }

    fn has_unfinished_thread(&self) -> bool {
        self.state.lock().has_unfinished_thread
    }
}

/// A folder that is gone after the test.
pub struct TestFolder(PathBuf);

impl TestFolder {
    #[expect(clippy::new_without_default, reason = "It makes a folder")]
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("sb-process-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder.canonicalize().unwrap())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn put(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
