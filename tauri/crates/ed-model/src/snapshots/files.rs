//! Keep desktop and CLI runs out of each other's folders. Names below a
//! user-selected root must stay real directories, including during rollback.
use std::{
    fs::{self, File, Metadata, TryLockError},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use chrono::Local;
use sb_contract::{AppError, InFile, Result};
use sb_settings::{move_exclusive, stage_file, FileIdentity, FileStamp};

fn changed(path: &Path) -> AppError {
    AppError::conflict(format!("The capture destination changed: {}", path.display()))
}

fn inspect(path: &Path, dir: bool) -> Result<Option<FileIdentity>> {
    let meta = match path.symlink_metadata() {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        result => result.in_file(path)?,
    };
    if link(&meta) || !(if dir { meta.is_dir() } else { meta.is_file() }) {
        return Err(AppError::refused(format!("Unexpected file type in the capture folder at {}.", path.display())));
    }
    FileIdentity::at(path, &meta).in_file(path).map(Some)
}

fn link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

#[derive(Clone)]
pub(super) struct Folder {
    pub path: PathBuf,
    parents: Vec<(PathBuf, FileIdentity)>,
    lock: Arc<File>,
    lock_path: PathBuf,
}

impl Folder {
    /// The empty lock file stays put. Closing the handle releases the lock
    /// even on a failed run, with no unlink race against the next process.
    pub fn reserve(root: &Path, label: &str) -> Result<Self> {
        if root.as_os_str().to_string_lossy().trim().is_empty() {
            return Err(AppError::invalid("Choose the snapshot folder first."));
        }
        fs::create_dir_all(root).in_file(root)?;
        let path = root.canonicalize().in_file(root)?;
        let id = inspect(&path, true)?.ok_or_else(|| changed(&path))?;
        let lock_path = path.join(format!(".smithbox-{label}.lock"));
        let known = inspect(&lock_path, false)?;
        let lock =
            File::options().read(true).write(true).create_new(known.is_none()).open(&lock_path).in_file(&lock_path)?;
        let identity = FileIdentity::of(&lock).in_file(&lock_path)?;
        if known.is_some_and(|old| old != identity) || inspect(&lock_path, false)? != Some(identity) {
            return Err(changed(&lock_path));
        }
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(AppError::conflict(format!("A {label} capture is already running in {}.", path.display())))
            }
            Err(TryLockError::Error(error)) => return Err(error).in_file(&lock_path),
        }
        let result = Self { parents: vec![(path.clone(), id)], path, lock: Arc::new(lock), lock_path };
        result.check()?;
        Ok(result)
    }

    pub fn check(&self) -> Result<()> {
        for (path, id) in &self.parents {
            if inspect(path, true)?.as_ref() != Some(id) {
                return Err(changed(path));
            }
        }
        if inspect(&self.lock_path, false)? != Some(FileIdentity::of(&self.lock).in_file(&self.lock_path)?) {
            return Err(changed(&self.lock_path));
        }
        Ok(())
    }

    fn existing(&self, name: &str) -> Result<Option<Self>> {
        self.check()?;
        let path = self.path.join(name);
        Ok(inspect(&path, true)?.map(|id| {
            let mut child = self.clone();
            child.path = path.clone();
            child.parents.push((path, id));
            child
        }))
    }

    fn create(&self, name: &str) -> Result<Self> {
        self.check()?;
        let path = self.path.join(name);
        fs::create_dir(&path).in_file(&path)?;
        self.existing(name)?.ok_or_else(|| changed(&path))
    }

    pub fn child(&self, name: &str) -> Result<Self> {
        match self.existing(name)? {
            Some(folder) => Ok(folder),
            None => self.create(name),
        }
    }

    pub fn save(&self, name: &str, bytes: &[u8]) -> Result<()> {
        self.check()?;
        let dest = self.path.join(name);
        stage_file(&dest, bytes)?.commit_if(false, || self.check())
    }

    fn unused(&self, label: &str) -> Result<String> {
        self.check()?;
        let epoch = format!("{label}_{}", Local::now().format("%Y%m%d_%H%M%S"));
        let mut name = epoch.clone();
        let mut suffix = 0;
        loop {
            let path = self.path.join(&name);
            match path.symlink_metadata() {
                Err(error) if error.kind() == ErrorKind::NotFound => break,
                result => {
                    result.in_file(&path)?;
                }
            }
            suffix += 1;
            name = format!("{epoch}_{suffix}");
        }
        Ok(name)
    }

    fn move_to(&self, parent: &Self, name: &str) -> Result<Self> {
        parent.check()?;
        self.check()?;
        let dest = parent.path.join(name);
        move_exclusive(&self.path, &dest).in_file(&dest)?;
        let moved = parent.existing(name)?.ok_or_else(|| changed(&dest))?;
        if moved.parents.last().map(|(_, id)| id) != self.parents.last().map(|(_, id)| id) {
            return Err(changed(&dest));
        }
        Ok(moved)
    }

    pub fn current(&self, game: &str, oracle: bool) -> Result<Self> {
        let folder = self.child(game)?;
        if oracle {
            return folder.child("smithbox");
        }
        if let Some(current) = folder.existing("Current")? {
            if let Some(previous) = folder.existing("Previous")? {
                let archive = self.child(".archive")?.child(game)?;
                previous.move_to(&archive, &archive.unused("Previous")?)?;
            }
            current.move_to(&folder, "Previous")?;
        }
        folder.create("Current")
    }

    /// Publish the channels and their completion marker together. Restore
    /// the prior result only if the destination is still free.
    pub fn material(&self, root: &Self, game: &str, name: &str, write: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        let old = self.existing(name)?;
        let archive = root.child(".archive")?.child(game)?;
        let staging = archive.create(&archive.unused("Staging")?)?;
        write(&staging)?;
        self.check()?;
        let saved = old.map(|dir| dir.move_to(&archive, &archive.unused("Material")?)).transpose()?;
        if let Err(error) = staging.move_to(self, name) {
            if let Some(saved) = saved.filter(|_| matches!(self.existing(name), Ok(None))) {
                saved.move_to(self, name)?;
            }
            return Err(error);
        }
        Ok(())
    }
}

/// The log is shared by all games. Reserve it before opening any project
/// and append only to the original file, never to a replacement.
pub(super) struct Automation {
    pub root: Folder,
    path: PathBuf,
    file: File,
    stamp: FileStamp,
}

impl Automation {
    pub fn open(root: &Path, data: &Path, set: Option<&Path>) -> Result<Self> {
        let root = Folder::reserve(root, "automation")?;
        let path = root.path.join("automation.log");
        if let Some(id) = inspect(&path, false)? {
            for input in std::iter::once(data).chain(set) {
                let resolved = match input.canonicalize() {
                    Err(error) if error.kind() == ErrorKind::NotFound => continue,
                    result => result.in_file(input)?,
                };
                if inspect(&resolved, false)?.as_ref() == Some(&id) {
                    return Err(AppError::invalid("The capture input and automation.log must be different files."));
                }
            }
            let archive = root.child(".archive")?;
            let backup = archive.path.join(archive.unused("Automation.log")?);
            archive.check()?;
            if inspect(&path, false)? != Some(id) {
                return Err(changed(&path));
            }
            move_exclusive(&path, &backup).in_file(&backup)?;
        }
        root.check()?;
        let file = File::options().read(true).write(true).create_new(true).open(&path).in_file(&path)?;
        let stamp = FileStamp::of(&file).in_file(&path)?;
        Ok(Self { root, path, file, stamp })
    }

    pub fn line(&mut self, text: std::fmt::Arguments<'_>) -> Result<()> {
        self.root.check()?;
        let path = &self.path;
        if inspect(path, false)? != Some(FileIdentity::of(&self.file).in_file(path)?)
            || self.stamp != FileStamp::of(&self.file).in_file(path)?
        {
            return Err(changed(path));
        }
        writeln!(self.file, "{text}").in_file(path)?;
        self.stamp = FileStamp::of(&self.file).in_file(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn isolated(test: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "ed-model-snapshots-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root)?;
        test(&root)?;
        fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn another_run_cannot_rotate_an_active_game_but_a_later_run_can() -> Result<()> {
        isolated(|root| {
            let first = Folder::reserve(root, "SDT")?.current("SDT", false)?;
            first.save("a.png", b"first")?;
            assert!(Folder::reserve(root, "SDT").is_err());
            assert!(Folder::reserve(root, "ER").is_ok());
            assert!(first.save("a.png", b"replacement").is_err());
            assert_eq!(fs::read(first.path.join("a.png"))?, b"first");
            drop(first);
            let second = Folder::reserve(root, "SDT")?.current("SDT", false)?;
            second.save("a.png", b"second")?;
            drop(second);
            let third = Folder::reserve(root, "SDT")?.current("SDT", false)?;
            assert!(!third.path.join("a.png").exists());
            assert_eq!(fs::read(root.join("SDT/Previous/a.png"))?, b"second");
            let saved = fs::read_dir(root.join(".archive/SDT"))?.next().unwrap()?.path();
            assert_eq!(fs::read(saved.join("a.png"))?, b"first");
            Ok(())
        })
    }

    #[test]
    fn a_replacement_folder_or_lock_cannot_receive_a_picture_or_manifest() -> Result<()> {
        isolated(|root| {
            let current = Folder::reserve(root, "SDT")?.current("SDT", false)?;
            fs::rename(&current.path, root.join("old"))?;
            fs::create_dir(&current.path)?;
            assert!(current.save("manifest.json", b"ours").is_err());
            assert_eq!(fs::read_dir(&current.path)?.count(), 0);
            let other = Folder::reserve(root, "ER")?.current("ER", false)?;
            fs::rename(&other.lock_path, root.join("old-lock"))?;
            fs::write(&other.lock_path, b"replacement")?;
            assert!(other.save("a.png", b"ours").is_err());
            assert_eq!(fs::read_dir(&other.path)?.count(), 0);
            Ok(())
        })
    }

    #[test]
    fn material_changes_are_published_together_and_never_displace_a_racing_creator() -> Result<()> {
        isolated(|root| {
            let game = Folder::reserve(root, "SDT")?;
            let output = game.current("SDT", true)?;
            let result = output.path.join("cloth");
            for text in ["first", "second"] {
                output.material(&game, "SDT", "cloth", |staging| {
                    staging.save("color.f32", text.as_bytes())?;
                    staging.save("smithbox.json", text.as_bytes())
                })?;
            }
            let failed = output.material(&game, "SDT", "cloth", |staging| {
                staging.save("color.f32", b"third")?;
                fs::rename(&staging.path, root.join("moved"))?;
                Ok(())
            });
            assert!(failed.is_err());
            assert_eq!(fs::read(result.join("color.f32"))?, b"second");
            assert_eq!(fs::read(result.join("smithbox.json"))?, b"second");
            let failed = output.material(&game, "SDT", "metal", |staging| {
                fs::create_dir(output.path.join("metal"))?;
                staging.save("smithbox.json", b"ours")
            });
            assert!(failed.is_err());
            assert_eq!(fs::read_dir(output.path.join("metal"))?.count(), 0);
            Ok(())
        })
    }

    #[test]
    fn automation_protects_inputs_and_only_updates_its_own_log() -> Result<()> {
        isolated(|root| {
            let path = root.join("automation.log");
            let data = root.join("game_data.txt");
            fs::write(&path, b"input")?;
            fs::write(&data, b"SDT: game")?;
            assert!(Automation::open(root, &path, None).is_err());
            assert!(Automation::open(root, &data, Some(&path)).is_err());
            assert_eq!(fs::read(&path)?, b"input");
            let mut log = Automation::open(root, &data, None)?;
            log.line(format_args!("first run"))?;
            assert!(Automation::open(root, &data, None).is_err());
            assert_eq!(fs::read(&path)?, b"first run\n");
            fs::rename(&path, root.join("moved.log"))?;
            fs::write(&path, b"other")?;
            assert!(log.line(format_args!("late")).is_err());
            assert_eq!(fs::read(&path)?, b"other");
            drop(log);
            let mut again = Automation::open(root, &data, None)?;
            again.line(format_args!("second run"))?;
            fs::write(&path, b"edited")?;
            assert!(again.line(format_args!("late")).is_err());
            assert_eq!(fs::read(&path)?, b"edited");
            Ok(())
        })
    }

    #[cfg(unix)]
    #[test]
    fn capture_paths_do_not_follow_substituted_links() -> Result<()> {
        use std::os::unix::fs::symlink;
        isolated(|root| {
            let current = Folder::reserve(root, "SDT")?.current("SDT", false)?;
            let elsewhere = root.join("elsewhere");
            fs::create_dir(&elsewhere)?;
            fs::rename(&current.path, root.join("old"))?;
            symlink(&elsewhere, &current.path)?;
            assert!(current.save("a.png", b"ours").is_err());
            symlink(&elsewhere, root.join(".archive"))?;
            let game = Folder::reserve(root, "ER")?;
            let output = game.current("ER", true)?;
            assert!(output.material(&game, "ER", "cloth", |_| Ok(())).is_err());
            symlink(elsewhere.join("lock"), root.join(".smithbox-DS1.lock"))?;
            assert!(Folder::reserve(root, "DS1").is_err());
            assert_eq!(fs::read_dir(elsewhere)?.count(), 0);
            Ok(())
        })
    }
}
