//! Optional, synchronous project diagnostics (LoadTrace.cs). A failed write must never stop a load.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Local;
use parking_lot::Mutex;
use sb_contract::{Result, Shared};
use sb_settings::Settings;

use super::Version;

const NAME: &str = "project_load_log.txt";

#[derive(Default)]
struct Readers {
    active: usize,
    stop: Option<Sender<()>>,
}

#[derive(Default)]
struct Log {
    folders: OnceLock<Vec<PathBuf>>,
    output: OnceLock<Option<Mutex<Output>>>,
    readers: Mutex<Readers>,
}

struct Output {
    file: File,
    start: Instant,
}

/// The standalone test host never consults the user's application directory.
pub(super) fn configure(shared: &Shared, folders: Vec<PathBuf>) {
    let _ = shared.get::<Log>().folders.set(folders);
}

pub(super) fn folders(executable: Option<PathBuf>, data: &Path) -> Vec<PathBuf> {
    // Changing anything inside a macOS app bundle can invalidate its signature.
    let program = executable.as_deref().and_then(Path::parent).filter(|dir| {
        !dir.ancestors()
            .any(|part| part.extension().is_some_and(|ext| ext.as_encoded_bytes().eq_ignore_ascii_case(b"app")))
    });
    program.into_iter().chain([data]).map(Path::to_owned).collect()
}

fn enabled(shared: &Shared) -> bool {
    shared.get::<Settings>().program.Logger_Enable_Project_Load_Log
}

fn open(folder: &Path, version: &str) -> io::Result<Mutex<Output>> {
    fs::create_dir_all(folder)?;
    let path = folder.join(NAME);
    // Keep the previous session, as for Smithbox.log. Never follow a symlink when creating a diagnostic file.
    if let Ok(meta) = path.symlink_metadata() {
        if !meta.is_file() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        fs::rename(&path, folder.join("project_load_log.previous.txt"))?;
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    writeln!(file, "Smithbox {version} project load log, {}", Local::now().format("%Y-%m-%d %H:%M:%S"))?;
    let cores = thread::available_parallelism().map(usize::from).unwrap_or(1);
    writeln!(file, "OS: {}, 64-bit: {}, cores: {cores}", std::env::consts::OS, usize::BITS == 64)?;
    Ok(Mutex::new(Output { file, start: Instant::now() }))
}

fn write(shared: &Shared, log: &Log, message: &str) {
    if !enabled(shared) {
        return;
    }
    let output = log.output.get_or_init(|| {
        let version = shared.get::<Version>();
        let version = if version.0.is_empty() { env!("CARGO_PKG_VERSION") } else { &version.0 };
        log.folders.get()?.iter().find_map(|folder| open(folder, version).ok())
    });
    let Some(output) = output else { return };
    let mut out = output.lock();
    let elapsed = out.start.elapsed().as_secs_f64();
    let metric = if cfg!(windows) { "private commit" } else { "virtual" };
    let memory = match memory_stats::memory_stats() {
        Some(stats) => format!("working set {} MB, {metric} {} MB", stats.physical_mem >> 20, stats.virtual_mem >> 20),
        None => "memory unavailable".to_owned(),
    };
    let thread = thread::current().id();
    let message = message.replace(['\r', '\n'], " ");
    let _ = writeln!(out.file, "[{elapsed:8.2}s] [{thread:?}] [{memory}] {message}");
    let _ = out.file.flush();
}

/// Only one sampler while overlapping projects load. The last guard disconnects the receiver immediately.
pub(super) struct Trace {
    shared: Shared,
    log: Arc<Log>,
    name: String,
}

impl Trace {
    pub(super) fn begin(shared: &Shared, name: &str) -> Self {
        let log = shared.get::<Log>();
        let mut readers = log.readers.lock();
        if readers.active == 0 && enabled(shared) {
            let (send, receive) = mpsc::channel();
            let shared = shared.clone();
            let log = log.clone();
            if thread::Builder::new()
                .name("project load memory".to_owned())
                .spawn(move || {
                    while let Err(RecvTimeoutError::Timeout) = receive.recv_timeout(Duration::from_secs(1)) {
                        write(&shared, &log, "memory sample");
                    }
                })
                .is_ok()
            {
                readers.stop = Some(send);
            }
        }
        readers.active += 1;
        drop(readers);
        Self { shared: shared.clone(), log, name: name.to_owned() }
    }

    pub(super) fn note(&self, message: &str) {
        write(&self.shared, &self.log, &format!("{}: {message}", self.name));
    }

    pub(super) fn run<T>(&self, label: &str, work: impl FnOnce() -> Result<T>) -> Result<T> {
        self.note(&format!("{label}: start"));
        let result = work();
        match &result {
            Ok(_) => self.note(&format!("{label}: done (ok)")),
            Err(error) => self.note(&format!("{label}: failed ({error})")),
        }
        result
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        let mut readers = self.log.readers.lock();
        readers.active -= 1;
        if readers.active == 0 {
            readers.stop = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_files_stay_out_of_signed_bundles() {
        let data = Path::new("data");
        assert_eq!(folders(None, data), [data]);
        assert_eq!(folders(Some("Smithbox.app/Contents/MacOS/smithbox".into()), data), [data]);
        assert_eq!(folders(Some("portable/smithbox.exe".into()), data), [Path::new("portable"), data]);
    }
}
