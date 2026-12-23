//! The copies that saves leave in the project's folder, and deleting them.

use std::path::{Path, PathBuf};
use std::{fs, io};

use sb_contract::{AppError, Descriptor, InFile, Result};

use super::draft::is_inside;
use super::names::split_extension;
use crate::vfs::{Text, Warning};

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
    /// The time of the save.
    pub name: String,
    pub size: u64,
}

/// Finds the `.prev` and `.bak` files of a project, for the question before they are deleted.
pub fn find_backup_files(descriptor: &Descriptor, text: &Text) -> Result<BackupFiles> {
    let root = project_folder(descriptor, text)?;
    let game = Path::new(&descriptor.data_path);
    let has_game = !descriptor.data_path.trim().is_empty();
    let mut found = BackupFiles::default();
    walk(root, &mut |path, size| {
        let extension = split_extension(path.file_name().and_then(|name| name.to_str()).unwrap_or_default()).1;
        let is_bak = extension.eq_ignore_ascii_case("bak");
        if !is_bak && !extension.eq_ignore_ascii_case("prev") {
            return;
        }
        if is_bak && has_game && is_inside(path, game) {
            found.kept_originals = true;
            return;
        }
        let name = path.strip_prefix(root).unwrap_or(path).display().to_string();
        found.files.push(BackupFile { path: path.to_owned(), name, size, is_bak });
    })
    .in_file(root)?;
    found.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// Deletes them for good. Those that can't be deleted are warnings.
pub fn delete_backup_files(files: &[BackupFile], text: &Text) -> Vec<Warning> {
    files.iter().filter_map(|file| failure(fs::remove_file(&file.path), &file.path, text)).collect()
}

/// The folders that saves make when `Project_Enable_Comprehensive_Backups` is on, the oldest first.
pub fn find_backup_folders(descriptor: &Descriptor, text: &Text) -> Result<Vec<BackupFolder>> {
    let folder = project_folder(descriptor, text)?.join(".backup");
    let entries = match fs::read_dir(&folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.in_file(&folder)?,
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.in_file(&folder)?;
        // Not a link: only what is in this folder may be deleted
        if entry.file_type().in_file(entry.path())?.is_dir() {
            let mut size = 0;
            walk(&entry.path(), &mut |_, file| size += file).in_file(entry.path())?;
            found.push(BackupFolder { path: entry.path(), name: entry.file_name().display().to_string(), size });
        }
    }
    found.sort_by_key(|folder| folder.name.to_lowercase());
    Ok(found)
}

/// Deletes them for good. Those that can't be deleted are warnings.
pub fn delete_backup_folders(folders: &[BackupFolder], text: &Text) -> Vec<Warning> {
    folders.iter().filter_map(|folder| failure(fs::remove_dir_all(&folder.path), &folder.path, text)).collect()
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

/// Every file in a folder with its size. Doesn't follow links, which could lead out of it, and leaves out `.git`, where a branch
/// may have such a name.
fn walk(folder: &Path, found: &mut dyn FnMut(&Path, u64)) -> io::Result<()> {
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if entry.file_name() != ".git" {
                    folders.push(entry.path());
                }
            } else if kind.is_file() {
                found(&entry.path(), entry.metadata().map_or(0, |metadata| metadata.len()));
            }
        }
    }
    Ok(())
}
