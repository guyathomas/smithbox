use std::sync::Arc;
use std::time::Duration;

/// Finds and opens the processes of this computer (`IGameProcess.cs`, `Kernel32.cs`). The crate provides the one for
/// Windows as a service. Where there is none, this system can't reach into a game.
pub trait Processes: Send + Sync {
    /// The ids of the running processes with this file name, ignoring case.
    fn find(&self, exe_name: &str) -> Vec<u32>;

    /// Opens a process to read, change and run code in it. The error is the number that Windows gave.
    ///
    /// The id may belong to another program by now, so compare [`Process::exe_name`] before anything else. From then on
    /// it is safe: Windows gives an id away again only after the last handle to its process is closed.
    fn open(&self, id: u32) -> Result<Arc<dyn Process>, u32>;

    /// Waits for the game to do something.
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// An open process. It stays the same one until this is dropped, also after it ended. Then every call fails.
///
/// Addresses are the game's. Prefer [`Game`](super::Game), which has the scans and the types on top of this.
pub trait Process: Send + Sync {
    fn id(&self) -> u32;

    /// The file name of its program, such as `eldenring.exe`.
    fn exe_name(&self) -> &str;

    /// The program's file version, such as `2.7.2.0`. `0.0.0.0` when it has none.
    fn version(&self) -> &str;

    /// Where the program itself lies in memory.
    fn module(&self) -> Module;

    fn has_ended(&self) -> bool;

    /// Fills the buffer. False when not all of it can be read; the buffer may be half filled then.
    fn read(&self, address: u64, buffer: &mut [u8]) -> bool;

    /// False when not all of it could be written.
    fn write(&self, address: u64, bytes: &[u8]) -> bool;

    /// The region of memory with this address in it, or none above the last one.
    fn region(&self, address: u64) -> Option<Region>;

    /// New memory, filled with zeros. Windows gives whole pages, so at least 4 KB.
    fn allocate(&self, size: usize, executable: bool) -> Option<u64>;

    /// Gives back what [`allocate`](Self::allocate) gave. The game crashes when any of its threads still uses it, so
    /// use [`Buffer`](super::Buffer), which knows when that is over.
    fn free(&self, address: u64);

    /// Runs the code at an address on a thread of its own and waits for it.
    fn run_thread(&self, start: u64, timeout: Duration) -> ThreadOutcome;

    /// Whether one of these threads that didn't end in time is still there.
    fn has_unfinished_thread(&self) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Module {
    pub base: u64,
    pub size: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadOutcome {
    /// With the thread's exit code, which is what the code left in eax.
    Finished(u32),
    /// It may still be running, so its code and what it uses must stay where they are.
    TimedOut,
    /// With the number of the error that Windows gave.
    NotStarted(u32),
}

/// A piece of memory with the same state and protection (`MEMORY_BASIC_INFORMATION`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub base: u64,
    pub size: u64,
    pub state: u32,
    pub kind: u32,
    pub protect: u32,
}

impl Region {
    pub const COMMITTED: u32 = 0x1000;
    pub const PRIVATE: u32 = 0x20000;

    pub const NO_ACCESS: u32 = 0x01;
    pub const READ_WRITE: u32 = 0x04;
    pub const EXECUTE: u32 = 0x10;
    pub const EXECUTE_READ: u32 = 0x20;
    pub const EXECUTE_READ_WRITE: u32 = 0x40;
    pub const EXECUTE_WRITE_COPY: u32 = 0x80;
    pub const GUARD: u32 = 0x100;

    /// The first address after it.
    pub fn end(&self) -> u64 {
        self.base.saturating_add(self.size)
    }

    /// What the game allocated and can change, so not its program.
    pub fn is_heap(&self) -> bool {
        self.kind == Self::PRIVATE && self.allows(Self::READ_WRITE | Self::EXECUTE_READ_WRITE)
    }

    pub fn is_executable(&self) -> bool {
        self.allows(Self::EXECUTE | Self::EXECUTE_READ | Self::EXECUTE_READ_WRITE | Self::EXECUTE_WRITE_COPY)
    }

    /// Reading memory with a guard would take the guard away, which games notice.
    pub fn is_readable(&self) -> bool {
        self.allows(!Self::NO_ACCESS)
    }

    fn allows(&self, any_of: u32) -> bool {
        self.state == Self::COMMITTED && self.protect & Self::GUARD == 0 && self.protect & any_of != 0
    }
}
