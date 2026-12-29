//! Extract into a private directory. A folder picker, file manager or other program
//! can move this directory or add files while extraction and cancellation run.
use sb_contract::{AppError, Result};
use sb_settings::settings::{move_exclusive, FileIdentity, FileStamp};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
};

fn changed() -> AppError {
    AppError::conflict("The temporary installation changed. Choose another location.")
}

pub(super) fn directory(path: &Path) -> Result<FileIdentity> {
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
    Ok(FileIdentity::at(path, &meta)?)
}

enum Entry {
    Folder(FileIdentity),
    Member(FileStamp),
}

impl Entry {
    fn check(&self, path: &Path) -> Result<()> {
        match self {
            Self::Folder(id) if directory(path)? == *id => Ok(()),
            Self::Member(stamp) => {
                let meta = path.symlink_metadata()?;
                if meta.is_file() && FileStamp::at(path, &meta)? == *stamp {
                    Ok(())
                } else {
                    Err(changed())
                }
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

    pub(super) fn path(&self) -> &Path {
        &self.root
    }

    fn check_parent(&self) -> Result<()> {
        if directory(self.root.parent().unwrap())? != self.parent {
            return Err(changed());
        }
        Ok(())
    }

    pub(super) fn write(&mut self, name: &str, write: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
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
        let mut file = File::create_new(&path)?;
        let id = FileIdentity::of(&file)?;
        let result = write(&mut file);
        // Windows may update timestamps on close. Record partial writes too so
        // failed decompression still leaves us a receipt for cleanup.
        drop(file);
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || FileIdentity::at(&path, &meta)? != id {
            return Err(changed());
        }
        let stamp = FileStamp::at(&path, &meta)?;
        self.entries.insert(path, Entry::Member(stamp));
        result
    }

    pub(super) fn verify(&self) -> Result<()> {
        self.check_parent()?;
        // Paths sort before their children. Reject any unexpected additions too.
        for (path, entry) in &self.entries {
            entry.check(path)?;
            if let Entry::Folder(_) = entry {
                for child in fs::read_dir(path)? {
                    if !self.entries.contains_key(&child?.path()) {
                        return Err(changed());
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn publish(mut self, destination: &Path, before_publish: impl FnOnce() -> Result<()>) -> Result<()> {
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

#[test]
fn cancellation_during_final_verification_still_prevents_publication() {
    let temp = tempfile::tempdir().unwrap();
    let mut stage = Stage::new(temp.path()).unwrap();
    stage.write("Assets/item", |_| Ok(())).unwrap();
    stage.verify().unwrap();
    let result = stage.publish(&temp.path().join("release"), || Err(AppError::cancelled()));
    assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Cancelled);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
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
