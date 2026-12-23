//! The project list: one file for each project in the app data folder, which the C# program uses too.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::{AppError, Descriptor, InFile, ProjectType, Result};
use sb_settings::settings::json::{self, Encoder};
use sb_settings::settings::write_file;
use sb_settings::{AppData, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::draft::enable_all_editors;
use crate::vfs::{Text, Warning};

/// Reads and writes the project files. Keep one for as long as the program runs: it knows what was last read, so that only what
/// changed here is written and the other program's changes stay.
pub struct Descriptors {
    folder: PathBuf,
    /// By the id. Held while files are read and written, so don't use this in a command that holds a lock.
    known: Mutex<HashMap<String, Known>>,
}

struct Known {
    file: PathBuf,
    /// As it was when it was last the same as the file.
    saved: Descriptor,
}

impl Default for Descriptors {
    fn default() -> Self {
        Self::in_folder(AppData::projects())
    }
}

impl Descriptors {
    /// The project list of the user.
    pub fn new() -> Self {
        Self::default()
    }

    /// For tests.
    pub fn in_folder(folder: PathBuf) -> Self {
        Self { folder, known: Mutex::default() }
    }

    /// Every project, in the order of the file names. One that can't be read is a warning, and its file is never written.
    pub fn load(&self, text: &Text) -> (Vec<Descriptor>, Vec<Warning>) {
        let mut known = self.known.lock();
        let mut warnings = Vec::new();
        let mut warn = |path: &Path, error: AppError| {
            let message = text("PROJECT_Setup_Read_Project_FAIL", &[&path.display().to_string()]);
            warnings.push(Warning { message, error: Some(error) });
        };
        let mut files = match find_files(&self.folder) {
            Ok(files) => files,
            Err(error) => {
                warn(&self.folder, Err::<(), _>(error).in_file(&self.folder).unwrap_err());
                Vec::new()
            }
        };
        files.sort_by_key(|path| path.file_name().unwrap_or_default().to_ascii_lowercase());

        known.clear();
        let mut found: Vec<Descriptor> = Vec::new();
        for file in files {
            let descriptor = match read(&file).in_file(&file) {
                Ok(descriptor) => descriptor,
                Err(error) => {
                    warn(&file, error);
                    continue;
                }
            };
            let id = descriptor.project_guid.clone();
            if let Some(first) = known.get(&id) {
                // Copies by hand. The one with the name both programs write counts
                let other = if file == self.path(&id) { &first.file } else { &file };
                let details = format!("{} has the id of another project", other.display());
                warn(other, AppError::conflict(details));
                if other == &file {
                    continue;
                }
                found.retain(|other| other.project_guid != id);
            }
            known.insert(id, Known { file, saved: descriptor.clone() });
            found.push(descriptor);
        }
        (found, warnings)
    }

    /// Writes what changed since the project was read. Keys that a newer program made stay.
    pub fn save(&self, descriptor: &Descriptor) -> Result<()> {
        let id = checked_id(&descriptor.project_guid)?;
        let mut known = self.known.lock();
        let file = known.get(&id).map_or_else(|| self.path(&id), |known| known.file.clone());
        let new = match read_text(&file) {
            Ok(text) => {
                // If it wasn't read before, all of it is written that differs from the file
                let saved = known.get(&id).map(|known| known.saved.clone());
                let saved = saved.or_else(|| json::from_str(&text).ok()).unwrap_or_default();
                match json::update(&text, &saved, descriptor, Encoder::Default) {
                    Ok(new) if new == text => None,
                    Ok(new) => Some(new),
                    Err(_) => {
                        // Not JSON any more
                        let backup = with_suffix(&file, ".bak");
                        fs::copy(&file, &backup).in_file(&backup)?;
                        Some(json::to_string(descriptor, Encoder::Default)?)
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Some(json::to_string(descriptor, Encoder::Default)?)
            }
            Err(error) => return Err(error).in_file(&file),
        };
        if let Some(new) = new {
            write_file(&file, new.as_bytes())?;
        }
        known.insert(id, Known { file, saved: descriptor.clone() });
        Ok(())
    }

    /// Adds a project to the list, with an id of its own. Also writes the `project.json` that other tools read, if the folder has
    /// none; when that fails it is only a warning.
    pub fn create(
        &self,
        template: &Descriptor,
        settings: &Settings,
        text: &Text,
    ) -> Result<(Descriptor, Vec<Warning>)> {
        let mut descriptor = template.clone();
        descriptor.project_guid = new_id();
        descriptor.project_name = descriptor.project_name.trim().to_owned();
        self.save(&descriptor)?;

        let file = Path::new(&descriptor.project_path).join("project.json");
        let result = write_legacy(&file, &descriptor, settings);
        let warnings = result.err().map(|error| Warning {
            message: text("EDITOR_Data_Failed_Write_File", &[&file.display().to_string()]),
            error: Some(error),
        });
        Ok((descriptor, warnings.into_iter().collect()))
    }

    /// Takes a project out of the list. Its own folder isn't touched.
    pub fn remove(&self, guid: &str) -> Result<()> {
        let id = checked_id(guid)?;
        let mut known = self.known.lock();
        let file = known.get(&id).map_or_else(|| self.path(&id), |known| known.file.clone());
        match fs::remove_file(&file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error).in_file(&file),
            _ => {}
        }
        known.remove(&id);
        Ok(())
    }

    fn path(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }
}

fn find_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        // Before the first project
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) && path.is_file() {
            files.push(path);
        }
    }
    Ok(files)
}

fn read_text(file: &Path) -> io::Result<String> {
    Ok(json::decode(&fs::read(file)?).into_owned())
}

fn read(file: &Path) -> Result<Descriptor> {
    let mut descriptor: Descriptor = json::from_str(&read_text(file)?)?;
    descriptor.project_guid = checked_id(&descriptor.project_guid)?;
    Ok(descriptor)
}

fn new_id() -> String {
    Uuid::new_v4().hyphenated().to_string()
}

/// The id as .NET writes it. It becomes the name of a file, so nothing else is let through.
fn checked_id(guid: &str) -> Result<String> {
    let id = Uuid::try_parse(guid).ok().filter(|_| guid.len() == 36);
    let id = id.ok_or_else(|| AppError::invalid(format!("\"{guid}\" is not the id of a project")))?;
    Ok(id.hyphenated().to_string())
}

fn with_suffix(file: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(file);
    name.push(suffix);
    name.into()
}

/// `LegacyProjectDescriptor`, for other tools.
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Legacy<'a> {
    project_name: &'a str,
    game_root: &'a str,
    game_type: ProjectType,
    pinned_params: [(); 0],
    pinned_rows: IndexMap<(), ()>,
    pinned_fields: IndexMap<(), ()>,
    use_loose_params: bool,
    partial_params: bool,
    last_fmg_language_used: &'static str,
}

fn write_legacy(file: &Path, descriptor: &Descriptor, settings: &Settings) -> Result<()> {
    if file.exists() || !file.parent().is_some_and(Path::is_dir) {
        return Ok(());
    }
    let legacy = Legacy {
        project_name: &descriptor.project_name,
        game_root: &descriptor.data_path,
        game_type: descriptor.project_type,
        pinned_params: [],
        pinned_rows: IndexMap::new(),
        pinned_fields: IndexMap::new(),
        use_loose_params: match descriptor.project_type {
            ProjectType::DS2 | ProjectType::DS2S => settings.param_editor.ParamEditor_Loose_Param_Mode_DS2,
            ProjectType::DS3 => settings.param_editor.ParamEditor_Loose_Param_Mode_DS3,
            _ => false,
        },
        partial_params: false,
        last_fmg_language_used: "engus",
    };
    write_file(file, json::to_string(&legacy, Encoder::Default)?.as_bytes())
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct LegacyFile {
    project_name: Option<String>,
    game_root: Option<String>,
    game_type: LegacyGame,
    pinned_params: Value,
    pinned_rows: Value,
    pinned_fields: Value,
}

#[derive(Deserialize)]
struct LegacyGame(ProjectType);

impl Default for LegacyGame {
    fn default() -> Self {
        Self(ProjectType::Undefined)
    }
}

/// Reads the `project.json` of an older version or another tool: a template for [`Descriptors::create`], with every editor on.
///
/// Pinned rows and fields were also saved as plain lists, which don't say what param they belong to. Those are left out.
pub fn import_legacy(path: &Path) -> Result<Descriptor> {
    let read = || -> Result<Option<LegacyFile>> { json::from_str(&read_text(path)?) };
    let legacy = read().in_file(path)?;
    let legacy = legacy.ok_or_else(|| AppError::invalid("The project file holds no descriptor")).in_file(path)?;

    let folder = path.parent().unwrap_or(Path::new(""));
    let mut descriptor = Descriptor {
        project_guid: new_id(),
        project_name: legacy.project_name.unwrap_or_default(),
        project_path: folder.display().to_string(),
        data_path: legacy.game_root.unwrap_or_default(),
        project_type: legacy.game_type.0,
        pinned_params: serde_json::from_value(legacy.pinned_params).unwrap_or_default(),
        pinned_rows: pins(legacy.pinned_rows),
        pinned_fields: pins(legacy.pinned_fields),
        ..Descriptor::default()
    };
    enable_all_editors(&mut descriptor, true);
    Ok(descriptor)
}

fn pins<T: for<'de> Deserialize<'de>>(value: Value) -> IndexMap<String, Vec<T>> {
    let pins: IndexMap<String, Option<Vec<T>>> = serde_json::from_value(value).unwrap_or_default();
    pins.into_iter().map(|(param, pins)| (param, pins.unwrap_or_default())).collect()
}
