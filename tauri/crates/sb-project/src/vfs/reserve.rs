use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::LazyLock;
use std::time::Duration;

use parking_lot::{Condvar, Mutex};

/// Which reservation has each file, by its full path in lower case. For the whole program, because two projects can have
/// the same folder.
static PENDING: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Mutex::default);
static RELEASED: Condvar = Condvar::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// The reservations this thread is writing for.
    static RUNNING: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// Files that a save is about to write. Until it is dropped, everyone else who reads or writes them waits, so that
/// nobody reads the old file, changes it, and writes that over the save.
///
/// The save itself does its reading and writing inside of [`run`](Self::run). Drop the reservation as soon as the files
/// are written, **before** taking a lock of the project: others may hold that lock while they wait for the files.
#[derive(Debug)]
#[must_use = "the files are only reserved until this is dropped"]
pub struct Reservation {
    id: u64,
    files: Vec<String>,
}

impl Reservation {
    /// Waits until no other save has any of the files.
    pub(super) fn wait_for(files: Vec<String>) -> Self {
        let mut pending = PENDING.lock();
        while files.iter().any(|file| pending.contains_key(file)) {
            wait(&mut pending);
        }
        Self::insert(&mut pending, files)
    }

    fn insert(pending: &mut HashMap<String, u64>, files: Vec<String>) -> Self {
        let id = NEXT.fetch_add(1, Relaxed);
        pending.extend(files.iter().map(|file| (file.clone(), id)));
        Self { id, files }
    }

    /// Acquires every file at once or fails immediately. Safe while holding a project lock.
    pub(super) fn try_for_write(files: Vec<String>) -> Option<Self> {
        let mut pending = PENDING.lock();
        let is_free = !files.iter().any(|file| pending.contains_key(file));
        is_free.then(|| Self::insert(&mut pending, files))
    }

    /// For a write of these files on this thread: those that the running save doesn't have yet. A save that has some
    /// files doesn't wait for more, because the save that has those may wait for the first. It gets `None` instead.
    pub(super) fn for_write(mut files: Vec<String>) -> Option<Self> {
        let running = RUNNING.with_borrow(Clone::clone);
        if running.is_empty() {
            return Some(Self::wait_for(files));
        }
        let mut pending = PENDING.lock();
        files.retain(|file| !pending.get(file).is_some_and(|id| running.contains(id)));
        let is_free = !files.iter().any(|file| pending.contains_key(file));
        is_free.then(|| Self::insert(&mut pending, files))
    }

    /// Runs the save on this thread. Reads in it don't wait for any file. A thread it starts isn't part of it (rayon's neither): that
    /// one waits for the reserved files, forever if the save waits for it. So read first and give those threads the bytes.
    pub fn run<T>(&self, save: impl FnOnce() -> T) -> T {
        struct Leave;
        impl Drop for Leave {
            fn drop(&mut self) {
                RUNNING.with_borrow_mut(Vec::pop);
            }
        }
        RUNNING.with_borrow_mut(|running| running.push(self.id));
        let _leave = Leave;
        save()
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut pending = PENDING.lock();
        for file in &self.files {
            pending.remove(file);
        }
        RELEASED.notify_all();
    }
}

/// Before a file is read: waits for the save that is about to write it.
pub(super) fn wait_until_written(file: &str) {
    let mut pending = PENDING.lock();
    if pending.is_empty() || RUNNING.with_borrow(|running| !running.is_empty()) {
        return;
    }
    while pending.contains_key(file) {
        wait(&mut pending);
    }
}

fn wait(pending: &mut parking_lot::MutexGuard<'_, HashMap<String, u64>>) {
    if RELEASED.wait_for(pending, Duration::from_secs(30)).timed_out() {
        tracing::warn!("Still waiting for a save. Does this thread have the reservation itself?");
    }
}
