//! Publish a new file after revalidating a merge plan. The expensive checks and writing belong in
//! a worker. Publication under the project lock must not wait for a different save's reservation.
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;

use sb_contract::{AppError, InFile, Result};
use sb_settings::settings::{stage_file, PublishedFile, StagedFile};

use super::{Disk, ProjectFiles, Reservation, VfsPath};

pub struct NewProjectFile {
    files: ProjectFiles,
    path: VfsPath,
    paths: Vec<VfsPath>,
    disk: Arc<Disk>,
    destination: PathBuf,
    staged: StagedFile,
}

impl ProjectFiles {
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
        if let Some(hook) = self.0.before_write.read().clone() {
            hook(&[(path, bytes)])?;
            if self.new_destination(&disk, &paths)? != destination {
                return Err(AppError::conflict(format!("Destination changed for {path}")));
            }
        }
        let staged = stage_file(&destination, bytes)?;
        Ok(NewProjectFile { files: self.clone(), path: path.clone(), paths, disk, destination, staged })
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
                if !Arc::ptr_eq(&disk, &files.0.project.target().0)
                    || files.new_destination(&disk, &item.paths)? != item.destination
                {
                    return Err(AppError::conflict(format!("Destination changed for {}", item.path)));
                }
            }
            let mut installed = Vec::new();
            let result = catch_unwind(AssertUnwindSafe(|| {
                for item in items {
                    let created = item.staged.publish_new()?;
                    files.0.statuses.forget(&item.path);
                    installed.push((item.path, created));
                }
                finish()
            }));
            // A grouped edit restores the history and resumes unwinding when
            // a step panics. Restore the filesystem before releasing its paths.
            match result {
                Ok(Ok(())) => Ok(()),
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

    fn publish_reserved(self) -> Result<()> {
        let Self { files, path, paths, disk, destination, staged } = self;
        if !Arc::ptr_eq(&disk, &files.0.project.target().0) || files.new_destination(&disk, &paths)? != destination {
            return Err(AppError::conflict(format!("Destination changed for {path}")));
        }
        staged.commit(false)?;
        files.0.statuses.forget(&path);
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
