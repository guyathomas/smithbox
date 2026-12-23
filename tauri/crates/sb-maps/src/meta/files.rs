//! Reading the files of a folder one by one, and the JSON files a project keeps for itself.

use std::path::Path;
use std::{fs, io};

use sb_contract::{AppError, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{ProjectFiles, Text, VfsPath, Warning, WriteOptions};
use sb_settings::json::{self, Encoder};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

pub struct File {
    path: String,
    /// Without the extension.
    pub name: String,
    data: Result<Vec<u8>>,
}

/// Collects what can't be read.
pub struct Loader<'a> {
    pub text: &'a Text,
    pub warnings: Vec<Warning>,
}

impl<'a> Loader<'a> {
    pub fn new(text: &'a Text) -> Self {
        Self { text, warnings: Vec::new() }
    }

    /// `key` is the text of the message, which gets the file and the reason.
    pub fn warn(&mut self, key: &str, path: &str, error: AppError) {
        let message = (self.text)(key, &[path, &error.message]);
        self.warnings.push(Warning { message, error: Some(error.with_details(path)) });
    }

    /// What `parse` makes of each file, with the file's name. Files that hold nothing are left out.
    pub fn parse<T>(
        &mut self,
        key: &str,
        files: Vec<File>,
        parse: impl Fn(&[u8]) -> Result<Option<T>>,
    ) -> Vec<(String, T)> {
        let mut parsed = Vec::with_capacity(files.len());
        for File { path, name, data } in files {
            match data.and_then(|data| parse(&data)) {
                Ok(value) => parsed.extend(value.map(|value| (name, value))),
                Err(error) => self.warn(key, &path, error),
            }
        }
        parsed
    }

    /// The files with this extension (in lower case) in a folder that comes with the program. None if it isn't there.
    pub fn app_files(&mut self, key: &str, folder: &Path, extension: &str) -> Vec<File> {
        let names = names_in(folder, false).unwrap_or_else(|error| {
            self.warn(key, &folder.display().to_string(), error.into());
            Vec::new()
        });
        in_order(names, extension, |name| {
            let path = folder.join(name);
            (path.display().to_string(), fs::read(&path).map_err(AppError::from))
        })
    }

    /// One file that comes with the program. None if it isn't there.
    pub fn app_file(path: &Path) -> Vec<File> {
        match fs::read(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            data => {
                vec![File { path: path.display().to_string(), name: String::new(), data: data.map_err(AppError::from) }]
            }
        }
    }

    pub fn project_files(&mut self, key: &str, files: &ProjectFiles, folder: &str, extension: &str) -> Vec<File> {
        let listed = VfsPath::new(folder).and_then(|folder| files.project().list(&folder));
        let listed = listed.unwrap_or_else(|error| {
            self.warn(key, folder, error);
            Vec::new()
        });
        let names = listed.into_iter().filter(|entry| !entry.is_folder).map(|entry| entry.name).collect();
        in_order(names, extension, |name| {
            let path = format!("{folder}/{name}");
            let data = VfsPath::new(&path).and_then(|path| files.project().read(&path));
            (path, data.map(|data| data.to_vec()))
        })
    }
}

/// The names of the files or folders in a folder.
pub fn names_in(folder: &Path, folders: bool) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() == folders {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

/// C# takes the files in the order of the disk, which on Windows is that of their names in upper case. It also takes
/// files with any extension, such as the copies of others.
fn in_order(mut names: Vec<String>, extension: &str, read: impl Fn(&str) -> (String, Result<Vec<u8>>)) -> Vec<File> {
    names.retain(|name| to_lower_invariant(name).ends_with(extension));
    names.sort_by_cached_key(|name| name.to_uppercase().encode_utf16().collect::<Vec<_>>());
    let file = |name: String| {
        let (path, data) = read(&name);
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        File { path, name: stem.to_owned(), data }
    };
    names.into_iter().map(file).collect()
}

/// Reads JSON as `System.Text.Json` does: a key may be there twice, and a null is allowed everywhere. It counts as if
/// it weren't there. `None` when the whole file is null.
pub fn read_json<T: DeserializeOwned>(data: &[u8]) -> Result<Option<T>> {
    let text = json::decode(data);
    if text.trim() == "null" {
        return Ok(None);
    }
    // Serde would take a list for the members in their order
    if !text.trim_start().starts_with('{') {
        return Err(AppError::invalid("The file doesn't hold a JSON object"));
    }
    let value = json::from_str(&text).or_else(|_| {
        let mut value: Value = json::from_str(&text)?;
        remove_nulls(&mut value);
        Ok::<_, AppError>(serde_json::from_value(value)?)
    });
    Ok(Some(value?))
}

fn remove_nulls(value: &mut Value) {
    match value {
        Value::Object(members) => {
            members.retain(|_, value| !value.is_null());
            members.values_mut().for_each(remove_nulls);
        }
        Value::Array(items) => {
            items.retain(|item| !item.is_null());
            items.iter_mut().for_each(remove_nulls);
        }
        _ => {}
    }
}

/// Writes a file that a project keeps for itself, if it changed. When the file that is there can't be read, it is
/// kept as `.bak`: it was shown as empty, so what is in it isn't in `value`.
pub fn write_json<T: Serialize + DeserializeOwned>(
    files: &ProjectFiles,
    path: &str,
    value: &T,
    encoder: Encoder,
) -> Result<()> {
    let path = VfsPath::new(path)?;
    let text = json::to_string(value, encoder)?;
    if let Some(old) = files.project().try_read(&path)? {
        if *old == *text.as_bytes() {
            return Ok(());
        }
        if read_json::<T>(&old).is_err() {
            let copy = path.with_suffix(".bak")?;
            if files.project().try_read(&copy)?.as_ref() != Some(&old) {
                // An older copy may be of a better file, so that is kept too
                files.write(&copy, &old, &WriteOptions::default())?;
            }
        }
    }
    files.write(&path, text.as_bytes(), &WriteOptions::NO_COPIES)
}
