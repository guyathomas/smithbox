//! Publish a new file after revalidating a merge plan. The expensive checks and writing belong in
//! a worker. Publication under the project lock must not wait for a different save's reservation.
use std::path::PathBuf;
use std::sync::Arc;

use sb_contract::{AppError, InFile, Result};
use sb_settings::settings::{stage_file, StagedFile};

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
    /// A file that must not already exist, even under another casing or in the game's files.
    pub fn stage_new(&self, path: &VfsPath, bytes: &[u8]) -> Result<NewProjectFile> {
        if path.file_name().is_empty() {
            return Err(AppError::invalid("A file name is required"));
        }
        self.reserve(std::slice::from_ref(path)).run(|| {
            let (disk, _) = self.0.project.target();
            let paths: Vec<_> = std::iter::once(path.clone()).chain(self.twin(path)).collect();
            let destination = self.new_destination(&disk, &paths)?;
            if let Some(hook) = self.0.before_write.read().clone() {
                hook(&[(path, bytes)])?;
                if self.new_destination(&disk, &paths)? != destination {
                    return Err(AppError::conflict(format!("Destination changed for {path}")));
                }
            }
            let staged = stage_file(&destination, bytes)?;
            Ok(NewProjectFile { files: self.clone(), path: path.clone(), paths, disk, destination, staged })
        })
    }

    fn new_destination(&self, disk: &Disk, paths: &[VfsPath]) -> Result<PathBuf> {
        let path = &paths[0];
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
    /// Fails if any other save has the path, or if the file or its plain twin appeared since staging.
    pub fn commit(self) -> Result<()> {
        let Self { files, path, paths, disk, destination, staged } = self;
        let reservation = Reservation::try_for_write(files.reserved_as(&paths))
            .ok_or_else(|| AppError::conflict((files.0.text)("VFS_File_Is_Being_Saved", &[path.as_str()])))?;
        reservation.run(|| {
            if !Arc::ptr_eq(&disk, &files.0.project.target().0) || files.new_destination(&disk, &paths)? != destination
            {
                return Err(AppError::conflict(format!("Destination changed for {path}")));
            }
            staged.commit(false)?;
            files.0.statuses.forget(&path);
            Ok(())
        })
    }
}
