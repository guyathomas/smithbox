use std::fs::{self, Metadata};
use std::io::{self, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::RwLock;
use sb_contract::{AppError, Result};
use sb_io::encoding::to_lower_invariant;

use super::guard::Directory;
use super::reserve::wait_until_written;
use super::text::{explain, missing, Text};
use super::{FileSystem, Listed, Source, VfsPath};

/// A folder on disk. Finds files whatever the case of their names, also where the system doesn't.
#[derive(Debug)]
pub(super) struct Disk {
    pub root: PathBuf,
    pub opened: Directory,
    /// The start of the names under which its files are reserved.
    reserved_as: String,
}

impl Disk {
    pub fn new(root: &Path) -> io::Result<Self> {
        let root = std::path::absolute(root)?;
        // Links are followed, so that two ways to the same folder count as one
        let opened = Directory::at(&root)?;
        let reserved_as = to_lower_invariant(&opened.resolved.to_string_lossy());
        Ok(Self { root, opened, reserved_as })
    }

    pub fn reserved_as(&self, path: &VfsPath) -> String {
        format!("{}{}", self.reserved_as, path.key())
    }

    /// Fails when the folder is gone, such as on a drive that was pulled out. Otherwise all its files would seem deleted,
    /// and the game's would be used and saved in their place.
    pub fn check_root(&self) -> io::Result<()> {
        match fs::metadata(&self.root)?.is_dir() {
            true => Ok(()),
            false => Err(ErrorKind::NotADirectory.into()),
        }
    }

    pub fn file(&self, path: &VfsPath) -> io::Result<Option<(PathBuf, Metadata)>> {
        find(&self.root, &path.parts().collect::<Vec<_>>(), &|found| found.is_file())
    }

    /// As [`file`](Self::file), with the name as it is on disk. Windows takes any case, and would rename a file that is replaced.
    pub fn named_file(&self, path: &VfsPath) -> io::Result<Option<(PathBuf, Metadata)>> {
        let Some(found) = self.file(path)? else { return Ok(None) };
        if !cfg!(any(windows, target_os = "macos")) {
            return Ok(Some(found));
        }
        let named = find_in_any_case(&self.root, &path.parts().collect::<Vec<_>>(), &|found| found.is_file())?;
        Ok(Some(named.unwrap_or(found)))
    }

    pub fn folder(&self, path: &VfsPath) -> io::Result<Option<PathBuf>> {
        let folder = find(&self.root, &path.parts().collect::<Vec<_>>(), &|found| found.is_dir())?;
        Ok(folder.map(|(folder, _)| folder))
    }

    /// Where to write a file: over the one that is there, or into the folder that is there.
    pub fn place(&self, path: &VfsPath) -> io::Result<(PathBuf, Option<Metadata>)> {
        if let Some((file, metadata)) = self.named_file(path)? {
            return Ok((file, Some(metadata)));
        }
        let mut missing = vec![path.file_name().to_owned()];
        let mut folder = path.parent();
        let mut place = loop {
            if let Some(found) = self.folder(&folder)? {
                break found;
            }
            if folder == VfsPath::root() {
                return Err(ErrorKind::NotFound.into());
            }
            missing.push(folder.file_name().to_owned());
            folder = folder.parent();
        };
        place.extend(missing.iter().rev());
        Ok((place, None))
    }
}

/// An exact match wins. Without one, a search through the folders, which Windows does by itself.
fn find(folder: &Path, parts: &[&str], wanted: &dyn Fn(&Metadata) -> bool) -> io::Result<Option<(PathBuf, Metadata)>> {
    let exact = folder.join(parts.join("/"));
    match fs::metadata(&exact) {
        Ok(found) if wanted(&found) => return Ok(Some((exact, found))),
        Ok(_) => {}
        Err(error) if is_missing(&error) => {}
        Err(error) => return Err(error),
    }
    if cfg!(windows) {
        return Ok(None);
    }
    find_in_any_case(folder, parts, wanted)
}

fn find_in_any_case(
    folder: &Path,
    parts: &[&str],
    wanted: &dyn Fn(&Metadata) -> bool,
) -> io::Result<Option<(PathBuf, Metadata)>> {
    let Some((first, rest)) = parts.split_first() else { return Ok(None) };
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if is_missing(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    let key = to_lower_invariant(first);
    let mut names = Vec::new();
    for entry in entries {
        let name = entry?.file_name();
        if name.to_str().is_some_and(|name| name == *first || to_lower_invariant(name) == key) {
            names.push(name);
        }
    }
    names.sort_by_key(|name| (name != first, name.clone()));
    for name in names {
        let path = folder.join(name);
        if !rest.is_empty() {
            if let Some(found) = find_in_any_case(&path, rest, wanted)? {
                return Ok(Some(found));
            }
            continue;
        }
        match fs::metadata(&path) {
            Ok(found) if wanted(&found) => return Ok(Some((path, found))),
            Ok(_) => {}
            Err(error) if is_missing(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

pub(super) fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// The project's folder, or the loose files of the game.
pub(super) struct Folder {
    disk: Arc<Disk>,
    /// Where the project's files are written after a crash. Files in it are read before those of the project.
    redirect: RwLock<Option<Arc<Disk>>>,
    is_project: bool,
    text: Text,
}

impl Folder {
    pub fn new(root: &Path, is_project: bool, text: Text) -> io::Result<Self> {
        let disk = Arc::new(Disk::new(root)?);
        disk.check_root()?;
        Ok(Self { disk, redirect: RwLock::default(), is_project, text })
    }

    pub fn redirect(&self, folder: &Path) -> io::Result<()> {
        let mut disk = Disk::new(folder)?;
        // A recovery folder can be inside a project, but never the project itself
        // or an alias back into the live tree.
        let inside = disk.root.starts_with(&self.disk.root);
        if inside != disk.opened.resolved.starts_with(&self.disk.opened.resolved) {
            return Err(super::guard::changed(folder));
        }
        let parent = if inside {
            self.disk.opened.check()?;
            &self.disk.root
        } else {
            disk.root.parent().ok_or_else(|| super::guard::changed(folder))?
        };
        Directory::internal(parent, &disk.root)?;
        if self.disk.opened.resolved.starts_with(&disk.opened.resolved) {
            return Err(super::guard::changed(folder));
        }
        disk.opened = disk.opened.create()?;
        *self.redirect.write() = Some(Arc::new(disk));
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.disk.root
    }

    /// The folder to write to, and whether that is the one of [`redirect`](Self::redirect).
    pub fn target(&self) -> (Arc<Disk>, bool) {
        match &*self.redirect.read() {
            Some(redirect) => (redirect.clone(), true),
            None => (self.disk.clone(), false),
        }
    }

    fn disks(&self) -> impl Iterator<Item = Arc<Disk>> {
        self.redirect.read().clone().into_iter().chain([self.disk.clone()])
    }

    /// Doesn't wait for a save.
    pub fn find(&self, path: &VfsPath) -> io::Result<Option<(PathBuf, Metadata)>> {
        for disk in self.disks() {
            if let Some(found) = disk.file(path)? {
                return Ok(Some(found));
            }
        }
        self.disk.check_root()?;
        Ok(None)
    }

    fn find_written(&self, path: &VfsPath) -> Result<Option<PathBuf>> {
        for disk in self.disks() {
            wait_until_written(&disk.reserved_as(path));
        }
        let found = self.find(path).map_err(|error| self.explain(path, error))?;
        Ok(found.map(|(file, _)| file))
    }

    fn explain(&self, path: &VfsPath, error: io::Error) -> AppError {
        explain(&self.text, "VFS_Read_Failed", path.as_str(), error).with_details(self.disk.root.display().to_string())
    }
}

impl FileSystem for Folder {
    fn try_read(&self, path: &VfsPath) -> Result<Option<Arc<[u8]>>> {
        let Some(file) = self.find_written(path)? else { return Ok(None) };
        let data = fs::read(file).map_err(|error| self.explain(path, error))?;
        Ok(Some(data.into()))
    }

    fn try_read_part(&self, path: &VfsPath, offset: usize, length: usize) -> Result<Option<Vec<u8>>> {
        let Some(file) = self.find_written(path)? else { return Ok(None) };
        let read = || {
            let mut file = fs::File::open(file)?;
            file.seek(io::SeekFrom::Start(offset as u64))?;
            let mut data = Vec::new();
            file.take(length as u64).read_to_end(&mut data)?;
            if data.len() < length {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            Ok(data)
        };
        read().map(Some).map_err(|error: io::Error| self.explain(path, error))
    }

    fn exists(&self, path: &VfsPath) -> bool {
        self.find_written(path).map_or_else(
            |error| {
                // If it seemed missing, the caller would go on with the game's file, or make a new one
                tracing::warn!("{error}");
                true
            },
            |file| file.is_some(),
        )
    }

    fn list(&self, folder: &VfsPath) -> Result<Vec<Listed>> {
        let mut listed = Vec::new();
        for disk in self.disks() {
            let result = disk.check_root().and_then(|()| read_names(&disk, folder, &mut listed));
            result.map_err(|error| self.explain(folder, error))?;
        }
        Ok(super::sorted(listed))
    }

    fn missing(&self, path: &VfsPath) -> AppError {
        missing(&self.text, path)
    }

    fn source(&self, path: &VfsPath) -> Option<Source> {
        let file = self.find_written(path).ok().flatten()?;
        Some(if self.is_project { Source::Project(file) } else { Source::GameFolder(file) })
    }
}

fn read_names(disk: &Disk, folder: &VfsPath, listed: &mut Vec<Listed>) -> io::Result<()> {
    let Some(found) = disk.folder(folder)? else { return Ok(()) };
    for entry in fs::read_dir(found)? {
        let entry = entry?;
        // A name that isn't a path here couldn't be opened either
        let Some(name) = entry.file_name().to_str().filter(|name| folder.join(name).is_ok()).map(str::to_owned) else {
            tracing::warn!("Left out {}, whose name isn't allowed", entry.path().display());
            continue;
        };
        // Of the target, if it is a link. A link to nothing is left out
        match fs::metadata(entry.path()) {
            Ok(metadata) => listed.push(Listed { name, is_folder: metadata.is_dir() }),
            Err(error) if is_missing(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
