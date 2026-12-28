//! Publish a new file after revalidating a merge plan. The expensive checks and writing belong in
//! a worker. Publication under the project lock must not wait for a different save's reservation.
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;

use sb_contract::{AppError, InFile, Result};
use sb_settings::settings::{stage_file, PublishedFile, StagedFile};

use super::{Disk, ProjectFiles, Reservation, VfsPath, WriteCheck};

/// Staging a new file may succeed while its companions still need review.
/// Notify the checker only when the whole operation has committed.
#[derive(Default)]
pub struct CreationCheck(Option<Box<dyn FnOnce() + Send + Sync>>);

impl CreationCheck {
    pub fn after_commit(&mut self, notify: impl FnOnce() + Send + Sync + 'static) {
        self.0 = Some(Box::new(notify));
    }
}

pub struct NewProjectFile {
    files: ProjectFiles,
    path: VfsPath,
    paths: Vec<VfsPath>,
    disk: Arc<Disk>,
    destination: PathBuf,
    staged: StagedFile,
    check: CreationCheck,
}

impl ProjectFiles {
    /// Write a single settings file without game-file backups. The caller can recheck the
    /// project and the previous contents after a write hook and before each rename attempt.
    pub fn write_settings_if(&self, path: &VfsPath, bytes: &[u8], check: impl Fn() -> Result<()>) -> Result<()> {
        if !path.key().starts_with("/.smithbox/") || !path.has_extension(".json") {
            return Err(AppError::invalid("Expected a project settings file"));
        }
        let reservation = self
            .try_reserve(std::slice::from_ref(path))
            .ok_or_else(|| AppError::conflict(format!("{path} is being saved")))?;
        reservation.run(|| {
            let place = || {
                self.check_unlinked(path)?;
                check()?;
                let (disk, redirected) = self.0.project.target();
                if redirected {
                    return Err(AppError::conflict("The project is saving to a recovery folder"));
                }
                let (location, previous) = disk.place(path).in_file(path.as_str())?;
                Ok((location, previous.is_some()))
            };
            let original = place()?;
            let unchanged = || {
                if place()? != original {
                    return Err(AppError::conflict(format!("Destination changed for {path}")));
                }
                Ok(())
            };
            let hook = self.0.before_write.read().clone();
            if let Some(hook) = hook {
                hook(&[(path, bytes)], WriteCheck::Edit)?;
                unchanged()?;
            }
            let staged = stage_file(&original.0, bytes)?;
            let result = staged.commit_if(original.1, unchanged);
            self.0.statuses.forget(path);
            result
        })
    }

    fn creation_paths(&self, path: &VfsPath) -> Result<Vec<VfsPath>> {
        let mut paths = vec![path.clone()];
        // Map pieces are addressed by stem. A plain and a compressed file
        // would compete for one model number even in games without twin saves.
        // This only affects creation, never how an existing file is saved.
        let in_map = path.key().starts_with("/map/") || path.key().starts_with("/asset/aep/mapstudio/");
        let plain = path.key().strip_suffix(".dcx").unwrap_or(path.key());
        if in_map && (plain.ends_with(".mapbnd") || plain.ends_with(".flver")) {
            let other = if path.has_extension(".dcx") {
                VfsPath::new(&path.as_str()[..path.as_str().len() - 4])?
            } else {
                path.with_suffix(".dcx")?
            };
            paths.push(other);
        } else if let Some(other) = self.twin(path) {
            paths.push(other);
        }
        Ok(paths)
    }

    /// A file that must not already exist, even under another casing or in the game's files.
    pub fn stage_new(&self, path: &VfsPath, bytes: &[u8]) -> Result<NewProjectFile> {
        let paths = self.creation_paths(path)?;
        Reservation::wait_for(self.reserved_as(&paths)).run(|| self.stage_reserved(path, bytes, paths))
    }

    /// A create-only write within a normal save. The save already owns its
    /// reservations, so it must not wait on its own path or its plain twin.
    pub fn write_new(&self, path: &VfsPath, bytes: &[u8]) -> Result<()> {
        let paths = self.creation_paths(path)?;
        let reservation = Reservation::for_write(self.reserved_as(&paths))
            .ok_or_else(|| AppError::conflict((self.0.text)("VFS_File_Is_Being_Saved", &[path.as_str()])))?;
        reservation.run(|| self.stage_reserved(path, bytes, paths)?.publish_reserved())
    }

    fn stage_reserved(&self, path: &VfsPath, bytes: &[u8], paths: Vec<VfsPath>) -> Result<NewProjectFile> {
        if path.file_name().is_empty() {
            return Err(AppError::invalid("A file name is required"));
        }
        let (disk, _) = self.0.project.target();
        let destination = self.new_destination(&disk, &paths)?;
        let mut check = CreationCheck::default();
        if let Some(hook) = self.0.before_write.read().clone() {
            hook(&[(path, bytes)], WriteCheck::Create(&mut check))?;
            if self.new_destination(&disk, &paths)? != destination {
                return Err(AppError::conflict(format!("Destination changed for {path}")));
            }
        }
        let staged = stage_file(&destination, bytes)?;
        Ok(NewProjectFile { files: self.clone(), path: path.clone(), paths, disk, destination, staged, check })
    }

    fn new_destination(&self, disk: &Disk, paths: &[VfsPath]) -> Result<PathBuf> {
        let path = &paths[0];
        // A map or model subfolder can be a symlink or junction, even when
        // the file itself is new. Recheck before staging and at publication.
        self.check_unlinked(path)?;
        if let Some(exists) = paths.iter().find(|file| self.fs().exists(file)) {
            return Err(AppError::conflict(format!("{exists} already exists")));
        }
        let (destination, previous) = disk.place(path).in_file(path.as_str())?;
        if previous.is_some() {
            return Err(AppError::conflict(format!("{path} already exists")));
        }
        Ok(destination)
    }
}

impl NewProjectFile {
    /// Publish companion files together. Check every path again before
    /// installing the first one. On failure, move only the new files to
    /// backup, keeping the reservation until the caller's metadata is saved.
    pub fn commit_group(items: Vec<Self>, finish: impl FnOnce() -> Result<()>) -> Result<()> {
        Self::commit_group_with(items, |_| Ok(()), finish)
    }

    pub(super) fn commit_group_with(
        items: Vec<Self>,
        mut before_publish: impl FnMut(&VfsPath) -> Result<()>,
        finish: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let Some(first) = items.first() else { return finish() };
        let disk = first.disk.clone();
        let files = first.files.clone();
        let mut reserved = std::collections::BTreeSet::new();
        for item in &items {
            if !Arc::ptr_eq(&disk, &item.disk) || !Arc::ptr_eq(&files.0, &item.files.0) {
                return Err(AppError::conflict("Files belong to different projects"));
            }
            for path in &item.paths {
                if !reserved.insert(disk.reserved_as(path)) {
                    return Err(AppError::conflict(format!("Duplicate destination {path}")));
                }
            }
        }
        let reservation = Reservation::try_for_write(reserved.into_iter().collect())
            .ok_or_else(|| AppError::conflict("One of the destinations is being saved"))?;
        reservation.run(|| {
            for item in &items {
                item.check_destination()?;
            }
            let mut installed = Vec::new();
            let mut notifications = Vec::new();
            let result = catch_unwind(AssertUnwindSafe(|| {
                for item in items {
                    before_publish(&item.path)?;
                    // Another writer can move a later folder, along with its temporary,
                    // or add the plain twin while earlier companions are published.
                    item.check_destination()?;
                    let created = item.staged.publish_new()?;
                    files.0.statuses.forget(&item.path);
                    installed.push((item.path, created));
                    if let Some(notify) = item.check.0 {
                        notifications.push(notify);
                    }
                }
                finish()
            }));
            // A grouped edit restores the history and resumes unwinding when
            // a step panics. Restore the filesystem before releasing its paths.
            match result {
                Ok(Ok(())) => {
                    for notify in notifications {
                        notify();
                    }
                    Ok(())
                }
                Ok(Err(error)) => {
                    if let Err(rollback) = rollback(&files, &disk, &installed) {
                        return Err(AppError::conflict(format!(
                            "{error}. Could not back up the new files: {rollback}"
                        )));
                    }
                    Err(error)
                }
                Err(panic) => {
                    if let Err(rollback) = rollback(&files, &disk, &installed) {
                        tracing::error!("Could not back up the new files while unwinding: {rollback}");
                    }
                    resume_unwind(panic)
                }
            }
        })
    }

    /// Fails if any other save has the path, or if the file or its plain twin appeared since staging.
    pub fn commit(self) -> Result<()> {
        let reservation = Reservation::try_for_write(self.files.reserved_as(&self.paths))
            .ok_or_else(|| AppError::conflict((self.files.0.text)("VFS_File_Is_Being_Saved", &[self.path.as_str()])))?;
        reservation.run(|| self.publish_reserved())
    }

    fn check_destination(&self) -> Result<()> {
        if !Arc::ptr_eq(&self.disk, &self.files.0.project.target().0)
            || self.files.new_destination(&self.disk, &self.paths)? != self.destination
        {
            return Err(AppError::conflict(format!("Destination changed for {}", self.path)));
        }
        Ok(())
    }

    fn publish_reserved(self) -> Result<()> {
        self.check_destination()?;
        self.staged.commit(false)?;
        self.files.0.statuses.forget(&self.path);
        if let Some(notify) = self.check.0 {
            notify();
        }
        Ok(())
    }
}

/// Only undo our own publications. If another tool has replaced one of them,
/// preserve its work and still recover the other companions.
fn rollback(files: &ProjectFiles, disk: &Arc<Disk>, installed: &[(VfsPath, PublishedFile)]) -> Result<()> {
    let mut problems = Vec::new();
    for (path, published) in installed.iter().rev() {
        let move_one = || {
            if !Arc::ptr_eq(disk, &files.0.project.target().0) {
                return Err(AppError::conflict(format!("Project folder changed for {path}")));
            }
            files.check_unlinked(path)?;
            super::write::back_up_new(files, disk, published)
        };
        if let Err(problem) = move_one() {
            problems.push(problem.to_string());
        }
        files.0.statuses.forget(path);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(AppError::conflict(problems.join("\n")))
    }
}
