//! Confirmation can stay open across a save. Keep the identities of the folders and
//! the versions of the files the user reviewed, including members of complete backups.

use std::collections::BTreeMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_settings::settings::{FileIdentity, FileStamp};
use sha2::{Digest, Sha256};

fn changed(path: &Path) -> io::Error {
    io::Error::other(format!("The backup changed or contains a link. Review the backups again: {}", path.display()))
}

pub(super) fn linked(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        // Junctions too.
        std::os::windows::fs::MetadataExt::file_attributes(meta) & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Directory {
    path: PathBuf,
    parent: Option<Arc<Self>>,
    identity: FileIdentity,
}

impl Directory {
    // A project path can be an alias. No link below it can redirect cleanup.
    fn identity(path: &Path, project: bool) -> io::Result<FileIdentity> {
        let resolved;
        let path = if project {
            resolved = path.canonicalize()?;
            &resolved
        } else {
            path
        };
        let meta = path.symlink_metadata()?;
        if !meta.is_dir() || linked(&meta) {
            return Err(changed(path));
        }
        FileIdentity::at(path, &meta)
    }

    pub(super) fn project(path: &Path) -> io::Result<Arc<Self>> {
        Ok(Arc::new(Self { path: path.into(), parent: None, identity: Self::identity(path, true)? }))
    }

    pub(super) fn child(self: &Arc<Self>, path: &Path) -> io::Result<Arc<Self>> {
        Ok(Arc::new(Self { path: path.into(), parent: Some(self.clone()), identity: Self::identity(path, false)? }))
    }

    fn check(&self) -> io::Result<()> {
        if let Some(parent) = &self.parent {
            parent.check()?;
        }
        if Self::identity(&self.path, self.parent.is_none())? != self.identity {
            return Err(changed(&self.path));
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Version {
    folder: Arc<Directory>,
    stamp: FileStamp,
    digest: Option<[u8; 32]>,
}

impl Version {
    pub(super) fn read(
        folder: &Arc<Directory>,
        path: &Path,
        meta: &Metadata,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Self> {
        if !meta.is_file() || linked(meta) {
            return Err(changed(path));
        }
        let stamp = FileStamp::at(path, meta)?;
        // Avoid reading gigabytes of backups on each search. A coarse change time
        // could hide a same-size edit, so compare bytes on those filesystems.
        let digest = if stamp.has_submillisecond_change_time() && meta.len() > 65536 {
            None
        } else {
            let file = File::open(path)?;
            if FileStamp::of(&file)? != stamp {
                return Err(changed(path));
            }
            let mut input = file.take(meta.len().saturating_add(1));
            let mut digest = Sha256::new();
            let mut bytes = [0; 64 * 1024];
            loop {
                check_cancelled(cancelled)?;
                let n = input.read(&mut bytes)?;
                if n == 0 {
                    break;
                }
                digest.update(&bytes[..n]);
            }
            if input.limit() != 1 || FileStamp::of(input.get_ref())? != stamp {
                return Err(changed(path));
            }
            Some(digest.finalize().into())
        };
        Ok(Self { folder: folder.clone(), stamp, digest })
    }

    pub(super) fn remove(&self, path: &Path) -> io::Result<()> {
        self.folder.check()?;
        if &Self::read(&self.folder, path, &path.symlink_metadata()?, &|| false)? != self {
            return Err(changed(path));
        }
        self.remove_reviewed(path)
    }

    // Reading a large file may have taken a while. The handle can still point at
    // the original after a save has replaced the name or moved a parent folder.
    fn remove_reviewed(&self, path: &Path) -> io::Result<()> {
        self.folder.check()?;
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || linked(&meta) || FileStamp::at(path, &meta)? != self.stamp {
            return Err(changed(path));
        }
        fs::remove_file(path)
    }
}

fn check_cancelled(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Tree {
    directories: BTreeMap<PathBuf, Arc<Directory>>,
    blocked: Option<PathBuf>,
}

/// Ignore links and Git metadata when looking for loose backups. A complete save
/// can contain a dangling link moved there by the editor. Keep that save intact
/// and let the user clean up the other saves.
pub(super) fn walk(
    start: Arc<Directory>,
    complete: bool,
    cancelled: &dyn Fn() -> bool,
    mut file: impl FnMut(&Arc<Directory>, &Path, &Metadata) -> io::Result<()>,
) -> io::Result<Tree> {
    let mut tree = Tree::default();
    let mut pending = vec![start];
    while let Some(folder) = pending.pop() {
        check_cancelled(cancelled)?;
        folder.check()?;
        for entry in fs::read_dir(&folder.path)? {
            check_cancelled(cancelled)?;
            let entry = entry?;
            let path = entry.path();
            let meta = entry.metadata()?;
            if linked(&meta) || entry.file_name() == ".git" || !(meta.is_file() || meta.is_dir()) {
                if complete {
                    tree.blocked.get_or_insert(path);
                }
            } else if meta.is_dir() {
                pending.push(folder.child(&path)?);
            } else {
                file(&folder, &path, &meta)?;
            }
        }
        if complete {
            tree.directories.insert(folder.path.clone(), folder);
        }
    }
    Ok(tree)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Inventory {
    save: Arc<Directory>,
    tree: Tree,
    files: BTreeMap<PathBuf, Version>,
    pub size: u64,
}

impl Inventory {
    pub(super) fn read(save: Arc<Directory>, cancelled: &dyn Fn() -> bool) -> io::Result<Self> {
        let mut files = BTreeMap::new();
        let mut size = 0;
        let tree = walk(save.clone(), true, cancelled, |folder, path, meta| {
            files.insert(path.to_owned(), Version::read(folder, path, meta, cancelled)?);
            size += meta.len();
            Ok(())
        })?;
        Ok(Self { save, tree, files, size })
    }

    pub(super) fn remove(&self) -> io::Result<()> {
        if let Some(path) = &self.tree.blocked {
            return Err(changed(path));
        }
        if &Self::read(self.save.clone(), &|| false)? != self {
            return Err(changed(&self.save.path));
        }
        for (path, file) in &self.files {
            file.remove(path)?;
        }
        // Children before parents. A file created in the meantime prevents
        // removing its parent and is never included in this deletion.
        for folder in self.tree.directories.values().rev() {
            folder.check()?;
            fs::remove_dir(&folder.path)?;
        }
        Ok(())
    }
}

#[test]
fn recheck_the_name_after_reading_the_reviewed_file() {
    let root = std::env::temp_dir().join(format!("sb-backup-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let folder = Directory::project(&root).unwrap();
    let path = root.join("copy.prev");
    fs::write(&path, b"old").unwrap();
    let version = Version::read(&folder, &path, &path.symlink_metadata().unwrap(), &|| false).unwrap();
    fs::rename(&path, root.join("previous")).unwrap();
    fs::write(&path, b"new").unwrap();
    assert!(version.remove_reviewed(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"new");
    fs::remove_dir_all(root).unwrap();
}
