//! The scripts to load into the input, called templates (`MassEditToolMenu.cs`, `MassEditTemplate.cs`): those that come with the
//! program, for all games and for this one, and those of the project.

use std::fmt::Write;
use std::path::Path;

use sb_contract::{AppError, InFile, Registry, Result, TaskContext};
use sb_project::project_model::names::{culture_order, is_safe_file_name};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{Assets, Localization};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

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
        match read(&file).and_then(|data| ready(&text_of(&data))) {
            Ok(text) => scripts.push(Script { name: format!("{prefix}{stem}"), file: stem.to_owned(), text }),
            Err(error) => failed(cx, "PARAM_MassEdit_Log_Failed_Template_Load", stem, &error),
        }
    }
}

fn failed(cx: &TaskContext, key: &str, name: &str, error: &dyn std::error::Error) {
    tracing::error!("{}: {error}", cx.shared().get::<Localization>().format(key, &[&name]));
}

fn text_of(data: &[u8]) -> String {
    String::from_utf8_lossy(data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data)).into_owned()
}

/// What a script begins with is for people: a comment, then the variables to fill in. When there is a comment, what an
/// earlier script left is cleared first (`GenerateMassedit`).
fn ready(text: &str) -> Result<String> {
    let mut comment = Vec::new();
    let mut variables = String::new();
    let mut lines = text.lines().peekable();
    let mut has_variables = false;
    while let Some(line) = lines.peek() {
        if line.starts_with("##") && !has_variables {
            comment.push(*line);
        } else if let Some(variable) = line.strip_prefix("newvar ") {
            let (name, value) = variable
                .split_once(':')
                .ok_or_else(|| AppError::invalid(format!("\"{line}\" gives the variable no value")))?;
            let _ = write!(variables, "{}newvar {name}:{};", if has_variables { "\n" } else { "" }, end(value));
            has_variables = true;
        } else {
            break;
        }
        lines.next();
    }
    let clear = if comment.is_empty() { "" } else { "\nclear;\nclearvars;\n" };
    Ok(format!("{}{clear}{variables}\n{}", comment.join("\n"), lines.collect::<Vec<_>>().join("\n")))
}

/// Without one `;` at the end.
fn end(value: &str) -> &str {
    value.strip_suffix(';').unwrap_or(value)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_made_ready() {
        assert_eq!(ready("param .*: id .*: Name: = ;").unwrap(), "\nparam .*: id .*: Name: = ;");
        assert_eq!(
            ready("##Fill in\r\n##both\r\nnewvar a:1;\r\nnewvar b:x:y\r\n##work\r\nparam $a: id $b: ID: = 1;\r\n")
                .unwrap(),
            "##Fill in\n##both\nclear;\nclearvars;\nnewvar a:1;\nnewvar b:x:y;\n##work\nparam $a: id $b: ID: = 1;"
        );
        assert_eq!(ready("newvar a:1;;").unwrap(), "newvar a:1;;\n");
        assert!(ready("newvar a;").is_err());
    }
}
