//! How a file compares with the one in the game's copy of its binder.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::thread;

use sb_containers::{read_file_with, Bnd4, ReadOptions};
use sb_contract::{Result, VanillaStatus};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{ProjectFiles, VfsPath};

use super::file::BhvFile;
use super::loading::is_bhv;

/// The `.bhv` entries of a binder in the game. They are read when they are asked for the first time, and then kept: the
/// game's files don't change.
#[derive(Debug, Default)]
pub(super) struct GameEntries {
    options: ReadOptions,
    is_requested: AtomicBool,
    /// By name in lower case, the entries of the same name in their order. `None` when the binder couldn't be read.
    entries: OnceLock<Option<HashMap<String, Vec<Vec<u8>>>>>,
    version: AtomicU32,
}

impl GameEntries {
    pub fn new(options: ReadOptions) -> Self {
        Self { options, ..Self::default() }
    }

    pub fn version(&self) -> u32 {
        self.version.load(Relaxed)
    }

    /// After something that changes the answer of [`compare`](Self::compare).
    pub fn changed(&self) {
        self.version.fetch_add(1, Relaxed);
    }

    pub fn compare(self: &Arc<Self>, files: &ProjectFiles, path: &VfsPath, file: &BhvFile) -> VanillaStatus {
        let Some(entries) = self.entries.get() else {
            if !self.is_requested.swap(true, Relaxed) {
                self.request(files.clone(), path.clone());
            }
            return VanillaStatus::None;
        };
        // C# calls every file added when the game's binder can't be read
        let Some(entries) = entries else { return VanillaStatus::None };
        let entries = entries.get(&to_lower_invariant(file.key()));
        match entries.and_then(|entries| entries.get(file.entry.nth)) {
            None => VanillaStatus::Added,
            Some(entry) if entry[..] == file.saved[..] => VanillaStatus::Unchanged,
            Some(_) => VanillaStatus::Modified,
        }
    }

    fn request(self: &Arc<Self>, files: ProjectFiles, path: VfsPath) {
        let shared = self.clone();
        let run = move || {
            let entries = shared.read(&files, &path);
            if let Err(error) = &entries {
                tracing::warn!("Failed to read the game's copy of {path} for vanilla comparison: {error}");
            }
            let _ = shared.entries.set(entries.ok());
            shared.changed();
        };
        if let Err(error) = thread::Builder::new().name("behavior status".to_owned()).spawn(run) {
            tracing::error!("Behaviors can't be compared with the game's: {error}");
        }
    }

    fn read(&self, files: &ProjectFiles, path: &VfsPath) -> Result<HashMap<String, Vec<Vec<u8>>>> {
        let mut entries: HashMap<_, Vec<_>> = HashMap::new();
        let Some(data) = files.vanilla().try_read(path)? else { return Ok(entries) };
        let (binder, _) = read_file_with::<Bnd4>(&data, &self.options)?;
        for entry in binder.files {
            if let Some(name) = entry.name.filter(|name| is_bhv(name)) {
                entries.entry(to_lower_invariant(&name)).or_default().push(entry.bytes);
            }
        }
        Ok(entries)
    }
}
