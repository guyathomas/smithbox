use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use chrono::Local;
use sb_contract::{AppError, Host, ProjectId, Result, SaveScope, TaskContext, UnsavedFile};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::settings::AppData;

use super::history::{histories, Edit};

/// A save that was already running, and the saves started here. Large binders take a while to compress.
const RUNNING_SAVE: Duration = Duration::from_secs(30);
const SAVES: Duration = Duration::from_secs(120);

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// `true` while [`recover`] saves. The user can't be asked anything then.
pub fn is_recovering() -> bool {
    ACTIVE.load(SeqCst)
}

/// A project that was open when the program crashed.
pub struct Crashed {
    pub id: ProjectId,
    pub name: String,
}

/// After a crash, saves what is unsaved in the open projects into `<project>/.recovery/<time>`, laid out like the project
/// (`CrashRecovery.cs`). The project's own files aren't changed, as the crash may have left the data half edited: the user
/// decides what to copy back. The program has to end afterwards.
///
/// Gives the lines for the crash dialog and log, in English like those; none when nothing was unsaved. Never fails, and
/// takes 150 seconds for a project at most. The work is done on other threads, but a lock that the calling thread
/// holds still stops it. A crash while it runs doesn't start another.
pub fn recover(host: &Arc<Host>, projects: Vec<Crashed>) -> Vec<String> {
    recover_with(host, projects, &AppData::root().join("Recovery"), RUNNING_SAVE, SAVES)
}

fn recover_with(
    host: &Arc<Host>,
    projects: Vec<Crashed>,
    fallback: &Path,
    running_save: Duration,
    saves: Duration,
) -> Vec<String> {
    if ACTIVE.swap(true, SeqCst) {
        return Vec::new();
    }
    let (send, receive) = mpsc::channel();
    let count = projects.len();
    let mut open = BTreeMap::new();
    let end = Instant::now() + running_save + saves;
    for (index, project) in projects.into_iter().enumerate() {
        open.insert(index, project.name.clone());
        let (send, cx) = (send.clone(), TaskContext::detached(host, Some(project.id)));
        let fallback = fallback.to_owned();
        std::thread::spawn(move || {
            let result =
                catch_unwind(AssertUnwindSafe(|| recover_one(&cx, &project.name, &fallback, running_save, end)));
            let _ = send.send((index, result));
        });
    }
    let failed =
        |name: &str, reason: &str| vec![format!("The unsaved changes of \"{name}\" couldn't be recovered: {reason}")];
    let mut notices = BTreeMap::new();
    while notices.len() < count {
        let left = end.saturating_duration_since(Instant::now());
        let Ok((index, result)) = receive.recv_timeout(left) else { break };
        let name = open.remove(&index).unwrap_or_default();
        let lines = match result {
            Ok(Ok(lines)) => lines,
            Ok(Err(_)) if Instant::now() >= end => failed(&name, "it took too long"),
            Ok(Err(error)) => failed(&name, &error.to_string()),
            Err(_) => failed(&name, "another error came up"),
        };
        notices.insert(index, lines);
    }
    for (index, name) in open {
        notices.insert(index, failed(&name, "it took too long"));
    }
    ACTIVE.store(false, SeqCst);
    notices.into_values().flatten().collect()
}

fn recover_one(
    cx: &TaskContext,
    name: &str,
    fallback: &Path,
    running_save: Duration,
    end: Instant,
) -> Result<Vec<String>> {
    // The crashing thread can own a project lock until after recover_with
    // returns. Such a worker must not resume and start a save at that point.
    // ACTIVE could already describe a subsequent recovery.
    let check = || if Instant::now() < end { Ok(()) } else { Err(AppError::cancelled()) };
    let turn = cx.edit(|project| {
        check()?;
        Ok(histories(project).turn.clone())
    })?;
    // It writes to the project, as the user asked. One that doesn't finish keeps its changes marked as unsaved
    if !turn.wait(running_save) {
        check()?;
        turn.open();
    }
    // When it can't be taken back, it is saved like an edit
    if let Err(error) = cx.edit(|project| {
        check()?;
        Ok(project.take_back())
    })? {
        tracing::error!("A live value couldn't be taken back: {error}");
    }
    check()?;
    let unsaved = unsaved(cx)?;
    if unsaved.is_empty() {
        return Ok(Vec::new());
    }
    let files = cx.read(|project| Ok(project.parts.get::<ProjectFiles>()?.clone()))?;
    check()?;
    let folder = make_folder(&files, name, fallback)?;
    check()?;
    files.redirect_writes(&folder)?;

    for editor in cx.shared().editors().iter().filter(|editor| unsaved.contains_key(editor.id())) {
        check()?;
        // What failed is still unsaved, and listed below
        match catch_unwind(AssertUnwindSafe(|| editor.save(cx, SaveScope::All))) {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => tracing::error!("Couldn't recover the unsaved changes of {}: {error}", editor.id()),
            Err(_) => tracing::error!("Couldn't recover the unsaved changes of {}", editor.id()),
        }
    }

    let mut lines = vec![
        format!("The recovery folder for \"{name}\" is \"{}\".", folder.display()),
        "Back up your mod, then compare the recovered files with your current files before restoring any changes."
            .to_owned(),
    ];
    for (editor, files) in self::unsaved(cx)? {
        let names: Vec<_> = files.into_iter().map(|file| file.name).collect();
        lines.push(format!("Not recovered from {editor}: {}", names.join(", ")));
    }
    Ok(lines)
}

/// By the id of the editor. One editor that fails doesn't hide the others.
fn unsaved(cx: &TaskContext) -> Result<BTreeMap<&'static str, Vec<UnsavedFile>>> {
    cx.read(|project| {
        let mut all = BTreeMap::new();
        for editor in project.shared.editors() {
            match catch_unwind(AssertUnwindSafe(|| editor.unsaved(project))) {
                Ok(files) if files.is_empty() => {}
                Ok(files) => drop(all.insert(editor.id(), files)),
                Err(_) => tracing::error!("{} can't say what is unsaved", editor.id()),
            }
        }
        Ok(all)
    })
}

/// In the project, where the user will look, or else (read-only, a full disk) in the program's own folder.
fn make_folder(files: &ProjectFiles, name: &str, fallback: &Path) -> io::Result<PathBuf> {
    let time = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    // Do not recreate a moved project or put its edits in another project that took its place.
    let project = files.check_unlinked(&VfsPath::root()).map_err(|error| io::Error::other(error.to_string()));
    project.and_then(|()| make_writable(&files.root().join(".recovery"), &time)).or_else(|error| {
        tracing::warn!("The recovered files can't go into the project: {error}");
        let safe = |c: char| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c };
        let name: String = name.chars().take(100).map(safe).collect();
        make_writable(fallback, format!("{time} {name}").trim_end_matches([' ', '.']))
    })
}

fn make_writable(parent: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(parent)?;
    let metadata = parent.symlink_metadata()?;
    #[cfg(windows)]
    let linked = std::os::windows::fs::MetadataExt::file_attributes(&metadata) & 0x400 != 0;
    #[cfg(not(windows))]
    let linked = metadata.is_symlink();
    if linked || !metadata.is_dir() {
        return Err(io::Error::other(format!("Invalid recovery directory: {}", parent.display())));
    }
    let mut folder = parent.join(name);
    let mut number = 2;
    while let Err(error) = fs::create_dir(&folder) {
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        folder = parent.join(format!("{name}_{number}"));
        number += 1;
    }
    use std::io::Write;
    let mut about = fs::File::create_new(folder.join("About these files.txt"))?;
    about.write_all(
        b"Smithbox closed because of an error. This folder contains recovered edits.\n\
          The mod's own files weren't changed. Back them up before restoring these files.\n\
          Compare your current files with these copies, especially if another program edited them.\n",
    )?;
    Ok(folder)
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
