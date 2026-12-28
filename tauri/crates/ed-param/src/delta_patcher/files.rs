//! The folder of the patches, which every project and the C# program share.

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{fs, io};

use sb_contract::{AppError, Result};
use sb_project::project_model::names::{culture_order, is_safe_file_name};
use sb_settings::settings::{json, write_file};
use sb_settings::{AppData, Localization};
use serde::Deserialize;

use super::patch::{or_default, DeltaPatch};

const EXTENSION: &str = "json";

#[derive(Debug, Clone)]
pub struct PatchFolder(PathBuf);

impl Default for PatchFolder {
    fn default() -> Self {
        Self(AppData::root().join("Data").join("Param Deltas"))
    }
}

/// What the list shows of a patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct PatchHeader {
    #[serde(deserialize_with = "or_default")]
    pub project_type: i32,
    #[serde(deserialize_with = "or_default")]
    pub param_version: u64,
    pub tag: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PatchFile {
    /// Without the extension.
    pub name: String,
    /// Or why it can't be read.
    pub header: Result<PatchHeader, String>,
    /// The size and time of the file when it was read.
    stamp: Option<(u64, SystemTime)>,
}

impl PatchFolder {
    /// Another folder, for tests.
    pub fn at(folder: impl Into<PathBuf>) -> Self {
        Self(folder.into())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(format!("{name}.{EXTENSION}"))
    }

    /// The file of a new patch. Fails when the name is no name for one.
    pub(crate) fn new_file(&self, name: &str, words: &Localization) -> Result<PathBuf> {
        if name.trim().is_empty() {
            return Err(AppError::invalid(words.get("PARAM_DeltaPatcher_Exporter_Filename_Empty")));
        }
        match is_safe_file_name(name) {
            true => Ok(self.file(name)),
            false => Err(AppError::invalid(words.format("EDITOR_Invalid_File_Name", &[&name]))),
        }
    }

    /// Whether a patch can be written with this name. `Conflict` with a question for the user when there is one already.
    pub fn check_new(&self, name: &str, overwrite: bool, words: &Localization) -> Result<()> {
        let file = self.new_file(name, words)?;
        match !overwrite && file.exists() {
            true => {
                let file = file.display().to_string();
                Err(AppError::conflict(words.format("PARAM_DeltaPatcher_Exporter_Overwrite_Patch", &[&file])))
            }
            false => Ok(()),
        }
    }

    pub fn read(&self, name: &str, words: &Localization) -> Result<DeltaPatch> {
        let file = self.file(name);
        let failed = |key, error: String| {
            AppError::invalid(words.format(key, &[&file.display().to_string()])).with_details(error)
        };
        let data = fs::read(&file).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => {
                AppError::not_found(words.format("PARAM_DeltaPatcher_Find_Patch_FAIL", &[&file.display().to_string()]))
            }
            _ => failed("PARAM_DeltaPatcher_Read_Patch_FAIL", error.to_string()),
        })?;
        DeltaPatch::read(&data).map_err(|error| failed("PARAM_DeltaPatcher_Deserialize_Patch_FAIL", error.message))
    }

    /// Replaces the patch that has this name. [`check_new`](Self::check_new) says whether there is one.
    pub fn write(&self, name: &str, patch: &DeltaPatch, words: &Localization) -> Result<()> {
        let file = self.new_file(name, words)?;
        write_file(&file, &patch.write()?).map_err(|error| {
            let message = words.format("PARAM_DeltaPatcher_Write_Patch_FAIL", &[&file.display().to_string()]);
            AppError::invalid(message).with_details(error.message)
        })
    }

    /// Gives a patch another name and tag. The old file goes once the new one is there.
    pub fn rename(&self, old: &str, new: &str, tag: &str, words: &Localization) -> Result<()> {
        let (old_file, new_file) = (self.file(old), self.new_file(new, words)?);
        // Also when only the case is another one, where that doesn't count
        let is_same_file = fs::canonicalize(&new_file).is_ok_and(|new| fs::canonicalize(&old_file).ok() == Some(new));
        if new_file.exists() && !is_same_file {
            return Err(AppError::conflict(words.format("PARAM_DeltaPatcher_Name_Taken", &[&new])));
        }
        let patch = DeltaPatch { tag: Some(tag.to_owned()), ..self.read(old, words)? };
        if is_same_file {
            fs::rename(old_file, new_file)?;
        }
        self.write(new, &patch, words)?;
        match is_same_file {
            true => Ok(()),
            false => self.delete(old),
        }
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.file(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(AppError::from(error).with_details(self.file(name).display().to_string()))
            }
            _ => Ok(()),
        }
    }

    /// The patches by name. Those in `known` are only read again when they have changed. `progress` gets how many are done,
    /// and how many there are.
    pub fn list(
        &self,
        known: &[PatchFile],
        words: &Localization,
        progress: impl Fn(usize, usize) -> Result<()>,
    ) -> Result<Vec<PatchFile>> {
        let folder = match fs::read_dir(&self.0) {
            Ok(folder) => folder,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(AppError::from(error).with_details(self.0.display().to_string())),
        };
        let name = |entry: io::Result<fs::DirEntry>| {
            let path = entry.ok()?.path();
            let is_patch = path.extension()?.eq_ignore_ascii_case(EXTENSION) && path.is_file();
            is_patch.then(|| path.file_stem()?.to_str().map(str::to_owned)).flatten()
        };
        let mut names: Vec<_> = folder.filter_map(name).collect();
        names.sort_by(|a, b| culture_order(a, b).then_with(|| a.cmp(b)));
        let count = names.len();
        let mut files = Vec::with_capacity(count);
        for name in names {
            progress(files.len(), count)?;
            let stamp = fs::metadata(self.file(&name)).ok().and_then(|data| Some((data.len(), data.modified().ok()?)));
            let same = known.iter().find(|file| file.name == name && file.stamp == stamp && stamp.is_some());
            files.push(same.cloned().unwrap_or_else(|| {
                let header = self.read_header(&name, words);
                PatchFile { name, header, stamp }
            }));
        }
        Ok(files)
    }

    fn read_header(&self, name: &str, words: &Localization) -> Result<PatchHeader, String> {
        let header =
            fs::read(self.file(name)).map_err(AppError::from).and_then(|data| json::from_str(&json::decode(&data)));
        header.map_err(|error| {
            tracing::warn!("{}: {error}", words.format("PARAM_DeltaPatcher_Read_Patch_FAIL", &[&name]));
            error.message
        })
    }
}
