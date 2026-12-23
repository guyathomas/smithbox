//! Ready-made event patterns (`Data/EmevdTemplateLibrary.cs`, and their files in `Framework/EmevdTemplates.cs`): those that come
//! with the program, and the project's own in `.smithbox/Project/EMEVD/Templates/<GAME>/<name>.json`. Making one from an event and
//! building lines from one is up to the package `script-emevd-code-tools`.

use std::fs;

use sb_contract::{AppError, Result};
use sb_project::vfs::{ProjectFiles, Text, VfsPath, WriteOptions};
use sb_scripts::emevd::{ArgRole, ArgType};
use sb_settings::settings::json;
use sb_settings::Assets;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Lines with their parameters, and the values that the user fills in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct EmevdTemplate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The event of the game that it was taken from: `m10_00_00_00 10002800`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// How many events of the game are like it.
    pub copies: i32,
    pub rest_behavior: i32,
    pub lines: Vec<TemplateLine>,
    pub parameters: Vec<TemplateParam>,
    pub fields: Vec<TemplateField>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TemplateLine {
    pub bank: i32,
    #[serde(rename = "ID")]
    pub id: i32,
    /// The bytes in hex.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TemplateParam {
    pub line: i32,
    pub target: i64,
    pub source: i64,
    pub size: i32,
    #[serde(rename = "UnkID")]
    pub unk_id: i32,
}

/// A value to fill in, which goes into one or more arguments.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TemplateField {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub role: ArgRole,
    /// What the role refers to, as in the layouts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_type: Option<String>,
    /// The value that the source has.
    pub default: f64,
    pub uses: Vec<TemplateUse>,
}

impl TemplateField {
    /// Its arguments are all floats, or all integers.
    pub fn is_float(&self) -> bool {
        self.uses.first().is_some_and(|first| first.arg_type == ArgType::F32)
    }
}

/// An argument that a field is written into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TemplateUse {
    pub line: i32,
    pub offset: i32,
    #[serde(rename = "Type", with = "type_name")]
    pub arg_type: ArgType,
}

impl Default for TemplateUse {
    fn default() -> Self {
        Self { line: 0, offset: 0, arg_type: ArgType::U8 }
    }
}

/// `U8`, as C# writes the names of its enum.
mod type_name {
    use sb_scripts::emevd::ArgType;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &ArgType, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.name().to_ascii_uppercase())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ArgType, D::Error> {
        let name = String::deserialize(deserializer)?;
        let found = ArgType::from_name(&name.to_ascii_lowercase());
        found.ok_or_else(|| serde::de::Error::custom(format!("there is no type of argument \"{name}\"")))
    }
}

/// A file of the program.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct TemplateSet {
    templates: Vec<EmevdTemplate>,
}

/// The templates that the user can pick from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Templates {
    /// With their files, by name.
    pub project: Vec<(VfsPath, EmevdTemplate)>,
    /// Those that come with the program.
    pub shipped: Vec<EmevdTemplate>,
}

fn parse<T: DeserializeOwned>(data: &[u8]) -> Result<Option<T>> {
    json::from_str(&json::decode(data))
}

fn folder(game: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("/.smithbox/Project/EMEVD/Templates/{game}"))
}

/// Reads the templates of a game, outside of a lock. What can't be read is in the log.
pub fn load_templates(files: &ProjectFiles, game: &str, text: &Text) -> Templates {
    let failed = |path: &str, error: &AppError| {
        tracing::error!("{} {error}", text("EMEVD_Templates_Failed_Load", &[path]));
    };
    let path = Assets::path(&format!("EMEVD/Templates/{game}.json"));
    let shipped = match fs::read(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        data => data.map_err(AppError::from).and_then(|data| parse::<TemplateSet>(&data)),
    };
    let shipped = shipped.unwrap_or_else(|error| {
        failed(&path.display().to_string(), &error);
        None
    });

    let mut project = Vec::new();
    let listed = folder(game).and_then(|folder| Ok((files.project().list(&folder)?, folder)));
    let (listed, folder) = match listed {
        Ok(listed) => listed,
        Err(error) => {
            failed(game, &error);
            return Templates { project, shipped: shipped.unwrap_or_default().templates };
        }
    };
    let mut paths: Vec<_> = listed
        .into_iter()
        .filter(|entry| !entry.is_folder)
        .filter_map(|entry| folder.join(&entry.name).ok())
        .filter(|path| path.has_extension(".json"))
        .collect();
    paths.sort_by_cached_key(|path| path.file_name().to_uppercase().encode_utf16().collect::<Vec<_>>());
    for path in paths {
        match files.project().read(&path).and_then(|data| parse(&data)) {
            Ok(Some(template)) => project.push((path, template)),
            Ok(None) => {}
            Err(error) => failed(path.as_str(), &error),
        }
    }
    Templates { project, shipped: shipped.unwrap_or_default().templates }
}

/// The name of a template's file, without the extension: what Windows doesn't allow there becomes `_`. `None` when nothing is left.
pub fn template_file_name(name: &str) -> Option<String> {
    let is_invalid = |c: char| c < ' ' || r#""<>|:*?\/"#.contains(c);
    let clean: String = name.trim().chars().map(|c| if is_invalid(c) { '_' } else { c }).collect();
    (!clean.is_empty()).then_some(clean)
}

/// Where a project template with this name is or would be.
pub fn template_path(game: &str, name: &str) -> Result<VfsPath> {
    let name = template_file_name(name).ok_or_else(|| AppError::invalid("The template has no name"))?;
    folder(game)?.join(&format!("{name}.json"))
}

/// Saves a template in the project, over one of the same name.
pub fn save_template(files: &ProjectFiles, game: &str, template: &EmevdTemplate, text: &Text) -> Result<VfsPath> {
    let name = template.name.as_deref().unwrap_or_default();
    let write = || {
        let path = template_path(game, name)?;
        let json = json::to_string(template, json::Encoder::Default)?;
        files.write(&path, json.as_bytes(), &WriteOptions::NO_COPIES)?;
        Ok(path)
    };
    let path = write().map_err(|error: AppError| explained(text("EMEVD_Templates_Failed_Save", &[name]), error))?;
    tracing::info!("{}", text("EMEVD_Templates_Saved", &[name, path.as_str()]));
    Ok(path)
}

/// Takes a template out of the project. Its file isn't deleted, but moved to the project's backups (C#: to `.archive` beside it).
/// False when there was none.
pub fn archive_template(files: &ProjectFiles, path: &VfsPath, name: &str, text: &Text) -> Result<bool> {
    let moved = files.remove(path);
    let moved = moved.map_err(|error| explained(text("EMEVD_Templates_Failed_Archive", &[name]), error))?;
    if let Some(moved) = &moved {
        tracing::info!("{}", text("EMEVD_Templates_Archived", &[name, &moved.display().to_string()]));
    }
    Ok(moved.is_some())
}

/// A message for the user, with the reason as its details.
fn explained(message: String, error: AppError) -> AppError {
    tracing::error!("{message} {error}");
    let reason = error.message.clone();
    AppError { message, ..error.with_details(reason) }
}
