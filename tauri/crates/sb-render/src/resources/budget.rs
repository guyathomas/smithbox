use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

/// Limits how many bytes are in memory between their container and the graphics card: `LoadMemoryBudget.cs`. Without it
/// a large map would be read much faster than it is parsed and uploaded, and wait in memory.
pub(super) struct Budget {
    state: Mutex<State>,
    room: Condvar,
    patience: Duration,
}

struct State {
    limit: Option<u64>,
    memory: LoadingMemory,
    is_closed: bool,
}

/// Bytes that were read and aren't parsed or, for textures, on the graphics card yet
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadingMemory {
    pub now: u64,
    pub peak: u64,
}

/// Bytes that are counted until this is dropped
pub(super) struct Share {
    budget: Arc<Budget>,
    bytes: u64,
}

impl Budget {
    /// After `patience` a reader goes on without room, so that nothing that never gives its share back can stop all loading.
    pub fn new(limit: Option<u64>, patience: Duration) -> Arc<Self> {
        let state = State { limit, memory: LoadingMemory::default(), is_closed: false };
        Arc::new(Self { state: Mutex::new(state), room: Condvar::new(), patience })
    }

    pub fn set_limit(&self, limit: Option<u64>) {
        self.state.lock().limit = limit;
        self.room.notify_all();
    }

    /// Waits for room and takes this much, also if it is more than there is room for: an entry may be larger than the whole
    /// budget. So all readers together are over it by one entry at most. `None` when it was closed.
    pub fn take(self: &Arc<Self>, bytes: u64) -> Option<Share> {
        let mut state = self.state.lock();
        let give_up = Instant::now() + self.patience;
        while !state.is_closed && state.memory.now > 0 && state.limit.is_some_and(|limit| state.memory.now >= limit) {
            if self.room.wait_until(&mut state, give_up).timed_out() {
                tracing::warn!("no room for more resources in {:?}, so they are loaded without", self.patience);
                break;
            }
        }
        if state.is_closed {
            return None;
        }
        state.add(bytes);
        Some(Share { budget: self.clone(), bytes })
    }

    /// Lets every reader go at once, now and later
    pub fn close(&self) {
        self.state.lock().is_closed = true;
        self.room.notify_all();
    }

    pub fn memory(&self) -> LoadingMemory {
        self.state.lock().memory
    }

    fn give_back(&self, bytes: u64) {
        self.state.lock().memory.now -= bytes;
        self.room.notify_all();
    }
}

impl State {
    fn add(&mut self, bytes: u64) {
        self.memory.now += bytes;
        self.memory.peak = self.memory.peak.max(self.memory.now);
    }
}

impl Share {
    /// For when the size turns out to be another
    pub fn resize(&mut self, bytes: u64) {
        if bytes > self.bytes {
            self.budget.state.lock().add(bytes - self.bytes);
        } else if bytes < self.bytes {
            self.budget.give_back(self.bytes - bytes);
        }
        self.bytes = bytes;
    }

    /// Takes a part out of it. There must be as much in it.
    pub fn split(&mut self, bytes: u64) -> Self {
        self.bytes -= bytes;
        Self { budget: self.budget.clone(), bytes }
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        if self.bytes > 0 {
            self.budget.give_back(self.bytes);
        }
    }
}
