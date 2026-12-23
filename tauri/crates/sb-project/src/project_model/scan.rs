use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use sb_contract::InFile;
use sb_io::encoding::to_lower_invariant;

use super::locator::{FileData, FileEntry};
use super::names::split_extension;
use crate::vfs::{Text, VfsPath, Warning};

/// Copies that a save leaves, and files it is writing.
const LEFT_OUT: [&str; 5] = ["bak", "prev", "temp", "old", "tmp"];

struct Folder {
    disk: PathBuf,
    path: VfsPath,
    /// Where the links on the way here lead, to see one that leads back.
    links: Vec<PathBuf>,
}

/// The files of the game in the project's folder: not those beside its folders, and nothing in folders that begin with a dot,
/// which belong to Smithbox and other tools. A folder that can't be read is a warning.
pub(super) fn scan(root: &Path, text: &Text) -> (Vec<FileEntry>, Vec<Warning>) {
    let archive: Arc<str> = root.file_name().unwrap_or_default().to_string_lossy().into();
    let mut found = Vec::new();
    let mut warnings = Vec::new();
    let mut folders = VecDeque::from([Folder { disk: root.to_owned(), path: VfsPath::root(), links: Vec::new() }]);
    while let Some(folder) = folders.pop_front() {
        match read_folder(&folder, &archive, &mut found) {
            Ok(inner) => folders.extend(inner),
            Err(error) => {
                let name = folder.disk.display().to_string();
                let message = text("PROJECT_Scan_Folder_Skipped", &[&name, &error.to_string()]);
                warnings.push(Warning { message, error: Err::<(), _>(error).in_file(&folder.disk).err() });
            }
        }
    }
    (found, warnings)
}

fn read_folder(folder: &Folder, archive: &Arc<str>, found: &mut Vec<FileEntry>) -> io::Result<Vec<Folder>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(&folder.disk)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        let mut kind = entry.file_type()?;
        let mut link = None;
        if kind.is_symlink() {
            // One that leads nowhere is left out
            let Ok(target) = entry.path().canonicalize() else { continue };
            kind = fs::metadata(&target)?.file_type();
            link = Some(target);
        }
        entries.push((to_lower_invariant(&name), name, kind.is_dir(), link));
    }
    // By name, so that the lists don't depend on the system
    entries.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));

    let is_root = folder.path == VfsPath::root();
    let mut inner = Vec::new();
    for (_, name, is_folder, link) in entries {
        if is_folder && name.starts_with('.') || !is_folder && (is_root || is_left_out(&name)) {
            continue;
        }
        let path = match folder.path.join(&name) {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!("Left out a file of the project: {error}");
                continue;
            }
        };
        if !is_folder {
            found.push(entry_of(path, archive));
            continue;
        }
        let mut links = folder.links.clone();
        if let Some(target) = link {
            let here = folder.disk.canonicalize()?;
            if here.starts_with(&target) || links.contains(&target) {
                continue;
            }
            links.push(target);
        }
        inner.push(Folder { disk: folder.disk.join(&name), path, links });
    }
    Ok(inner)
}

fn is_left_out(name: &str) -> bool {
    let extension = split_extension(name).1;
    LEFT_OUT.iter().any(|left_out| left_out.eq_ignore_ascii_case(extension))
}

pub(super) fn entry_of(path: VfsPath, archive: &Arc<str>) -> FileEntry {
    let (mut name, mut extension) = split_extension(path.file_name());
    if extension.eq_ignore_ascii_case("dcx") {
        let inner = split_extension(name);
        if !inner.1.is_empty() {
            (name, extension) = inner;
        }
    }
    FileData {
        name: name.to_owned(),
        extension: to_lower_invariant(extension).into(),
        archive: archive.clone(),
        is_added: true,
        path,
    }
    .into()
}
