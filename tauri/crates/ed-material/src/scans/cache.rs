//! What both scans have in common: reading many files, and keeping what was found in the project's folder.

use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use sb_contract::{AppError, Result, TaskContext};
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::json::{self, Encoder};
use serde::de::DeserializeOwned;

/// Goes through `all` files with all processors but one, as this can take a minute. `read` gets the index of a file.
pub fn scan_files<T: Send>(cx: &TaskContext, all: usize, read: impl Fn(usize) -> T + Sync) -> Result<Vec<T>> {
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().saturating_sub(1).max(1));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    let pool = pool.map_err(|error| AppError::internal(error.to_string()))?;
    let done = AtomicUsize::new(0);
    pool.install(|| {
        let files = (0..all).into_par_iter().map(|index| {
            cx.check()?;
            let found = read(index);
            cx.progress(done.fetch_add(1, Ordering::Relaxed) + 1, all)?;
            Ok(found)
        });
        files.collect()
    })
}

fn path_of(name: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("/.smithbox/Project/Material/{name}"))
}

/// `None` when nothing was kept.
pub fn read_cache<T: DeserializeOwned>(files: &ProjectFiles, name: &str) -> Result<Option<T>> {
    let Some(data) = files.project().try_read(&path_of(name)?)? else { return Ok(None) };
    json::from_str(&json::decode(&data)).map_err(|error| AppError::invalid(error.to_string()))
}

pub fn write_cache(files: &ProjectFiles, name: &str, text: &str) -> Result<()> {
    files.write(&path_of(name)?, text.as_bytes(), &WriteOptions::NO_COPIES)
}

/// A text in JSON as .NET writes it.
pub fn quoted(text: &str) -> Result<String> {
    json::to_string(text, Encoder::Default).map_err(|error| AppError::internal(error.to_string()))
}
