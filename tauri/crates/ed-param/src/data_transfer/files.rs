//! Files that the user picked. They are outside of the project, so its file system has nothing to do with them.

use std::fs;
use std::path::{Path, PathBuf};

use sb_contract::{AppError, ErrorCode, InFile, Result};
use sb_project::project_model::names::is_safe_file_name;
use sb_settings::{json, write_file, Localization};

/// UTF-8, or UTF-16 with a mark for it as spreadsheets write it. Anything else would lose letters.
pub(super) fn read_text(path: &Path, words: &Localization) -> Result<String> {
    let name = path.display().to_string();
    let bytes = fs::read(path).in_file(path).map_err(|error| {
        let message = words.format("PARAM_DataTransfer_Read_File_FAIL", &[&name, &error.message]);
        AppError { message, ..error }
    })?;
    if let [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] = bytes[..] {
        return Ok(json::decode(&bytes).into_owned());
    }
    let mut text = String::from_utf8(bytes).map_err(|error| {
        AppError::invalid(words.format("PARAM_DataTransfer_Not_Text", &[&name])).with_details(error.to_string())
    })?;
    // UTF-8 can have such a mark too
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Ok(text)
}

pub(super) fn write_text(path: &Path, text: &str, words: &Localization) -> Result<()> {
    write_file(path, text.as_bytes()).map_err(|error| {
        let path = path.display().to_string();
        let message = words.format("PARAM_DataTransfer_Write_FAIL", &[&path, &error.message]);
        AppError { message, ..error }
    })
}

/// The files in a folder with this extension, in the order of their names.
pub(super) fn files_in(folder: &Path, extension: &str, words: &Localization) -> Result<Vec<PathBuf>> {
    let missing = |_| AppError::new(ErrorCode::Io, words.get("PARAM_DataTransfer_Invalid_Import_Directory"));
    let entries = fs::read_dir(folder).map_err(missing).in_file(folder)?;
    let has_extension = |path: &PathBuf| path.extension().is_some_and(|other| other.eq_ignore_ascii_case(extension));
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.in_file(folder)?.path();
        if has_extension(&path) && path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// The folder for an export, which the user has to have picked.
pub(super) fn export_folder(folder: &str, words: &Localization) -> Result<PathBuf> {
    let key = match folder.trim() {
        "" => "PARAM_DataTransfer_Log_No_Export_Directory",
        folder if Path::new(folder).is_dir() => return Ok(folder.into()),
        _ => "PARAM_DataTransfer_Log_Invalid_Export_Directory",
    };
    Err(AppError::invalid(words.get(key)).with_details(folder))
}

/// Where to export a param to. Without a name the file is called like the param.
pub(super) fn csv_file(folder: &Path, name: Option<&str>, param: &str, words: &Localization) -> Result<PathBuf> {
    let name = name.map(str::trim).filter(|name| !name.is_empty()).unwrap_or(param);
    let has_extension = Path::new(name).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("csv"));
    let name = if has_extension { name.to_owned() } else { format!("{name}.csv") };
    match is_safe_file_name(&name) {
        true => Ok(folder.join(name)),
        false => Err(AppError::invalid(words.format("PARAM_DataTransfer_Invalid_File_Name", &[&name]))),
    }
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The name of the param that a file is for.
pub(super) fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
