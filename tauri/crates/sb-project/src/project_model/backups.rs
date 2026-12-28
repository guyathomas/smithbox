//! The copies that saves leave in the project's folder, and deleting them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use sb_contract::{AppError, Descriptor, InFile, Result};

use super::draft::is_inside;
use super::names::split_extension;
use crate::vfs::{Text, Warning};

mod review;
use review::{linked, Directory, Inventory, Version};

/// What [`delete_backup_files`] can delete.
#[derive(Debug, Clone, Default)]
pub struct BackupFiles {
    /// By their paths.
    pub files: Vec<BackupFile>,
    /// There are `.bak` files that aren't in the list, because they are in the game's folder: they may be the only copies of the
    /// original files.
    pub kept_originals: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFile {
    path: PathBuf,
    version: Arc<Version>,
    /// From the project's folder.
    pub name: String,
    pub size: u64,
    /// `.bak`, otherwise `.prev`.
    pub is_bak: bool,
}

/// A folder in `.backup` with the files of one save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFolder {
    path: PathBuf,
    inventory: Arc<Inventory>,
    /// The time of the save.
    pub name: String,
    pub size: u64,
}

/// Finds the `.prev` and `.bak` files of a project, for the question before they are deleted.
pub fn find_backup_files(descriptor: &Descriptor, text: &Text) -> Result<BackupFiles> {
    scan_backup_files(descriptor, text, &|| false)
}

/// Like [`find_backup_files`], with cancellation while walking folders or reading a large backup.
pub fn scan_backup_files(descriptor: &Descriptor, text: &Text, cancelled: &dyn Fn() -> bool) -> Result<BackupFiles> {
    let root = project_folder(descriptor, text)?;
    let game = Path::new(&descriptor.data_path);
    let has_game = !descriptor.data_path.trim().is_empty();
    let mut found = BackupFiles::default();
    let start = Directory::project(root).in_file(root)?;
    let scan = review::walk(start, false, cancelled, |folder, path, meta| {
        let extension = split_extension(path.file_name().and_then(|name| name.to_str()).unwrap_or_default()).1;
        let is_bak = extension.eq_ignore_ascii_case("bak");
        if !is_bak && !extension.eq_ignore_ascii_case("prev") {
            return Ok(());
        }
        if is_bak && has_game && is_inside(path, game) {
            found.kept_originals = true;
            return Ok(());
        }
        let name = path.strip_prefix(root).unwrap_or(path).display().to_string();
        let version = Arc::new(Version::read(folder, path, meta, cancelled)?);
        found.files.push(BackupFile { path: path.to_owned(), version, name, size: meta.len(), is_bak });
        Ok(())
    });
    if cancelled() {
        return Err(AppError::cancelled());
    }
    scan.in_file(root)?;
    found.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// Deletes them for good. Those that can't be deleted are warnings.
pub fn delete_backup_files(files: &[BackupFile], text: &Text) -> Vec<Warning> {
    files.iter().filter_map(|file| failure(file.version.remove(&file.path), &file.path, text)).collect()
}

/// The folders that saves make when `Project_Enable_Comprehensive_Backups` is on, the oldest first.
pub fn find_backup_folders(descriptor: &Descriptor, text: &Text) -> Result<Vec<BackupFolder>> {
    scan_backup_folders(descriptor, text, &|| false)
}

/// Like [`find_backup_folders`], but a cancelled search returns no partial inventory.
pub fn scan_backup_folders(
    descriptor: &Descriptor,
    text: &Text,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<BackupFolder>> {
    if cancelled() {
        return Err(AppError::cancelled());
    }
    let root = project_folder(descriptor, text)?;
    let project = Directory::project(root).in_file(root)?;
    let folder = root.join(".backup");
    let backup = match project.child(&folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        result => result.in_file(&folder)?,
    };
    let mut found = Vec::new();
    for entry in fs::read_dir(&folder).in_file(&folder)? {
        if cancelled() {
            return Err(AppError::cancelled());
        }
        let entry = entry.in_file(&folder)?;
        let path = entry.path();
        let meta = entry.metadata().in_file(&path)?;
        if meta.is_dir() && !linked(&meta) && entry.file_name() != ".git" {
            let save = backup.child(&path).in_file(&path)?;
            let inventory = Inventory::read(save, cancelled);
            if cancelled() {
                return Err(AppError::cancelled());
            }
            let inventory = Arc::new(inventory.in_file(&path)?);
            let size = inventory.size;
            found.push(BackupFolder { path, inventory, name: entry.file_name().display().to_string(), size });
        }
    }
    found.sort_by_key(|folder| folder.name.to_lowercase());
    Ok(found)
}

/// Deletes them for good. Those that can't be deleted are warnings.
pub fn delete_backup_folders(folders: &[BackupFolder], text: &Text) -> Vec<Warning> {
    folders.iter().filter_map(|folder| failure(folder.inventory.remove(), &folder.path, text)).collect()
}

fn project_folder<'a>(descriptor: &'a Descriptor, text: &Text) -> Result<&'a Path> {
    let folder = Path::new(&descriptor.project_path);
    if descriptor.project_path.trim().is_empty() || !folder.is_dir() {
        let error = AppError::from(io::Error::from(io::ErrorKind::NotFound));
        let message = text("PROJECT_Util_Missing_Directory_For_Backup", &[&descriptor.project_path]);
        return Err(AppError { message, ..error });
    }
    Ok(folder)
}

fn failure(result: io::Result<()>, path: &Path, text: &Text) -> Option<Warning> {
    let error = result.err().filter(|error| error.kind() != io::ErrorKind::NotFound)?;
    let message = text("PROJECT_Util_Failed_To_Delete", &[&format!("{}: {error}", path.display())]);
    Some(Warning { message, error: Err::<(), _>(error).in_file(path).err() })
}
