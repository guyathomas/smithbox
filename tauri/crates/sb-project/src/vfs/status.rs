use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_containers::{decompress, is_dcx};
use sb_contract::{Result, VanillaStatus};

use super::disk::Folder;
use super::journal::Stamp;
use super::{FileSystem, VfsPath};

/// So long a result is trusted before the project's file is looked at again, in case another program changed it.
const TRUSTED_FOR: Duration = Duration::from_secs(5);

/// Compares files of the project with the game's, on a thread of its own: `ProjectFileStatus.cs`.
pub(super) struct Statuses {
    shared: Arc<Shared>,
    /// Starts the thread, with the first file to compare.
    queue: Mutex<Option<mpsc::Sender<VfsPath>>>,
}

struct Shared {
    project: Arc<Folder>,
    vanilla: Arc<dyn FileSystem>,
    known: Mutex<HashMap<VfsPath, Known>>,
    version: AtomicU32,
    closed: AtomicBool,
}

#[derive(Clone, PartialEq)]
struct Known {
    /// `None` when the project doesn't have the file.
    stamp: Option<Stamp>,
    vanilla: VfsPath,
    status: VanillaStatus,
    is_waiting: bool,
    checked: Instant,
}

impl Statuses {
    pub fn new(project: Arc<Folder>, vanilla: Arc<dyn FileSystem>) -> Self {
        let shared = Shared {
            project,
            vanilla,
            known: Mutex::default(),
            version: AtomicU32::new(0),
            closed: AtomicBool::new(false),
        };
        Self { shared: Arc::new(shared), queue: Mutex::default() }
    }

    pub fn version(&self) -> u32 {
        self.shared.version.load(Relaxed)
    }

    pub fn get(&self, path: &VfsPath, vanilla: &VfsPath) -> VanillaStatus {
        let known = self.shared.known.lock().get(path).filter(|known| known.vanilla == *vanilla).cloned();
        if let Some(known) = known.as_ref().filter(|known| known.checked.elapsed() < TRUSTED_FOR) {
            return known.status;
        }
        let stamp = match self.shared.stamp(path) {
            Ok(stamp) => stamp,
            Err(error) => {
                tracing::debug!("No status for {path}: {error}");
                return VanillaStatus::None;
            }
        };
        let checked = Instant::now();
        if let Some(known) = known.filter(|known| known.stamp == stamp) {
            if let Some(entry) = self.shared.known.lock().get_mut(path).filter(|entry| **entry == known) {
                entry.checked = checked;
            }
            return known.status;
        }

        let is_waiting = stamp.is_some();
        let status = match !is_waiting && self.shared.vanilla.exists(vanilla) {
            true => VanillaStatus::Unchanged,
            false => VanillaStatus::None,
        };
        let known = Known { stamp, vanilla: vanilla.clone(), status, is_waiting, checked };
        self.shared.known.lock().insert(path.clone(), known);
        self.shared.changed();
        if is_waiting {
            self.enqueue(path.clone());
        }
        status
    }

    fn enqueue(&self, path: VfsPath) {
        let mut queue = self.queue.lock();
        let sender = queue.get_or_insert_with(|| {
            let (sender, receiver) = mpsc::channel();
            let shared = self.shared.clone();
            let thread = std::thread::Builder::new().name("file status".to_owned());
            if let Err(error) = thread.spawn(move || shared.run(&receiver)) {
                tracing::error!("Files can't be compared with the game's: {error}");
            }
            sender
        });
        let _ = sender.send(path);
    }

    pub fn forget(&self, path: &VfsPath) {
        if self.shared.known.lock().remove(path).is_some() {
            self.shared.changed();
        }
    }

    pub fn forget_all(&self) {
        self.shared.known.lock().clear();
        self.shared.changed();
    }
}

impl Drop for Statuses {
    fn drop(&mut self) {
        // The thread isn't waited for: a comparison can take a while
        self.shared.closed.store(true, Relaxed);
    }
}

impl Shared {
    fn changed(&self) {
        self.version.fetch_add(1, Relaxed);
    }

    fn stamp(&self, path: &VfsPath) -> io::Result<Option<Stamp>> {
        self.project.find(path)?.map(|(_, metadata)| Stamp::new(&metadata)).transpose()
    }

    fn run(&self, queue: &mpsc::Receiver<VfsPath>) {
        for path in queue {
            if self.closed.load(Relaxed) {
                return;
            }
            let Some(known) = self.known.lock().get(&path).filter(|known| known.is_waiting).cloned() else { continue };
            // A panic in a decoder would end the thread, and with it the comparison of all other files
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.compare(&path, &known.vanilla)));
            let status = match result {
                Ok(Ok(status)) => status,
                Ok(Err(error)) => {
                    tracing::warn!("Couldn't compare {path} with the game's copy: {error}");
                    VanillaStatus::None
                }
                Err(_) => VanillaStatus::None,
            };
            let is_same = self.stamp(&path).is_ok_and(|stamp| stamp == known.stamp);
            let mut all = self.known.lock();
            // Unless the file was changed, or asked for anew, in the meantime
            if let Some(entry) = all.get_mut(&path) {
                if entry.is_waiting && entry.stamp == known.stamp && entry.vanilla == known.vanilla {
                    if is_same {
                        (entry.status, entry.is_waiting) = (status, false);
                    } else {
                        all.remove(&path);
                    }
                    self.changed();
                }
            }
        }
    }

    fn compare(&self, path: &VfsPath, vanilla: &VfsPath) -> Result<VanillaStatus> {
        let Some(vanilla) = self.vanilla.try_read(vanilla)? else { return Ok(VanillaStatus::Added) };
        let Some(project) = self.project.try_read(path)? else { return Ok(VanillaStatus::Unchanged) };
        if project == vanilla {
            return Ok(VanillaStatus::Unchanged);
        }
        // The same data, compressed in another way, is unchanged too
        if is_dcx(&project) && is_dcx(&vanilla) && decompress(&project)?.0 == decompress(&vanilla)?.0 {
            return Ok(VanillaStatus::Unchanged);
        }
        Ok(VanillaStatus::Modified)
    }
}
