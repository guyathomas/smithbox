//! Faces in files of their own (`*.face.json`), to share them and to bring them into other projects and games. The C# program
//! reads and writes the same.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use ed_param::bank::ParamDoc;
use ed_preview::composition::FieldRow;
use indexmap::IndexMap;
use sb_contract::{AppError, Project, Result};
use sb_facegen::solver::Side;
use sb_params::Value;
use sb_project::project_model::names::to_file_name;
use sb_project::project_model::ProjectModel;
use sb_settings::settings::json::{self, Encoder};
use sb_settings::settings::write_file;
use sb_settings::{AppData, Localization};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::import::{is_facegen_field, to_game_value};
use super::layout::{FieldGroup, FieldKind};
use super::params::FaceParams;

const FORMAT: &str = "Smithbox FaceGen Face";
const VERSION: i32 = 1;

pub const EXTENSION: &str = ".face.json";

/// A face as it is saved. A file doesn't need to have all of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FaceFile {
    format: String,
    version: i32,
    pub name: String,
    /// The folder name of the game that it is from: `ER`.
    pub game: String,
    /// The name of its face param.
    pub param: String,
    /// The ID of its row.
    pub source_id: i32,
    /// When, as ISO 8601.
    pub saved: String,
    /// Which FaceGen model the coefficients are for. 0 if it isn't known.
    pub geometry_basis: u32,
    /// What the row had, by field. This is exact for the same game and param.
    pub fields: IndexMap<String, f64>,
    /// The colors and amounts as the game takes them, since a byte stands for another amount in each game.
    pub values: IndexMap<String, f32>,
    /// The coefficients, which mean the same in all games.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<Vec<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<Vec<f32>>,
}

impl Default for FaceFile {
    fn default() -> Self {
        Self {
            format: FORMAT.to_owned(),
            version: VERSION,
            name: String::new(),
            game: String::new(),
            param: String::new(),
            source_id: 0,
            saved: "0001-01-01T00:00:00".to_owned(),
            geometry_basis: 0,
            fields: IndexMap::new(),
            values: IndexMap::new(),
            shape: None,
            texture: None,
        }
    }
}

impl FaceFile {
    /// `groups` are those of the param.
    pub fn of_row(
        params: &FaceParams,
        doc: &ParamDoc,
        row: FieldRow,
        game: &str,
        name: &str,
        groups: &[FieldGroup],
    ) -> Self {
        let number = |value: Value| match value {
            Value::Text(_) | Value::Bytes(_) => None,
            value => value.to_f64().ok(),
        };
        let mut fields = IndexMap::new();
        for column in doc.param().columns() {
            let Some(field) = doc.param().field(column) else { continue };
            if let Some(value) = row.value(&field.internal_name).and_then(number) {
                fields.insert(field.internal_name.clone(), value);
            }
        }
        let amounts = groups.iter().flat_map(|group| &group.fields);
        let amounts = amounts.filter(|field| field.kind != FieldKind::Other && !is_facegen_field(&field.name));
        let value = |field: &str| {
            let byte = row.value(field)?.to_i32().ok()?;
            Some((field.to_owned(), to_game_value(params, field, byte)))
        };
        let coefficients = |side| params.faces.coefficients(row, side, &Default::default());
        Self {
            name: name.to_owned(),
            game: game.to_owned(),
            param: doc.name.clone(),
            source_id: row.id(),
            saved: Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string(),
            geometry_basis: params.faces.facegen().controls().map_or(0, |controls| controls.geometry_basis_version),
            fields,
            values: amounts.flat_map(|field| field.names()).filter_map(value).collect(),
            shape: coefficients(Side::Shape),
            texture: coefficients(Side::Texture),
            ..Self::default()
        }
    }

    pub fn to_json(&self) -> Result<String> {
        json::to_string(self, Encoder::Default)
    }

    /// Fails with why it is no face that this version reads.
    pub fn from_json(data: &[u8], words: &Localization) -> Result<Self> {
        let not_a_face = || AppError::invalid(words.get("FACEGEN_Library_Not_Face_File"));
        // What the file doesn't say is taken as given, as in C#. Another kind of file can have other things under these names
        let value: serde_json::Value = json::from_str(&json::decode(data))?;
        let object = value.as_object().ok_or_else(not_a_face)?;
        if object.get("Format").is_some_and(|format| format.as_str() != Some(FORMAT)) {
            return Err(not_a_face());
        }
        if let Some(version) = object.get("Version").and_then(serde_json::Value::as_i64).filter(|v| *v > VERSION.into())
        {
            return Err(AppError::unsupported(words.format("FACEGEN_Library_Newer_Version", &[&version])));
        }
        Ok(serde_json::from_value(value)?)
    }

    pub fn load(path: &Path, words: &Localization) -> Result<Self> {
        Self::from_json(&fs::read(path)?, words)
    }

    /// Replaces a file that is there already.
    pub fn save(&self, path: &Path, words: &Localization) -> Result<()> {
        write_file(path, self.to_json()?.as_bytes()).map_err(|error| {
            let message = words.format("FACEGEN_Library_Save_Failed", &[&path.display().to_string()]);
            AppError { message, ..error.clone().with_details(error.message) }
        })
    }
}

/// Where faces are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "FaceLibrary")]
pub enum Library {
    /// For all projects and games: `Data/Faces` in the folder of the program's data.
    Shared,
    /// With the project: `.smithbox/Faces`.
    Project,
}

/// A file in a library: its face, or why it can't be read.
#[derive(Debug, Clone)]
pub struct LibraryFile {
    pub path: PathBuf,
    pub face: Result<FaceFile, String>,
}

impl Library {
    pub fn folder(self, project: &Project) -> Result<PathBuf> {
        Ok(match self {
            Self::Shared => AppData::root().join("Data").join("Faces"),
            Self::Project => {
                let descriptor = &project.parts.get::<ProjectModel>()?.descriptor;
                Path::new(&descriptor.project_path).join(".smithbox").join("Faces")
            }
        })
    }
}

impl LibraryFile {
    /// Reads a file, keeping why it can't be read.
    pub fn read(path: PathBuf, words: &Localization) -> Self {
        let face = FaceFile::load(&path, words).map_err(|error| error.message);
        Self { path, face }
    }

    /// The name of its face, or of the file if it can't be read.
    pub fn name(&self) -> String {
        match &self.face {
            Ok(face) => face.name.clone(),
            Err(_) => self.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        }
    }

    /// The files in a folder, by name. None if there is no folder yet.
    pub fn list(folder: &Path, words: &Localization) -> Result<Vec<Self>> {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
        let is_face = |path: &PathBuf| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            name.ends_with(EXTENSION) && path.is_file()
        };
        let mut paths: Vec<_> = paths.filter(is_face).collect();
        paths.sort();
        let mut files: Vec<_> = paths.into_iter().map(|path| Self::read(path, words)).collect();
        files.sort_by_cached_key(|file| file.name().to_uppercase());
        Ok(files)
    }
}

/// A path for a new face in a folder. A number is added when there is one with the name already.
pub fn new_path(folder: &Path, name: &str) -> PathBuf {
    let stem = match name.trim() {
        "" => "Face".to_owned(),
        name => to_file_name(name),
    };
    let path = folder.join(format!("{stem}{EXTENSION}"));
    let numbered = (2..).map(|number| folder.join(format!("{stem} ({number}){EXTENSION}")));
    std::iter::once(path).chain(numbered).find(|path| !path.exists()).expect("a folder doesn't have all numbers")
}

/// The path that the user picked, with the ending of a face.
pub fn with_extension(path: PathBuf) -> PathBuf {
    if path.to_string_lossy().to_ascii_lowercase().ends_with(EXTENSION) {
        return path;
    }
    let mut path = path.with_extension("").into_os_string();
    path.push(EXTENSION);
    path.into()
}
