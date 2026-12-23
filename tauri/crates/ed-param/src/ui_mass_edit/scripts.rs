//! The scripts to load into the input, called templates (`MassEditToolMenu.cs`, `MassEditTemplate.cs`): those that come with the
//! program, for all games and for this one, and those of the project.

use std::borrow::Cow;
use std::path::Path;

use sb_contract::{AppError, InFile, Registry, Result, TaskContext};
use sb_io::encoding::decode_utf16;
use sb_project::project_model::names::{culture_order, is_safe_file_name};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{Assets, Localization};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::mass_edit_engine::Template;

pub fn register(r: &mut Registry) {
    r.task("param/scripts/list", |cx, (): ()| list(&cx));
    r.task("param/scripts/save", |cx, args| save(&cx, &args));
    r.task("param/scripts/folder", |cx, (): ()| folder(&cx));
}

/// Of the project's own scripts.
const FOLDER: &str = ".smithbox/Assets/Scripts";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Script {
    /// As in the list. Those of the project have a `Project: ` before it.
    pub name: String,
    /// The name of its file, without the extension.
    pub file: String,
    /// Ready to run.
    pub text: String,
}

fn list(cx: &TaskContext) -> Result<Vec<Script>> {
    let (files, game) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        Ok((project.parts.get::<ProjectFiles>()?.clone(), model.descriptor.project_type))
    })?;
    let mut scripts = Vec::new();
    for folder in ["Common", game.folder()] {
        let folder = Assets::path("Scripts").join(folder);
        let found = files_in(&folder).unwrap_or_else(|error| {
            // Most games have none
            if error.kind() != std::io::ErrorKind::NotFound {
                failed(cx, "PARAM_MassEdit_Log_Missing_Template_Dir", &folder.display().to_string(), &error);
            }
            Vec::new()
        });
        let read = |name: &String| std::fs::read(folder.join(name)).map_err(AppError::from);
        add(cx, &mut scripts, found, "", read);
    }
    let own = files.project().list(&VfsPath::new(FOLDER)?)?.into_iter().filter(|entry| !entry.is_folder);
    let read = |name: &String| Ok(files.project().read(&VfsPath::new(&format!("{FOLDER}/{name}"))?)?.to_vec());
    add(cx, &mut scripts, own.map(|entry| entry.name).collect(), "Project: ", read);
    Ok(scripts)
}

fn files_in(folder: &Path) -> std::io::Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.extend(entry.file_name().into_string());
        }
    }
    Ok(files)
}

fn add(
    cx: &TaskContext,
    scripts: &mut Vec<Script>,
    mut files: Vec<String>,
    prefix: &str,
    read: impl Fn(&String) -> Result<Vec<u8>>,
) {
    files.sort_by(|a, b| culture_order(a, b));
    for file in files {
        let stem = file.rsplit_once('.').map_or(file.as_str(), |(stem, _)| stem);
        match read(&file) {
            Ok(data) => {
                let template = Template::parse(format!("{prefix}{stem}"), &decoded(&data));
                scripts.push(Script { text: template.script(), name: template.name, file: stem.to_owned() });
            }
            Err(error) => failed(cx, "PARAM_MassEdit_Log_Failed_Template_Load", stem, &error),
        }
    }
}

/// By the mark at its start, as `File.ReadAllLines` does. [`Template::parse`] leaves out the one of UTF-8.
fn decoded(data: &[u8]) -> Cow<'_, str> {
    match data {
        [0xff, 0xfe, text @ ..] => decode_utf16(text, false).into(),
        [0xfe, 0xff, text @ ..] => decode_utf16(text, true).into(),
        _ => String::from_utf8_lossy(data),
    }
}

fn failed(cx: &TaskContext, key: &str, name: &str, error: &dyn std::error::Error) {
    tracing::error!("{}: {error}", cx.shared().get::<Localization>().format(key, &[&name]));
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SaveScript {
    /// Of a new file, without the extension.
    pub name: String,
    pub text: String,
}

/// Never replaces a script. The answer is where it is now.
fn save(cx: &TaskContext, args: &SaveScript) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    let SaveScript { name, text } = args;
    if name.is_empty() {
        return Err(AppError::invalid(words.get("PARAM_MassEdit_Log_Template_Name_Empty")));
    }
    if !is_safe_file_name(name) {
        return Err(AppError::invalid(words.format("EDITOR_Invalid_File_Name", &[name])));
    }
    let path = VfsPath::new(&format!("{FOLDER}/{name}.txt"))?;
    let files = cx.read(|project| Ok(project.parts.get::<ProjectFiles>()?.clone()))?;
    if files.project().exists(&path) {
        return Err(AppError::invalid(words.format("PARAM_MassEdit_Log_Template_Name_Exists", &[name])));
    }
    let place = files.root().join(path.relative()).display().to_string();
    files.write(&path, text.as_bytes(), &WriteOptions::NO_COPIES).map_err(|mut error| {
        let message = words.format("PARAM_MassEdit_Log_Failed_Save_Template", &[name, &place]);
        error.message = format!("{message} {}", error.message);
        error
    })?;
    tracing::info!("{}", words.format("PARAM_MassEdit_Log_Saved_Template", &[name, &place]));
    Ok(place)
}

/// Where the scripts of the project are, to show it to the user. It is made when there is none yet.
fn folder(cx: &TaskContext) -> Result<String> {
    let files = cx.read(|project| Ok(project.parts.get::<ProjectFiles>()?.clone()))?;
    let folder = files.root().join(FOLDER);
    std::fs::create_dir_all(&folder).in_file(&folder)?;
    Ok(folder.display().to_string())
}
