//! The folders the files are in: the app's and the project's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::{fs, io, thread};

use sb_contract::{AppError, InFile, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{ProjectFiles, Text, VfsPath, Warning};
use serde::de::DeserializeOwned;

use super::data;

/// A folder or file, and the localization key of the message when it can't be read, which gets the path.
#[derive(Clone, Copy)]
pub struct Kind(pub &'static str, pub &'static str);

pub enum File {
    App(PathBuf),
    Project(VfsPath),
}

impl File {
    pub fn name(&self) -> &str {
        match self {
            Self::App(path) => path.file_name().and_then(|name| name.to_str()).unwrap_or_default(),
            Self::Project(path) => path.file_name(),
        }
    }
}

pub struct Loader<'a> {
    /// `Assets/PARAM/<game>`
    pub app: PathBuf,
    pub project: Option<&'a ProjectFiles>,
    /// `.smithbox/Assets/PARAM/<game>`
    pub project_folder: String,
    pub text: &'a Text,
    pub warnings: Vec<Warning>,
}

impl Loader<'_> {
    pub fn warn(&mut self, key: &str, arguments: &[&str], error: Option<AppError>) {
        self.warnings.push(Warning { message: (self.text)(key, arguments), error });
    }

    fn failed(&mut self, kind: Kind, path: &str, error: AppError) {
        self.warn(kind.1, &[path], Some(error));
    }

    /// The files of a folder with this extension (in lower case), by name. C# takes the order of the disk, which is the
    /// same on Windows, and files with any extension, also backups of the others.
    pub fn app_files(&mut self, kind: Kind, extension: &str) -> Vec<File> {
        self.app_files_in(kind, kind.0, extension)
    }

    pub fn app_files_in(&mut self, kind: Kind, folder: &str, extension: &str) -> Vec<File> {
        let folder = self.app.join(folder);
        match list(&folder, extension) {
            Ok(files) => files,
            Err(error) => {
                self.failed(kind, &folder.display().to_string(), error.into());
                Vec::new()
            }
        }
    }

    pub fn project_files(&mut self, kind: Kind, extension: &str) -> Vec<File> {
        let folder = format!("{}/{}", self.project_folder, kind.0);
        self.project_files_in(kind, &folder, extension)
    }

    pub fn project_files_in(&mut self, kind: Kind, folder: &str, extension: &str) -> Vec<File> {
        let Some(project) = self.project else { return Vec::new() };
        let files = VfsPath::new(folder).and_then(|folder| {
            let listed = project.project().list(&folder)?.into_iter().filter(|entry| !entry.is_folder);
            let paths = listed.filter_map(|entry| folder.join(&entry.name).ok());
            let mut paths: Vec<_> = paths.filter(|path| path.has_extension(extension)).collect();
            paths.sort_by_cached_key(|path| disk_order(path.file_name()));
            Ok(paths.into_iter().map(File::Project).collect())
        });
        files.unwrap_or_else(|error| {
            self.failed(kind, folder, error);
            Vec::new()
        })
    }

    pub fn bytes(&self, file: &File) -> Result<Vec<u8>> {
        match (file, self.project) {
            (File::App(path), _) => fs::read(path).in_file(path),
            (File::Project(path), Some(project)) => Ok(project.project().read(path)?.to_vec()),
            (File::Project(_), None) => Err(AppError::internal("There is no project")),
        }
    }

    pub fn display(&self, file: &File) -> String {
        match file {
            File::App(path) => path.display().to_string(),
            File::Project(path) => path.as_str().to_owned(),
        }
    }

    /// The contents of the files, in their order. Those that can't be read are left out.
    pub fn read<T: DeserializeOwned + Send>(&mut self, kind: Kind, files: &[File]) -> Vec<T> {
        let results = in_parallel(files, |file| self.bytes(file).and_then(|bytes| data::read(&bytes)));
        let mut read = Vec::with_capacity(files.len());
        for (file, result) in files.iter().zip(results) {
            match result {
                Ok(value) => read.push(value),
                Err(error) => self.failed(kind, &self.display(file), error),
            }
        }
        read
    }

    /// The project's files, if `with_project`, then the app's, unless `without_app`.
    pub fn read_both<T: DeserializeOwned + Send>(
        &mut self,
        kind: Kind,
        only: Option<&str>,
        with_project: bool,
        without_app: bool,
    ) -> Vec<T> {
        let mut files = if with_project { self.project_files(kind, ".json") } else { Vec::new() };
        if !without_app {
            files.extend(self.app_files(kind, ".json"));
        }
        if let Some(only) = only {
            files.retain(|file| file.name().eq_ignore_ascii_case(only));
        }
        self.read(kind, &files)
    }
}

/// Windows gives the files of a folder in the order of their names in upper case, where `_` comes after the letters.
fn disk_order(name: &str) -> Vec<u16> {
    name.to_uppercase().encode_utf16().collect()
}

fn list(folder: &Path, extension: &str) -> io::Result<Vec<File>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = to_lower_invariant(&entry.file_name().to_string_lossy());
        if name.ends_with(extension) && !entry.file_type()?.is_dir() {
            files.push((name, File::App(entry.path())));
        }
    }
    files.sort_by_cached_key(|(name, _)| disk_order(name));
    Ok(files.into_iter().map(|(_, file)| file).collect())
}

/// By name in any case. Of equal names the first one stays.
pub fn by_name(files: Vec<File>) -> HashMap<String, File> {
    let mut named = HashMap::with_capacity(files.len());
    for file in files {
        named.entry(to_lower_invariant(file.name())).or_insert(file);
    }
    named
}

/// The results in the order of the items. Reading hundreds of small files is mostly waiting, above all on Windows.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, usize::from).min(8).min(items.len() / 8);
    if threads < 2 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        while let Some((index, item)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, items.get(i)?))) {
            done.push((index, work(item)));
        }
        done
    };
    let mut results: Vec<(usize, R)> = thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
        let mut results = run();
        for other in others {
            results.extend(other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        results
    });
    results.sort_unstable_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn results_keep_their_order() {
        for count in [0, 1, 15, 16, 1000] {
            let items: Vec<usize> = (0..count).collect();
            assert_eq!(super::in_parallel(&items, |n| n * 2), items.iter().map(|n| n * 2).collect::<Vec<_>>());
        }
    }
}
