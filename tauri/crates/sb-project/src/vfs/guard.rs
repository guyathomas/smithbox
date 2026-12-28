//! A project can use a stable alias. Keep checking the folder and file chosen for this save,
//! including while unwinding earlier publications after a later one failed.
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_settings::settings::{FileIdentity, FileStamp};

use super::disk::Disk;
use super::journal::Publication;
use super::VfsPath;

pub(super) fn changed(path: &Path) -> io::Error {
    io::Error::other(format!("The destination changed during the save: {}", path.display()))
}

#[derive(Debug, Clone)]
pub(super) struct Directory {
    path: PathBuf,
    pub resolved: PathBuf,
    /// The closest existing directory when the path was selected.
    anchor: PathBuf,
    identity: FileIdentity,
}

impl Directory {
    pub fn at(path: &Path) -> io::Result<Self> {
        for parent in path.ancestors() {
            match parent.symlink_metadata() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
                Ok(_) => {}
            }
            let anchor = parent.canonicalize()?;
            let meta = anchor.metadata()?;
            if !meta.is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            let identity = FileIdentity::at(&anchor, &meta)?;
            let rest = path.strip_prefix(parent).map_err(io::Error::other)?;
            let resolved = if rest.as_os_str().is_empty() { anchor.clone() } else { anchor.join(rest) };
            return Ok(Self { path: path.to_owned(), resolved, anchor, identity });
        }
        Err(io::ErrorKind::NotFound.into())
    }

    pub fn check(&self) -> io::Result<()> {
        let current = Self::at(&self.path)?;
        if self.resolved != current.resolved
            || (self.anchor == current.anchor && self.identity != current.identity)
            || (self.anchor != current.anchor
                && (!current.anchor.starts_with(&self.anchor)
                    || FileIdentity::at(&self.anchor, &self.anchor.metadata()?)? != self.identity))
        {
            return Err(changed(&self.path));
        }
        Ok(())
    }

    pub fn create(&self) -> io::Result<Self> {
        self.check()?;
        if self.anchor != self.resolved {
            fs::create_dir_all(&self.resolved)?;
            self.check()?;
        }
        Self::at(&self.path)
    }

    /// Editor bookkeeping always belongs under the selected project.
    pub fn internal(root: &Path, folder: &Path) -> io::Result<Self> {
        let relative = folder.strip_prefix(root).map_err(io::Error::other)?;
        let mut part = root.to_owned();
        for name in relative {
            part.push(name);
            let metadata = match part.symlink_metadata() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => break,
                result => result?,
            };
            #[cfg(windows)]
            let link = std::os::windows::fs::MetadataExt::file_attributes(&metadata) & 0x400 != 0;
            #[cfg(not(windows))]
            let link = metadata.is_symlink();
            if link {
                return Err(changed(&part));
            }
        }
        Self::at(folder)
    }

    pub fn version(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        (&self.resolved, &self.identity).hash(&mut hash);
        hash.finish()
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    identity: FileIdentity,
    stamp: Option<FileStamp>,
    link: Option<PathBuf>,
    directory: bool,
}

fn entry(path: &Path) -> io::Result<Option<Entry>> {
    let meta = match path.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let identity = FileIdentity::at(path, &meta)?;
    // Renaming over a leaf link replaces the local link, leaving its target alone.
    // For a copy we must also know whether the file behind that link changed.
    let link = meta.is_symlink().then(|| path.read_link()).transpose()?;
    let stamp = if link.is_some() {
        // A relative link can become dangling under .backup. Its name and identity
        // still let us check that it is the one we moved if we need to put it back.
        match path.canonicalize() {
            Err(error) if super::disk::is_missing(&error) => None,
            result => {
                let target = result?;
                let file = target.metadata()?;
                file.is_file().then(|| FileStamp::at(&target, &file)).transpose()?
            }
        }
    } else {
        meta.is_file().then(|| FileStamp::at(path, &meta)).transpose()?
    };
    Ok(Some(Entry { identity, stamp, link, directory: meta.is_dir() }))
}

#[derive(Debug, Clone)]
pub(super) struct Watched {
    pub path: PathBuf,
    pub folder: Directory,
    entry: Option<Arc<Entry>>,
}

/// A recovery copy must stay readable through every retry of the replacement.
#[derive(Clone)]
pub(super) struct ProtectedCopy {
    file: Watched,
    contents: Option<(Publication, u64)>,
}

impl ProtectedCopy {
    pub fn new(file: Watched, bytes: &[u8]) -> io::Result<Self> {
        let stamp = file.entry.as_ref().and_then(|entry| entry.stamp.as_ref()).ok_or_else(|| changed(&file.path))?;
        // A rounded change time can hide a same-size edit made after the initial byte comparison.
        let contents = if stamp.has_submillisecond_change_time() {
            None
        } else {
            Some((Publication::new(&file, bytes)?, bytes.len() as u64))
        };
        Ok(Self { file, contents })
    }

    pub fn check(&self) -> io::Result<()> {
        self.file.check()?;
        if let Some((contents, size)) = &self.contents {
            if !contents.matches(&self.file, *size)? {
                return Err(changed(&self.file.path));
            }
        }
        Ok(())
    }
}

impl Watched {
    pub fn at(path: &Path) -> io::Result<Self> {
        let parent = path.parent().ok_or_else(|| changed(path))?;
        Ok(Self { path: path.to_owned(), folder: Directory::at(parent)?, entry: entry(path)?.map(Arc::new) })
    }

    pub fn project(disk: &Disk, file: &VfsPath, game: Option<&Path>) -> io::Result<Self> {
        let (path, _) = disk.place(file)?;
        let target = Self::at(&path)?;
        if target.link().is_some() && !target.is_file() {
            return Err(changed(&path));
        }
        let folder = &target.folder.resolved;
        let project = &disk.opened.resolved;
        if game
            .is_some_and(|game| folder.starts_with(game) && !(project.starts_with(game) && folder.starts_with(project)))
        {
            return Err(io::Error::other(format!("The project path leads into the game folder: {}", path.display())));
        }
        Ok(target)
    }

    pub fn check(&self) -> io::Result<()> {
        self.folder.check()?;
        if self.entry.as_deref() != entry(&self.path)?.as_ref() {
            return Err(changed(&self.path));
        }
        Ok(())
    }

    pub fn check_project(&self, disk: &Disk, file: &VfsPath) -> io::Result<()> {
        self.check()?;
        if disk.place(file)?.0 != self.path {
            return Err(changed(&self.path));
        }
        Ok(())
    }

    /// An ordinary held save can be retried after a directory blocking its
    /// destination was removed. The same parent and absent file are still required.
    pub fn allow_removed_obstruction(&mut self) {
        if self.entry.as_ref().is_some_and(|entry| entry.directory)
            && self.path.symlink_metadata().is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            self.entry = None;
        }
    }

    pub fn present(&self) -> bool {
        self.entry.is_some()
    }

    pub fn is_file(&self) -> bool {
        self.entry.as_ref().is_some_and(|entry| entry.stamp.is_some())
    }

    fn link(&self) -> Option<&Path> {
        self.entry.as_ref()?.link.as_deref()
    }

    pub fn belongs_to(&self, identity: &FileIdentity) -> bool {
        self.entry.as_ref().is_some_and(|entry| &entry.identity == identity)
    }

    /// Moving a temporary into place can change its status-change timestamp.
    /// Only an ordinary file with the original identity can be that publication.
    pub fn regular_identity(&self) -> Option<u64> {
        let entry = self.entry.as_ref()?;
        if entry.stamp.is_none() || entry.link.is_some() {
            return None;
        }
        let mut hash = DefaultHasher::new();
        entry.identity.hash(&mut hash);
        Some(hash.finish())
    }

    pub fn version(&self) -> Option<u64> {
        let entry = self.entry.as_ref()?;
        let mut hash = DefaultHasher::new();
        // Preserve the journal format. The link spelling is only needed for rollback.
        entry.identity.hash(&mut hash);
        entry.stamp.hash(&mut hash);
        Some(hash.finish())
    }

    pub fn vacant(mut self) -> Self {
        self.entry = None;
        self
    }

    pub fn prepare(&self) -> io::Result<Self> {
        let folder = self.folder.create()?;
        self.check()?;
        Ok(Self { folder, ..self.clone() })
    }

    pub fn install(&self, target: &Self) -> io::Result<()> {
        self.install_after(target, || Ok(()))
    }

    /// Recovery may retry a locked file. Check that the companions it
    /// would be paired with have stayed as they were when verified.
    pub fn install_after(&self, target: &Self, companions: impl Fn() -> io::Result<()>) -> io::Result<()> {
        super::operations::replace_if(&self.path, &target.path, target.present(), || {
            companions()?;
            self.check()?;
            target.check()
        })
    }

    /// The .old copy contains the bytes for .prev. A failed group must restore
    /// a leaf link itself, including the original spelling of a relative link.
    pub fn restore(&self, receipt: &Self, old: &Self, temporary: &Self) -> io::Result<()> {
        let Some(link) = self.link() else { return old.install(receipt) };
        receipt.check()?;
        self.folder.check()?;
        let name = &temporary.path;
        #[cfg(unix)]
        std::os::unix::fs::symlink(link, name)?;
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(link, name)?;
        let restored = Self::at(name)?;
        if restored.link() != Some(link) {
            return Err(changed(name));
        }
        let result = restored.install(receipt);
        if result.is_err() {
            let _ = restored.remove();
        }
        result
    }

    pub fn remove(&self) -> io::Result<()> {
        self.folder.check()?;
        match entry(&self.path)? {
            None => Ok(()),
            Some(current) if self.entry.as_deref() == Some(&current) => super::operations::remove(&self.path),
            _ => Err(changed(&self.path)),
        }
    }

    pub fn moved_to(&self, target: &Self) -> io::Result<Self> {
        target.folder.check()?;
        let current = Self { entry: entry(&target.path)?.map(Arc::new), ..target.clone() };
        if self.entry.is_none()
            || self.entry.as_ref().map(|e| &e.identity) != current.entry.as_ref().map(|e| &e.identity)
        {
            return Err(changed(&target.path));
        }
        Ok(current)
    }
}
