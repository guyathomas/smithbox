use super::CameraClip;
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use parking_lot::Mutex;
use sb_contract::{AppError, ErrorCode, InFile, ProjectType, Result};
use sb_project::vfs::VfsPath;
use sb_settings::settings::{stage_file, AppData};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// A name can be reused after a clip is removed, so a command also identifies the version it saw.
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
pub struct ClipFile {
    pub key: String,
    pub revision: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClipInfo {
    pub file: ClipFile,
    pub name: String,
    pub map_id: String,
    pub created: String,
    pub duration: f32,
    pub samples: u32,
    pub capture_rate: f32,
    pub smoothed_seconds: f32,
}

fn revision(bytes: &[u8]) -> String {
    let mut value = DefaultHasher::new();
    bytes.hash(&mut value);
    format!("{:016x}", value.finish())
}

fn info(key: &str, clip: &CameraClip, bytes: &[u8]) -> ClipInfo {
    ClipInfo {
        file: ClipFile { key: key.to_owned(), revision: revision(bytes) },
        name: clip.name.clone(),
        map_id: clip.map_id.clone(),
        created: clip.created.clone(),
        duration: clip.duration(),
        samples: clip.samples.len() as u32,
        capture_rate: clip.capture_rate,
        smoothed_seconds: clip.smoothed_seconds,
    }
}

// C# writes local DateTime values with a UTC offset. Older files can be unspecified or date-only.
fn created_at(value: &str) -> Option<NaiveDateTime> {
    if let Ok(time) = DateTime::parse_from_rfc3339(value) {
        return Some(time.naive_utc());
    }
    let local = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()
        .or_else(|| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0))?;
    Some(local.and_local_timezone(chrono::Local).earliest().map_or(local, |time| time.naive_utc()))
}

// Existing Unix recordings can have a reserved device name. New clips must travel to Windows.
fn safe(name: &str) -> String {
    file_stem(name, true)
}

fn file_stem(name: &str, portable: bool) -> String {
    let name = name.trim_start().trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let name: String =
        name.chars()
            .map(|c| {
                if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
    if name.is_empty() {
        "Clip".to_owned()
    } else if portable && VfsPath::new(&format!("{name}.json")).is_err() {
        // Names such as CON and COM1 are reserved even with an extension on Windows.
        format!("_{name}")
    } else {
        name
    }
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

/// Serialize publication and removal across map views and projects targeting the same game.
static EDIT: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub struct Store {
    folder: PathBuf,
    legacy: Option<PathBuf>,
    game: ProjectType,
}

impl Store {
    pub fn for_game(game: ProjectType) -> Self {
        let mut store = Self::at(AppData::root(), game);
        if let Some(program) = std::env::current_exe().ok().and_then(|path| path.parent().map(Path::to_owned)) {
            store = store.with_legacy(&program.join(".smithbox"));
        }
        store
    }

    pub fn at(root: &Path, game: ProjectType) -> Self {
        Self { folder: root.join("Camera Clips").join(game.to_string()), legacy: None, game }
    }

    /// The C# application keeps recordings beside the executable. New takes go into the current app's folder.
    pub(super) fn with_legacy(mut self, root: &Path) -> Self {
        let folder = root.join("Camera Clips").join(self.game.to_string());
        self.legacy = (folder != self.folder).then_some(folder);
        self
    }

    fn path(&self, key: &str) -> Result<PathBuf> {
        // ':' cannot occur in a saved clip name. A source prefix preserves both same-named recordings
        // and the exact spelling of a legacy or upper-case extension on a case-sensitive filesystem.
        if let Some((source, name)) = key.split_once(':') {
            let root = match source {
                "legacy" => self.legacy.as_ref(),
                "local" => Some(&self.folder),
                _ => None,
            };
            if let Some(root) = root.filter(|_| valid_recording(name)) {
                return Ok(root.join(name));
            }
            return Err(AppError::invalid("Invalid camera clip file"));
        }
        if file_stem(key, cfg!(windows)) != key {
            return Err(AppError::invalid("Invalid camera clip name"));
        }
        Ok(self.folder.join(format!("{key}.json")))
    }

    pub fn list(&self) -> Result<Vec<ClipInfo>> {
        self.list_with(|| Ok(()))
    }

    pub fn list_with(&self, mut check: impl FnMut() -> Result<()>) -> Result<Vec<ClipInfo>> {
        let mut result = Vec::new();
        for folder in std::iter::once(&self.folder).chain(&self.legacy) {
            let files = match fs::read_dir(folder) {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) if folder != &self.folder => {
                    tracing::warn!(?folder, "Could not open the old camera clip folder: {error}");
                    continue;
                }
                result => result.in_file(folder)?,
            };
            for item in files {
                check()?;
                let file = item.in_file(folder)?;
                let path = file.path();
                if !file.file_type().in_file(&path)?.is_file() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|name| name.to_str()).filter(|name| valid_recording(name))
                else {
                    continue;
                };
                let key = if folder != &self.folder {
                    format!("legacy:{name}")
                } else if let Some(key) = name.strip_suffix(".json") {
                    key.to_owned()
                } else {
                    format!("local:{name}")
                };
                let read = || -> Result<ClipInfo> {
                    let bytes = fs::read(&path).in_file(&path)?;
                    let clip = parse_at(&path, &bytes)?;
                    Ok(info(&key, &clip, &bytes))
                };
                match read() {
                    Ok(clip) => result.push(clip),
                    Err(error) => tracing::warn!(?path, "Could not load a camera clip: {error}"),
                }
            }
        }
        result.sort_by_cached_key(|item| (Reverse(created_at(&item.created)), item.name.clone()));
        Ok(result)
    }

    fn read(&self, file: &ClipFile) -> Result<Vec<u8>> {
        let path = self.path(&file.key)?;
        let meta = fs::symlink_metadata(&path).in_file(&path)?;
        if !meta.is_file() || linked(&meta) {
            return Err(AppError::invalid("Invalid camera clip file"));
        }
        let bytes = fs::read(&path).in_file(&path)?;
        if file.revision != revision(&bytes) {
            return Err(AppError::conflict("This camera clip changed. Refresh the clip list."));
        }
        Ok(bytes)
    }

    pub fn load(&self, file: &ClipFile) -> Result<CameraClip> {
        parse_at(&self.path(&file.key)?, &self.read(file)?)
    }

    // A case-only change on a case-insensitive volume addresses the same entry.
    // Check the actual spellings, so two distinct Linux files (including hard links) never qualify.
    fn same_entry(&self, file: &ClipFile, target: &Path) -> Result<bool> {
        let source = self.path(&file.key)?;
        if source == target {
            return Ok(true);
        }
        if source.parent() != target.parent() || !target.try_exists().in_file(target)? {
            return Ok(false);
        }
        let from = source.file_name().and_then(|v| v.to_str()).unwrap_or_default();
        let to = target.file_name().and_then(|v| v.to_str()).unwrap_or_default();
        if from.to_lowercase() != to.to_lowercase() {
            return Ok(false);
        }
        let mut found = false;
        for entry in fs::read_dir(&self.folder).in_file(&self.folder)? {
            let name = entry.in_file(&self.folder)?.file_name();
            if name == to {
                return Ok(false);
            }
            found |= name == from;
        }
        Ok(found)
    }

    fn publish(&self, clip: &mut CameraClip, name: &str, replace: Option<&ClipFile>) -> Result<ClipInfo> {
        clip.name = name.to_owned();
        clip.game = self.game.to_string();
        // System.Text.Json requires a valid DateTime, including for a legacy clip without a date.
        if clip.created.is_empty() {
            clip.created = "0001-01-01T00:00:00".into();
        }
        let bytes = clip.bytes()?;
        let path = self.path(name)?;
        let staged = stage_file(&path, &bytes)?;
        if let Some(file) = replace {
            staged.commit_if(true, || {
                if !self.same_entry(file, &path)? {
                    return Err(AppError::conflict("The recording to rename changed"));
                }
                self.read(file)?;
                Ok(())
            })?;
        } else {
            staged.commit(false)?;
        }
        Ok(info(name, clip, &bytes))
    }

    pub fn save_new(&self, mut clip: CameraClip) -> Result<ClipInfo> {
        let _edit = EDIT.lock();
        let wanted = safe(&clip.name);
        for index in 1.. {
            let name = if index == 1 { wanted.clone() } else { format!("{wanted}_{index}") };
            let path = self.path(&name)?;
            if path.symlink_metadata().is_ok() {
                continue;
            }
            match self.publish(&mut clip, &name, None) {
                Err(error) if error.code == ErrorCode::Conflict && path.symlink_metadata().is_ok() => continue,
                other => return other,
            }
        }
        unreachable!()
    }

    pub fn rename(&self, file: &ClipFile, name: &str) -> Result<ClipInfo> {
        let _edit = EDIT.lock();
        let bytes = self.read(file)?;
        let mut clip = parse_at(&self.path(&file.key)?, &bytes)?;
        let name = safe(name);
        if name == clip.name {
            return Ok(info(&file.key, &clip, &bytes));
        }
        // Do not publish under a second name unless a recoverable copy of the first exists.
        self.backup(file)?;
        if self.same_entry(file, &self.path(&name)?)? {
            return self.publish(&mut clip, &name, Some(file));
        }
        let result = self.publish(&mut clip, &name, None)?;
        if let Err(error) = self.unpublish(file) {
            // An external edit may have landed between publication and removal. Roll back just
            // our own new revision, never a replacement made by another program.
            self.unpublish(&result.file)?;
            return Err(error);
        }
        Ok(result)
    }

    pub fn remove(&self, file: &ClipFile) -> Result<()> {
        let _edit = EDIT.lock();
        self.backup(file)?;
        self.unpublish(file)
    }

    // A removed recording stays recoverable. The cutscene import list only reads the parent folder.
    fn backup(&self, file: &ClipFile) -> Result<()> {
        let folder = self.folder.join(".archive");
        fs::create_dir_all(&folder).in_file(&folder)?;
        let meta = folder.symlink_metadata().in_file(&folder)?;
        if !meta.is_dir() || linked(&meta) {
            return Err(AppError::conflict("The camera clip archive must be a regular folder"));
        }
        let bytes = self.read(file)?;
        let archived = folder.join(format!("{}-{}.json", safe(&file.key), file.revision));
        // A link to the active recording has matching bytes but cannot restore a deleted take.
        match archived.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                stage_file(&archived, &bytes)?.commit(false)?
            }
            Err(error) => return Err(error).in_file(&archived),
            Ok(meta) => {
                if !meta.is_file() || linked(&meta) || fs::read(&archived).in_file(&archived)? != bytes {
                    return Err(AppError::conflict("A different recording already exists in the archive"));
                }
            }
        }
        Ok(())
    }

    fn unpublish(&self, file: &ClipFile) -> Result<()> {
        let path = self.path(&file.key)?;
        self.read(file)?;
        fs::remove_file(&path).in_file(&path)
    }
}

fn valid_recording(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, extension)| {
        extension.eq_ignore_ascii_case("json") && file_stem(stem, cfg!(windows)) == stem
    })
}

fn parse_at(path: &Path, bytes: &[u8]) -> Result<CameraClip> {
    let mut clip = CameraClip::parse(bytes)?;
    if clip.name.is_empty() {
        clip.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    }
    Ok(clip)
}
