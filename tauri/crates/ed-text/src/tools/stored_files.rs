//! The exports that are there to import (`TextStoredExportList.cs`), in the folder of the project and the one the user chose.

use std::path::{Path, PathBuf};

use sb_contract::{AppError, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::text_core::{
    export_file_name, export_folder, read_stored, stored_text_folder, write_stored, StoredFmgContainer,
};

pub(super) fn register(r: &mut Registry) {
    r.task("text/exports", |cx, (): ()| list(&cx));
    r.task("text/exports/rename", |cx, args: RenameExport| rename(&cx, args));
    r.task("text/exports/archive", |cx, args: OfExport| archive(&cx, &args.path));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StoredTexts {
    /// The whole path of the file.
    pub path: String,
    pub name: String,
    /// `item_dlc02`. Older exports don't say it.
    pub container: Option<String>,
    /// `English`
    pub language: Option<String>,
    pub files: usize,
    pub entries: usize,
    /// When it was written: `2026-12-24 18:00`
    pub date: String,
    pub folder: String,
    /// Whether that is the folder of the project.
    pub in_project: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfTextExport")]
pub struct OfExport {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RenameTextExport")]
pub struct RenameExport {
    pub path: String,
    pub name: String,
}

/// That of the project first.
fn folders(cx: &TaskContext) -> Result<Vec<PathBuf>> {
    cx.read(|project| {
        let descriptor = &project.parts.get::<ProjectModel>()?.descriptor;
        let settings = project.shared.get::<Settings>();
        let mut folders = vec![stored_text_folder(descriptor)];
        let chosen = export_folder(descriptor, &settings.text_editor);
        if chosen.is_absolute() && !is_same(&chosen, &folders[0]) {
            folders.push(chosen);
        }
        Ok(folders)
    })
}

fn is_same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn is_json(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
}

/// Of a file, with a name also when it has none in it. `None` for JSON of another kind.
pub(super) fn read_file(path: &Path) -> Result<Option<StoredFmgContainer>> {
    let mut stored = read_stored(&std::fs::read(path)?)?;
    if stored.name.as_deref().unwrap_or_default().is_empty() {
        stored.name = path.file_stem().map(|name| name.to_string_lossy().into_owned());
    }
    Ok(stored.fmg_wrappers.is_some().then_some(stored))
}

/// The newest first. A file that can't be read is left out, with a line in the log.
fn list(cx: &TaskContext) -> Result<Vec<StoredTexts>> {
    let words = cx.shared().get::<Localization>();
    let mut found = Vec::new();
    for (at, folder) in folders(cx)?.iter().enumerate() {
        // It is made with the first export
        let Ok(files) = std::fs::read_dir(folder) else { continue };
        for path in files.filter_map(|file| Some(file.ok()?.path())).filter(|path| is_json(path) && path.is_file()) {
            cx.check()?;
            let shown = path.to_string_lossy().into_owned();
            let stored = match read_file(&path) {
                Ok(Some(stored)) => stored,
                Ok(None) => continue,
                Err(error) => {
                    tracing::warn!("{} {error}", words.format("TEXT_Importer_Stored_File_Skipped", &[&shown]));
                    continue;
                }
            };
            let time = path.metadata().and_then(|file| file.modified()).ok();
            let fmgs = stored.fmg_wrappers.unwrap_or_default();
            let entries = fmgs.iter().filter_map(|fmg| Some(fmg.fmg.as_ref()?.entries.as_ref()?.len())).sum();
            let texts = StoredTexts {
                path: shown,
                name: stored.name.unwrap_or_default(),
                container: stored.source_container.filter(|name| !name.is_empty()),
                language: stored.source_category.filter(|name| !name.is_empty()),
                files: fmgs.len(),
                entries,
                date: time.map(date).unwrap_or_default(),
                folder: folder.to_string_lossy().into_owned(),
                in_project: at == 0,
            };
            found.push((time, texts));
        }
    }
    found.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.path.cmp(&y.path)));
    Ok(found.into_iter().map(|(_, texts)| texts).collect())
}

fn date(time: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(time).format("%Y-%m-%d %H:%M").to_string()
}

/// Only what the list has can be renamed or moved.
fn listed(cx: &TaskContext, path: &str) -> Result<PathBuf> {
    let path = PathBuf::from(path);
    let is_listed =
        path.parent().is_some_and(|parent| folders(cx).is_ok_and(|all| all.iter().any(|one| one == parent)));
    match is_listed && is_json(&path) && path.is_file() {
        true => Ok(path),
        false => Err(AppError::not_found(cx.shared().get::<Localization>().get("TEXT_DataTransfer_Export_Gone"))),
    }
}

/// Gives the new path. The name in the file changes with it, as the lists show that one.
fn rename(cx: &TaskContext, args: RenameExport) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    let old = listed(cx, &args.path)?;
    let name = args.name.trim();
    if name.is_empty() {
        return Err(AppError::invalid(words.get("TEXT_DataTransfer_Rename_Empty")));
    }
    if export_file_name(name) != name {
        return Err(AppError::invalid(words.get("TEXT_DataTransfer_Rename_Invalid")));
    }
    let new = old.with_file_name(format!("{name}.json"));
    if new == old {
        return Ok(args.path);
    }
    // Another case is the same file on Windows
    if new.exists() && !is_same(&new, &old) {
        return Err(AppError::refused(words.format("TEXT_DataTransfer_Rename_Exists", &[&name])));
    }
    let failed = |error: AppError| AppError {
        message: format!("{} {}", words.format("TEXT_DataTransfer_Log_Rename_Failed", &[&args.path]), error.message),
        ..error
    };
    // Before anything is moved, so that a file that can't be read stays as it is
    let mut stored = read_stored(&std::fs::read(&old).map_err(|error| failed(error.into()))?).map_err(failed)?;
    stored.name = Some(name.to_owned());
    let text = write_stored(&stored)?;
    std::fs::rename(&old, &new).map_err(|error| failed(error.into()))?;
    std::fs::write(&new, text).map_err(|error| failed(error.into()))?;
    tracing::info!("{}", words.format("TEXT_DataTransfer_Log_Renamed", &[&file_name(&old), &file_name(&new)]));
    Ok(new.to_string_lossy().into_owned())
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Moves it into the folder `Archive` beside it, where the list doesn't look. Nothing there is replaced.
fn archive(cx: &TaskContext, path: &str) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let file = listed(cx, path)?;
    let folder = file.with_file_name("Archive");
    let mut target = folder.join(file_name(&file));
    if target.exists() {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let time = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let names = std::iter::once(String::new()).chain((2..).map(|number| format!("-{number}")));
        let free = names.map(|end| folder.join(format!("{stem}-{time}{end}.json"))).find(|path| !path.exists());
        target = free.expect("there are enough numbers");
    }
    std::fs::create_dir_all(&folder).and_then(|()| std::fs::rename(&file, &target)).map_err(|error| {
        let message = words.format("TEXT_DataTransfer_Log_Archive_Failed", &[&path]);
        AppError { message: format!("{message} {error}"), ..AppError::from(error) }
    })?;
    let folder = folder.to_string_lossy().into_owned();
    tracing::info!("{}", words.format("TEXT_DataTransfer_Log_Archived", &[&file_name(&file), &folder]));
    Ok(())
}
