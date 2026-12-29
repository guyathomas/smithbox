//! Extract into a private directory. A folder picker, file manager or other program
//! can move this directory or add files while extraction and cancellation run.
use sb_contract::{AppError, Result};
use sb_settings::settings::{move_exclusive, FileIdentity, FileStamp};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

fn changed() -> AppError {
    AppError::conflict("The temporary installation changed. Choose another location.")
}

pub(super) fn directory(path: &Path) -> Result<FileIdentity> {
    Ok(snapshot(path)?.identity)
}

#[derive(PartialEq, Eq)]
struct Directory {
    identity: FileIdentity,
    modified: Option<SystemTime>,
}

fn snapshot(path: &Path) -> Result<Directory> {
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() {
        return Err(changed());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(changed());
        }
    }
    Ok(Directory { identity: FileIdentity::at(path, &meta)?, modified: meta.modified().ok() })
}

// Hash exactly the bytes the file accepted, even on a partial extraction.
// A digest taken only after closing the file could adopt another writer's edit.
pub(super) struct Sink {
    file: File,
    digest: Sha256,
    size: u64,
}

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.file.write(bytes)?;
        self.digest.update(&bytes[..n]);
        self.size += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(unix)]
impl Sink {
    pub(super) fn set_permissions(&self, permissions: fs::Permissions) -> io::Result<()> {
        self.file.set_permissions(permissions)
    }
}

struct Member {
    stamp: FileStamp,
    digest: [u8; 32],
    size: u64,
}

impl Member {
    fn capture(path: &Path, id: FileIdentity, sink: Sink) -> Result<Self> {
        // Windows can update timestamps on close. Never claim a replacement.
        drop(sink.file);
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() != sink.size {
            return Err(changed());
        }
        let file = File::open(path)?;
        if FileIdentity::of(&file)? != id {
            return Err(changed());
        }
        let member = Self { stamp: FileStamp::of(&file)?, digest: sink.digest.finalize().into(), size: sink.size };
        member.verify_contents(file)?;
        Ok(member)
    }

    fn verify_contents(&self, file: File) -> Result<()> {
        let mut source = file.take(self.size + 1);
        let mut digest = Sha256::new();
        let mut buf = [0; 16 * 1024];
        loop {
            let n = source.read(&mut buf)?;
            if n == 0 {
                break;
            }
            digest.update(&buf[..n]);
        }
        if source.limit() != 1
            || digest.finalize().as_slice() != self.digest
            || FileStamp::of(source.get_ref())? != self.stamp
        {
            return Err(changed());
        }
        Ok(())
    }

    fn check_stamp(&self, path: &Path) -> Result<()> {
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || FileStamp::at(path, &meta)? != self.stamp {
            return Err(changed());
        }
        Ok(())
    }
}

enum Entry {
    Folder(FileIdentity),
    Member(Member),
}

impl Entry {
    fn check(&self, path: &Path) -> Result<()> {
        match self {
            Self::Folder(id) if directory(path)? == *id => Ok(()),
            Self::Member(member) => {
                member.check_stamp(path)?;
                if !member.stamp.has_submillisecond_change_time() {
                    let file = File::open(path)?;
                    if FileStamp::of(&file)? != member.stamp {
                        return Err(changed());
                    }
                    member.verify_contents(file)?;
                }
                Ok(())
            }
            _ => Err(changed()),
        }
    }
}

pub(super) struct Stage {
    root: PathBuf,
    parent: FileIdentity,
    entries: BTreeMap<PathBuf, Entry>,
}

impl Stage {
    pub(super) fn new(parent: &Path) -> Result<Self> {
        let id = directory(parent)?;
        // TempDir's recursive cleanup would also delete files we didn't create.
        let root = tempfile::Builder::new().prefix(".smithbox-install-").tempdir_in(parent)?.keep();
        let entries = BTreeMap::from([(root.clone(), Entry::Folder(directory(&root)?))]);
        Ok(Self { root, parent: id, entries })
    }

    fn check_parent(&self) -> Result<()> {
        if directory(self.root.parent().unwrap())? != self.parent {
            return Err(changed());
        }
        Ok(())
    }

    pub(super) fn write(&mut self, name: &str, write: impl FnOnce(&mut Sink) -> Result<()>) -> Result<()> {
        self.check_parent()?;
        let mut folder = self.root.clone();
        self.entries[&folder].check(&folder)?;
        for part in Path::new(name).parent().unwrap() {
            folder.push(part);
            match self.entries.get(&folder) {
                Some(entry @ Entry::Folder(_)) => entry.check(&folder)?,
                Some(Entry::Member(_)) => return Err(changed()),
                None => {
                    fs::create_dir(&folder)?;
                    self.entries.insert(folder.clone(), Entry::Folder(directory(&folder)?));
                }
            }
        }
        let path = self.root.join(name);
        let file = File::create_new(&path)?;
        let id = FileIdentity::of(&file)?;
        let mut sink = Sink { file, digest: Sha256::new(), size: 0 };
        let result = write(&mut sink);
        // Keep a receipt for cleanup even if decompression failed partway.
        let receipt = Member::capture(&path, id, sink)?;
        self.entries.insert(path, Entry::Member(receipt));
        result
    }

    fn inventory(&self) -> Result<Vec<(&Path, Directory)>> {
        self.check_parent()?;
        let mut directories = Vec::new();
        let mut seen = 1; // The staging directory itself.

        // Paths sort before their children. Only walk folders we created.
        for (path, entry) in &self.entries {
            match entry {
                Entry::Folder(id) => {
                    let state = snapshot(path)?;
                    if state.identity != *id {
                        return Err(changed());
                    }
                    directories.push((path.as_path(), state));
                    for child in fs::read_dir(path)? {
                        if !self.entries.contains_key(&child?.path()) {
                            return Err(changed());
                        }
                        seen += 1;
                    }
                }
                // Rehash only when a coarse change time could hide an edit.
                Entry::Member(member) if !member.stamp.has_submillisecond_change_time() => entry.check(path)?,
                Entry::Member(_) => {}
            }
        }
        if seen != self.entries.len() {
            return Err(changed());
        }
        Ok(directories)
    }

    fn confirm(&self, directories: Vec<(&Path, Directory)>) -> Result<()> {
        // Earlier entries can change while the rest of the tree is scanned.
        for (path, entry) in &self.entries {
            if let Entry::Member(member) = entry {
                member.check_stamp(path)?;
            }
        }
        for (path, state) in directories {
            if snapshot(path)? != state {
                return Err(changed());
            }
        }
        Ok(())
    }

    fn verify(&self) -> Result<()> {
        self.confirm(self.inventory()?)
    }

    pub(super) fn publish(mut self, destination: &Path, mut before_publish: impl FnMut() -> Result<()>) -> Result<()> {
        before_publish()?;
        self.verify()?;
        // Checking all the assets can take seconds. Recheck the selection and
        // cancellation after that scan, even when progress already shows 100%.
        before_publish()?;
        self.check_parent()?;
        self.entries[&self.root].check(&self.root)?;
        if let Err(error) = move_exclusive(&self.root, destination) {
            if destination.symlink_metadata().is_ok() {
                return Err(AppError::conflict("This version already has a folder here. Choose another location."));
            }
            return Err(error.into());
        }
        self.entries.clear();
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Children first. Never follow a replaced parent, and remove only empty
        // directories and unchanged files from this extraction.
        for (path, entry) in self.entries.iter().rev() {
            if self.check_parent().is_err() {
                return;
            }
            let mut current = self.root.clone();
            if self.entries[&current].check(&current).is_err() {
                return;
            }
            if path.strip_prefix(&self.root).unwrap().iter().any(|part| {
                current.push(part);
                self.entries[&current].check(&current).is_err()
            }) {
                continue;
            }
            let _ = match entry {
                Entry::Folder(_) => fs::remove_dir(path),
                Entry::Member(_) => fs::remove_file(path),
            };
        }
    }
}

#[cfg(test)]
mod tests;
