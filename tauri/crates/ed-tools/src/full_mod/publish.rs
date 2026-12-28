//! Build beside the final folder. A single rename publishes the complete tree.
//! Cleanup removes only files created by the current job.
use sb_contract::{AppError, InFile, Result};
use sb_io::encoding::to_lower_invariant;
use sb_settings::{move_exclusive, FileIdentity, FileStamp};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::SystemTime,
};

use super::folders::{clean, text, Folders, REPORT};

#[cfg(test)]
#[path = "publish_tests.rs"]
mod tests;

fn changed(path: &Path) -> AppError {
    AppError::conflict(format!("The merge output changed during the build. Check {} and build again.", path.display()))
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT, including junctions
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn directory(path: &Path) -> Result<FileIdentity> {
    Ok(directory_state(path)?.0)
}

fn directory_state(path: &Path) -> Result<(FileIdentity, Option<SystemTime>)> {
    let meta = path.symlink_metadata().in_file(path)?;
    if !meta.is_dir() || linked(&meta) {
        return Err(changed(path));
    }
    Ok((FileIdentity::at(path, &meta).in_file(path)?, meta.modified().ok()))
}

fn stamp(path: &Path) -> Result<FileStamp> {
    let meta = path.symlink_metadata().in_file(path)?;
    if !meta.is_file() || linked(&meta) {
        return Err(changed(path));
    }
    FileStamp::at(path, &meta).in_file(path)
}

fn validate(path: &Path, roots: &[String]) -> Result<Option<FileIdentity>> {
    let output = PathBuf::from(to_lower_invariant(text(path)?));
    for source in roots {
        let root = PathBuf::from(to_lower_invariant(source));
        if root.starts_with(&output) || output.starts_with(&root) {
            return Err(AppError::invalid("The output folder and the input folders must be separate"));
        }
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !linked(&meta) && fs::read_dir(path).in_file(path)?.next().is_none() => {
            Ok(Some(FileIdentity::at(path, &meta).in_file(path)?))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(_) => Err(AppError::conflict("Choose a new or empty output folder")),
        Err(e) => Err(e).in_file(path),
    }
}

/// Resolve the deepest existing ancestor before creating folders, including
/// when a path component links back into a source directory.
fn destination(folder: &str, roots: &[String]) -> Result<(PathBuf, Option<FileIdentity>)> {
    let path = clean(folder);
    if path.is_empty() {
        return Err(AppError::invalid("Select an output folder"));
    }
    let absolute = std::path::absolute(path).in_file(path)?;
    let mut parent = absolute.parent().ok_or_else(|| AppError::invalid("Choose a folder below the drive root"))?;
    while !parent.try_exists().in_file(parent)? {
        parent = parent.parent().ok_or_else(|| AppError::invalid("Missing drive"))?;
    }
    let suffix = absolute.strip_prefix(parent).map_err(|_| AppError::invalid("Invalid output folder"))?;
    if suffix.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(AppError::invalid("Choose an output folder without '..' components"));
    }
    let result = parent.canonicalize().in_file(parent)?.join(suffix);
    let existing = validate(&result, roots)?;
    Ok((result, existing))
}

// Record what the job wrote, even if the encoder fails or the task is cancelled
// partway through a file. Hashing the file after closing it could adopt an external edit.
struct Staged {
    identity: FileIdentity,
    digest: Sha256,
}

pub(super) struct Sink<'a> {
    file: File,
    digest: &'a mut Sha256,
}

impl Write for Sink<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.file.write(bytes)?;
        self.digest.update(&bytes[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Staged {
    fn verify(&self, path: &Path, check: &mut impl FnMut() -> Result<()>) -> Result<FileStamp> {
        let before = stamp(path)?;
        let mut file = File::open(path).in_file(path)?;
        if FileIdentity::of(&file).in_file(path)? != self.identity || FileStamp::of(&file).in_file(path)? != before {
            return Err(changed(path));
        }
        let mut digest = Sha256::new();
        let mut buf = [0; 64 * 1024];
        loop {
            check()?;
            let n = file.read(&mut buf).in_file(path)?;
            if n == 0 {
                break;
            }
            digest.update(&buf[..n]);
        }
        if digest.finalize() != self.digest.clone().finalize() || FileStamp::of(&file).in_file(path)? != before {
            return Err(changed(path));
        }
        Ok(before)
    }
}

pub(super) struct Output {
    requested: String,
    path: PathBuf,
    existing: Option<FileIdentity>,
    parent: FileIdentity,
    staging: PathBuf,
    files: BTreeMap<PathBuf, Staged>,
    dirs: BTreeMap<PathBuf, FileIdentity>,
}

/// Read the staged bytes without holding a project lock. The final check under the
/// lock only needs to reread files on volumes with coarse or missing change times.
pub(super) struct Verified {
    output: Output,
    stamps: Vec<FileStamp>,
}

impl Output {
    pub fn new(folder: &str, folders: &Folders, report: bool) -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        if report
            && folders.files.keys().any(|key| key.split('/').next().is_some_and(|s| s.eq_ignore_ascii_case(REPORT)))
        {
            return Err(AppError::conflict(format!(
                "{REPORT} is already in the mods. Turn off the report to keep it."
            )));
        }
        let (path, existing) = destination(folder, &folders.roots)?;
        let parent = path.parent().ok_or_else(|| AppError::invalid("Invalid output folder"))?;
        fs::create_dir_all(parent).in_file(parent)?;
        let identity = directory(parent)?;
        let (now, current) = destination(folder, &folders.roots)?;
        if now != path || current != existing {
            return Err(changed(&path));
        }
        let staging = loop {
            let name = format!(".smithbox-merge-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let staging = parent.join(name);
            if staging == path {
                continue;
            }
            match fs::create_dir(&staging) {
                Ok(()) => break staging,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).in_file(&staging),
            }
        };
        let dirs = BTreeMap::from([(staging.clone(), directory(&staging)?)]);
        Ok(Self {
            requested: folder.to_owned(),
            path,
            existing,
            parent: identity,
            staging,
            files: BTreeMap::new(),
            dirs,
        })
    }

    fn check_parent(&self) -> Result<()> {
        let parent = self.path.parent().ok_or_else(|| changed(&self.path))?;
        if directory(parent)? != self.parent || parent.canonicalize().in_file(parent)? != parent {
            return Err(changed(parent));
        }
        Ok(())
    }

    fn check_dir(&self, path: &Path) -> Result<Option<SystemTime>> {
        self.check_parent()?;
        let mut current = self.staging.clone();
        let relative = path.strip_prefix(&current).map_err(|_| changed(path))?;
        let mut modified = self.check_one(&current)?;
        for part in relative {
            current.push(part);
            modified = self.check_one(&current)?;
        }
        Ok(modified)
    }

    fn check_one(&self, path: &Path) -> Result<Option<SystemTime>> {
        let (identity, modified) = directory_state(path)?;
        if self.dirs.get(path) != Some(&identity) {
            return Err(changed(path));
        }
        Ok(modified)
    }

    pub fn write(&mut self, relative: &str, write: impl FnOnce(&mut Sink<'_>) -> Result<()>) -> Result<()> {
        // All names come from Folders::scan. Never accept a destination supplied by a client.
        self.check_dir(&self.staging)?;
        let mut path = self.staging.clone();
        let mut parts = relative.split('/').peekable();
        while let Some(name) = parts.next() {
            path.push(name);
            if parts.peek().is_none() {
                break;
            }
            if self.dirs.contains_key(&path) {
                self.check_one(&path)?;
            } else {
                fs::create_dir(&path).in_file(&path)?;
                self.dirs.insert(path.clone(), directory(&path)?);
            }
        }
        let std::collections::btree_map::Entry::Vacant(slot) = self.files.entry(path.clone()) else {
            return Err(changed(&path));
        };
        let file = File::create_new(&path).in_file(&path)?;
        let identity = FileIdentity::of(&file).in_file(&path)?;
        let staged = slot.insert(Staged { identity, digest: Sha256::new() });
        let mut sink = Sink { file, digest: &mut staged.digest };
        write(&mut sink)?;
        sink.file.sync_all().in_file(path)
    }

    pub fn verify(self, mut check: impl FnMut() -> Result<()>) -> Result<Verified> {
        let mut stamps = Vec::with_capacity(self.files.len());
        for (path, staged) in &self.files {
            self.check_dir(path.parent().ok_or_else(|| changed(path))?)?;
            stamps.push(staged.verify(path, &mut check)?);
        }
        check()?;
        Ok(Verified { output: self, stamps })
    }

    fn publish(&self) -> Result<()> {
        if self.existing.is_none() {
            return move_exclusive(&self.staging, &self.path).in_file(&self.path);
        }
        #[cfg(unix)]
        {
            fs::rename(&self.staging, &self.path).in_file(&self.path)
        }
        #[cfg(windows)]
        {
            // Windows cannot rename over even an empty directory. A racing
            // creator keeps its name, including if we need to restore the folder.
            fs::remove_dir(&self.path).in_file(&self.path)?;
            let result = move_exclusive(&self.staging, &self.path).in_file(&self.path);
            if result.is_err() && self.check_parent().is_ok() {
                let _ = fs::create_dir(&self.path);
            }
            result
        }
    }
}

impl Verified {
    pub fn commit(self, roots: &[String]) -> Result<String> {
        self.recheck_contents()?;
        self.publish(roots)
    }

    fn recheck_contents(&self) -> Result<()> {
        let Self { output, stamps } = self;
        output.check_dir(&output.staging)?;
        for ((path, file), expected) in output.files.iter().zip(stamps) {
            if !expected.has_submillisecond_change_time() {
                output.check_dir(path.parent().ok_or_else(|| changed(path))?)?;
                if file.verify(path, &mut || Ok(()))? != *expected {
                    return Err(changed(path));
                }
            }
        }
        Ok(())
    }

    fn inventory(&self) -> Result<Vec<Option<SystemTime>>> {
        let output = &self.output;
        let mut directories = Vec::with_capacity(output.dirs.len());
        // Walk only directories we created. Unknown entries stay where we found them.
        let mut seen = 1; // the staging directory itself
        for dir in output.dirs.keys() {
            directories.push(output.check_dir(dir)?);
            for entry in fs::read_dir(dir).in_file(dir)? {
                let path = entry.in_file(dir)?.path();
                if !output.files.contains_key(&path) && !output.dirs.contains_key(&path) {
                    return Err(changed(&path));
                }
                seen += 1;
            }
        }
        if seen != output.files.len() + output.dirs.len() {
            return Err(changed(&output.staging));
        }
        Ok(directories)
    }

    fn confirm(&self, directories: Vec<Option<SystemTime>>) -> Result<()> {
        let Self { output, stamps } = self;
        // An early file can change while later files are rehashed or directories
        // are walked. Check every expected name after both operations finish.
        for (path, expected) in output.files.keys().zip(stamps) {
            if stamp(path)? != *expected {
                return Err(changed(path));
            }
        }
        // A new, removed or renamed entry can also change a folder already visited.
        for (dir, modified) in output.dirs.keys().zip(directories) {
            if output.check_one(dir)? != modified {
                return Err(changed(dir));
            }
        }
        Ok(())
    }

    fn publish(self, roots: &[String]) -> Result<String> {
        self.confirm(self.inventory()?)?;
        let mut output = self.output;
        let (path, existing) = destination(&output.requested, roots)?;
        if path != output.path || existing != output.existing {
            return Err(changed(&output.path));
        }
        output.check_dir(&output.staging)?;
        let name = text(&output.path)?.to_owned();
        output.publish()?;
        output.staging.clear();
        Ok(name)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if !self.staging.as_os_str().is_empty() {
            for (path, staged) in &self.files {
                let Some(parent) = path.parent() else { continue };
                if self.check_dir(parent).is_err() {
                    continue;
                }
                let Ok(before) = staged.verify(path, &mut || Ok(())) else { continue };
                if self.check_dir(parent).is_ok() && stamp(path).is_ok_and(|now| now == before) {
                    let _ = fs::remove_file(path);
                }
            }
            for path in self.dirs.keys().rev() {
                if self.check_dir(path).is_ok() {
                    let _ = fs::remove_dir(path);
                }
            }
        }
    }
}
