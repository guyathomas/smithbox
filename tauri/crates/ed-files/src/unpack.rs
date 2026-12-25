//! The files of the game's archives as loose files, and removing them again (`FileUnpackerTool.cs`).
//!
//! A list in the folder says which files this made, and only those are ever removed. The C# program reads and writes the same
//! list.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use sb_contract::{AppError, Part, Project, Registry, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, Source, VfsPath};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::container::read_exact;
use crate::tree::FileTree;

const MANIFEST: &str = ".smithbox_unpack_manifest.txt";
const HEADER: &str = "# Smithbox unpack manifest: files created by the File Browser unpacker";
/// Stands for the files beside the folders of the game.
const ROOT: &str = "/";
const REMOVERS: usize = 6;

/// What the tool shows, whichever view it is in.
#[derive(Debug, Default)]
pub struct Unpacking(Arc<Mutex<State>>);

impl Part for Unpacking {}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(rename = "UnpackState")]
pub struct State {
    pub running: Option<Work>,
    /// How the last one went.
    pub summary: Option<String>,
    /// The files that couldn't be unpacked, and why.
    pub failed: Vec<FailedUnpack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "UnpackWork")]
pub enum Work {
    Unpacking,
    Deleting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FailedUnpack {
    pub path: String,
    pub error: String,
}

/// A folder of the game that can be chosen. `/` stands for the files beside the folders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct UnpackFolder {
    pub name: String,
    pub files: usize,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "UnpackRequest")]
pub struct Request {
    /// Names of [`UnpackFolder`]s.
    pub folders: Vec<String>,
}

/// So that only one works at a time. The state says what it was when this goes.
struct Running(Arc<Mutex<State>>);

impl Running {
    fn start(cx: &TaskContext, work: Work) -> Result<Self> {
        let state = cx.edit(|project| Ok(project.parts.get_or_default::<Unpacking>().0.clone()))?;
        {
            let mut state = state.lock();
            let words = cx.shared().get::<Localization>();
            match state.running {
                Some(Work::Unpacking) => {
                    return Err(AppError::refused(words.get("FILE_FileUnpacker_Game_Data_Already_Unpacked")));
                }
                Some(Work::Deleting) => {
                    return Err(AppError::refused(words.get("FILE_FileUnpacker_Game_Files_Being_Deleted")));
                }
                None => {}
            }
            *state = State { running: Some(work), ..State::default() };
        }
        Ok(Self(state))
    }

    fn end(&self, summary: String, failed: Vec<FailedUnpack>) {
        tracing::info!("{summary}");
        *self.0.lock() = State { running: None, summary: Some(summary), failed };
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.lock().running = None;
    }
}

/// `/map/` of `/map/mapstudio/a.msb`, without the last slash.
fn top_folder(path: &VfsPath) -> String {
    let mut parts = path.parts();
    match (parts.next(), parts.next()) {
        (Some(folder), Some(_)) => format!("/{folder}"),
        _ => ROOT.to_owned(),
    }
}

/// The files of the game's own dictionary, each once.
fn game_files(project: &Project) -> Result<Vec<VfsPath>> {
    let tree = project.parts.get::<FileTree>()?;
    Ok(tree.files().filter(|file| !file.entry.is_added).map(|file| file.entry.path.clone()).collect())
}

fn folders(project: &Project) -> Result<Vec<UnpackFolder>> {
    let mut found = BTreeMap::<String, UnpackFolder>::new();
    for path in game_files(project)? {
        let name = top_folder(&path);
        let folder = found.entry(to_lower_invariant(&name)).or_insert(UnpackFolder { name, files: 0 });
        folder.files += 1;
    }
    Ok(found.into_values().collect())
}

/// The folder of the settings, or else that of the game.
fn target(cx: &TaskContext) -> Result<PathBuf> {
    let folder = cx.shared().get::<Settings>().file_browser.UnpackDirectory.trim().to_owned();
    if !folder.is_empty() {
        return Ok(PathBuf::from(folder));
    }
    cx.read(|project| Ok(PathBuf::from(&project.parts.get::<ProjectModel>()?.descriptor.data_path)))
}

/// A path of the list in the folder. `None` for one that leads out of it.
fn under(root: &Path, path: &str) -> Option<PathBuf> {
    let path = VfsPath::new(path).ok().filter(|path| *path != VfsPath::root())?;
    Some(root.join(path.relative()))
}

/// The paths of the list, by themselves in lower case.
fn read_manifest(root: &Path) -> std::io::Result<BTreeMap<String, String>> {
    let text = match fs::read(root.join(MANIFEST)) {
        Ok(data) => String::from_utf8_lossy(&data).into_owned(),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
    };
    let lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    let paths = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    Ok(paths.map(|path| (to_lower_invariant(path), path.to_owned())).collect())
}

fn write_manifest(root: &Path, paths: &BTreeMap<String, String>) -> std::io::Result<()> {
    let file = root.join(MANIFEST);
    if paths.is_empty() {
        return match fs::remove_file(file) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let lines: String = paths.values().map(|path| format!("{path}\n")).collect();
    // Beside it first: without the list nothing could be removed any more
    let new = root.join(format!("{MANIFEST}.new"));
    fs::write(&new, format!("{HEADER}\n{lines}"))?;
    fs::rename(new, file)
}

/// `threads` at a time do `work` with each of `items`, in their order, until the task is cancelled.
fn each<T: Sync>(cx: &TaskContext, threads: usize, items: &[T], message: &str, work: impl Fn(&T) + Sync) {
    let words = cx.shared().get::<Localization>();
    let (next, done, is_over) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
    let worker = || {
        while !is_over.load(Relaxed) {
            let Some(item) = items.get(next.fetch_add(1, Relaxed)) else { break };
            work(item);
            let done = done.fetch_add(1, Relaxed) + 1;
            cx.message(words.format(message, &[&done, &items.len()]));
            if cx.progress(done, items.len()).is_err() {
                is_over.store(true, Relaxed);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads.min(items.len()) {
            scope.spawn(worker);
        }
    });
}

struct Item {
    path: VfsPath,
    file: PathBuf,
    is_archived: bool,
}

enum Unpacked {
    Written,
    /// There was a file already.
    Skipped,
}

fn unpack(cx: &TaskContext, request: &Request) -> Result<()> {
    let running = Running::start(cx, Work::Unpacking)?;
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("FILE_FileUnpacker_Unpack"));
    let root = target(cx)?;
    let shown = root.to_string_lossy().into_owned();
    let started = Instant::now();
    let chosen: BTreeSet<String> = request.folders.iter().map(|name| to_lower_invariant(name)).collect();
    let (files, paths) = cx.read(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        let mut paths = game_files(project)?;
        paths.retain(|path| chosen.contains(&to_lower_invariant(&top_folder(path))));
        Ok((files, paths))
    })?;

    let stopped = |error: std::io::Error| {
        AppError::internal(words.format("FILE_FileUnpacker_Unpack_Failed", &[&shown])).with_details(error.to_string())
    };
    fs::create_dir_all(&root).map_err(stopped)?;
    let is_new = !root.join(MANIFEST).exists();
    let manifest = fs::OpenOptions::new().create(true).append(true).open(root.join(MANIFEST));
    let mut manifest = manifest.map_err(stopped)?;
    if is_new {
        writeln!(manifest, "{HEADER}").map_err(stopped)?;
    }
    let manifest = Mutex::new(manifest);

    let items = plan(&files, &root, paths);
    // Once for each, and not for each file. One that can't be made shows with its files
    let folders: BTreeSet<_> = items.iter().filter_map(|item| item.file.parent()).collect();
    folders.into_iter().for_each(|folder| _ = fs::create_dir_all(folder));

    let failed = Mutex::new(Vec::new());
    let (written, skipped) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let threads = cx.shared().get::<Settings>().file_browser.FileBrowser_Unpack_Threads.clamp(1, 64) as usize;
    each(cx, threads, &items, "FILE_FileUnpacker_Unpacking_Status", |item| {
        // A file that can't be noted doesn't stay: nothing would remove it later
        let note = || writeln!(manifest.lock(), "{}", item.path.as_str());
        match unpack_one(&files, item, note) {
            Ok(Unpacked::Written) => _ = written.fetch_add(1, Relaxed),
            Ok(Unpacked::Skipped) => _ = skipped.fetch_add(1, Relaxed),
            Err(error) => {
                failed.lock().push(FailedUnpack { path: item.path.as_str().to_owned(), error: error.message });
            }
        }
    });

    let is_cancelled = cx.check().is_err();
    let mut failed = failed.into_inner();
    failed.sort_by(|a, b| a.path.cmp(&b.path));
    failed.iter().for_each(|FailedUnpack { path, error }| tracing::error!("{path}: {error}"));
    let key = match is_cancelled {
        true => "FILE_FileUnpacker_Unpack_Summary_Cancelled",
        false => "FILE_FileUnpacker_Unpack_Summary",
    };
    let seconds = started.elapsed().as_secs();
    let time = format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60);
    let (written, skipped) = (written.into_inner(), skipped.into_inner());
    let summary = words.format(key, &[&written, &skipped, &failed.len(), &shown, &time]);
    running.end(summary, failed);
    cx.check()
}

/// In the order of the archives, so that each is read from its start to its end. Files that aren't in one come last.
fn plan(files: &ProjectFiles, root: &Path, paths: Vec<VfsPath>) -> Vec<Item> {
    let mut archives = HashMap::new();
    let mut items: Vec<_> = paths
        .into_iter()
        .map(|path| {
            let stored = files.archives().stored(&path);
            let order = stored.as_ref().and_then(|stored| match &stored.source {
                Source::Archive(archive) => {
                    let next = archives.len();
                    Some((*archives.entry(archive.clone()).or_insert(next), stored.offset))
                }
                _ => None,
            });
            let file = root.join(path.relative());
            let item = Item { is_archived: stored.is_some(), file, path };
            (order.unwrap_or((usize::MAX, 0)), item)
        })
        .collect();
    items.sort_by(|(a, one), (b, other)| (a, one.path.key()).cmp(&(b, other.path.key())));
    items.into_iter().map(|(_, item)| item).collect()
}

fn unpack_one(files: &ProjectFiles, item: &Item, note: impl FnOnce() -> std::io::Result<()>) -> Result<Unpacked> {
    let failed = |error: std::io::Error| AppError::internal(error.to_string());
    let mut output = match fs::OpenOptions::new().write(true).create_new(true).open(&item.file) {
        Ok(output) => output,
        Err(error) if error.kind() == ErrorKind::AlreadyExists || item.file.exists() => return Ok(Unpacked::Skipped),
        Err(error) => return Err(failed(error)),
    };
    let written = (|| {
        let fs = if item.is_archived { files.archives() } else { files.vanilla() };
        output.write_all(&read_exact(fs, &item.path)?).map_err(failed)?;
        note().map_err(failed)
    })();
    if written.is_err() {
        drop(output);
        // This made it a moment ago. Why it wasn't written is what counts
        let _ = fs::remove_file(&item.file);
    }
    written.map(|()| Unpacked::Written)
}

/// How many files `file/unpack/delete` would remove, and where, as a question for the user.
fn question(cx: &TaskContext) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    let root = target(cx)?;
    let paths = manifest_of(&words, &root)?;
    Ok(words.format("FILE_FileUnpacker_Delete_Confirm", &[&paths.len(), &root.to_string_lossy().as_ref()]))
}

/// Refuses when there is none: then nobody knows which files are the unpacker's.
fn manifest_of(words: &Localization, root: &Path) -> Result<BTreeMap<String, String>> {
    let shown = root.to_string_lossy();
    let paths = read_manifest(root).map_err(|error| {
        let file = root.join(MANIFEST);
        let message = words.format("FILE_FileUnpacker_Manifest_Read_Failed", &[&file.to_string_lossy().as_ref()]);
        AppError::internal(message).with_details(error.to_string())
    })?;
    if paths.is_empty() {
        return Err(AppError::refused(words.format("FILE_FileUnpacker_No_Manifest", &[&shown.as_ref()])));
    }
    Ok(paths)
}

/// Removes the files of the list, and the folders that are empty then.
fn delete(cx: &TaskContext) -> Result<()> {
    let running = Running::start(cx, Work::Deleting)?;
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("FILE_FileUnpacker_Delete"));
    let root = target(cx)?;
    let shown = root.to_string_lossy().into_owned();
    let mut left = manifest_of(&words, &root)?;
    let paths: Vec<_> = left.iter().map(|(key, path)| (key.clone(), path.clone())).collect();

    let (gone, folders) = (Mutex::new(Vec::new()), Mutex::new(BTreeSet::new()));
    let failed = AtomicUsize::new(0);
    each(cx, REMOVERS, &paths, "FILE_FileUnpacker_Deleting_Status", |(key, path)| {
        let Some(file) = under(&root, path) else {
            failed.fetch_add(1, Relaxed);
            tracing::error!("{}", words.format("FILE_FileUnpacker_Invalid_Path_Delete", &[&path.as_str()]));
            return;
        };
        match fs::remove_file(&file) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                failed.fetch_add(1, Relaxed);
                tracing::error!("{} {error}", words.format("FILE_FileUnpacker_Failed_File_Delete", &[&path.as_str()]));
            }
            _ => {
                gone.lock().push(key.clone());
                folders.lock().extend(file.parent().map(Path::to_owned));
            }
        }
    });

    let is_cancelled = cx.check().is_err();
    let removed = remove_empty(&words, &root, folders.into_inner());
    let gone = gone.into_inner();
    for key in &gone {
        left.remove(key);
    }
    if let Err(error) = write_manifest(&root, &left) {
        let file = root.join(MANIFEST);
        let message = words.format("FILE_FileUnpacker_Manifest_Write_Failed", &[&file.to_string_lossy().as_ref()]);
        tracing::error!("{message} {error}");
    }
    let key = match is_cancelled {
        true => "FILE_FileUnpacker_Delete_Summary_Cancelled",
        false => "FILE_FileUnpacker_Delete_Summary",
    };
    let summary = words.format(key, &[&gone.len(), &removed, &failed.into_inner(), &shown]);
    running.end(summary, Vec::new());
    cx.check()
}

/// These folders and those above them, below the root, that have nothing in them.
fn remove_empty(words: &Localization, root: &Path, folders: BTreeSet<PathBuf>) -> usize {
    let mut removed = 0;
    // A folder comes after those above it, so from the end the deepest are first
    for folder in folders.into_iter().rev() {
        for folder in folder.ancestors().take_while(|folder| *folder != root && folder.starts_with(root)) {
            // Only an empty folder can be removed like this
            match fs::read_dir(folder).map(|mut entries| entries.next().is_none()) {
                Ok(true) => {}
                Ok(false) | Err(_) => break,
            }
            if let Err(error) = fs::remove_dir(folder) {
                let name = folder.to_string_lossy();
                let message = words.format("FILE_FileUnpacker_Failed_Folder_Delete", &[&name.as_ref()]);
                tracing::error!("{message} {error}");
                break;
            }
            removed += 1;
        }
    }
    removed
}

pub fn register(r: &mut Registry) {
    r.query("file/unpack/folders", |project, (): ()| folders(project));
    r.query("file/unpack/state", |project, (): ()| Ok(project.parts.get::<Unpacking>()?.0.lock().clone()));
    r.task("file/unpack/folder", |cx, (): ()| Ok(target(&cx)?.to_string_lossy().into_owned()));
    r.task("file/unpack", |cx, request: Request| unpack(&cx, &request));
    r.task("file/unpack/question", |cx, (): ()| question(&cx));
    r.task("file/unpack/delete", |cx, (): ()| delete(&cx));
}
