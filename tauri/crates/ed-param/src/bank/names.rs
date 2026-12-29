//! Row names kept beside the params, for games whose files are saved without them (`RowNameHelper.cs`, "strip" and
//! "restore"): `.smithbox/Project/Stripped Row Names/<param>.json`.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, ProjectType, Result};
use sb_edit::SaveFiles;
use sb_params::Param;
use sb_project::vfs::{FileSystem, Text, VfsPath, Warning, WriteOptions};
use sb_settings::settings::json::{self, Encoder};
use sb_settings::Settings;

use super::files::has_extension;
use super::{Bank, ParamDoc};
use crate::assets::{read_json, OldRowNames, RowNameEntry, RowNames};

const FOLDER: &str = ".smithbox/Project/Stripped Row Names";
/// From before there was a file for each param.
const OLD_FILE: &str = ".smithbox/Project/Stripped Row Names.json";

/// Whether params are saved without the names of their rows.
pub(super) fn are_stripped(game: ProjectType, settings: &Settings) -> bool {
    let settings = &settings.param_editor;
    match game {
        ProjectType::DES => settings.ParamEditor_Row_Name_Strip_DES,
        ProjectType::DS1 | ProjectType::DS1R => settings.ParamEditor_Row_Name_Strip_DS1,
        ProjectType::DS2 | ProjectType::DS2S => settings.ParamEditor_Row_Name_Strip_DS2,
        ProjectType::DS3 => settings.ParamEditor_Row_Name_Strip_DS3,
        ProjectType::BB => settings.ParamEditor_Row_Name_Strip_BB,
        ProjectType::SDT => settings.ParamEditor_Row_Name_Strip_SDT,
        ProjectType::ER => settings.ParamEditor_Row_Name_Strip_ER,
        ProjectType::AC6 => settings.ParamEditor_Row_Name_Strip_AC6,
        ProjectType::NR => settings.ParamEditor_Row_Name_Strip_NR,
        // As in C#, where the setting has no effect
        ProjectType::DB | ProjectType::DB_NT | ProjectType::Undefined => false,
    }
}

/// Whether the names are put back when the params are loaded.
pub(super) fn are_restored(game: ProjectType, settings: &Settings) -> bool {
    let settings = &settings.param_editor;
    match game {
        ProjectType::DES => settings.ParamEditor_Stripped_Row_Name_Load_DES,
        ProjectType::DS1 | ProjectType::DS1R => settings.ParamEditor_Stripped_Row_Name_Load_DS1,
        ProjectType::DS2 | ProjectType::DS2S => settings.ParamEditor_Stripped_Row_Name_Load_DS2,
        ProjectType::DS3 => settings.ParamEditor_Stripped_Row_Name_Load_DS3,
        ProjectType::BB => settings.ParamEditor_Stripped_Row_Name_Load_BB,
        ProjectType::SDT => settings.ParamEditor_Stripped_Row_Name_Load_SDT,
        ProjectType::ER => settings.ParamEditor_Stripped_Row_Name_Load_ER,
        ProjectType::AC6 => settings.ParamEditor_Stripped_Row_Name_Load_AC6,
        ProjectType::NR => settings.ParamEditor_Stripped_Row_Name_Load_NR,
        ProjectType::DB | ProjectType::DB_NT => settings.ParamEditor_Stripped_Row_Name_Load_DB,
        ProjectType::Undefined => false,
    }
}

/// The names of rows, by ID and which of the rows with that ID it is.
type Names = HashMap<i32, Vec<String>>;

fn by_id(names: RowNames) -> Names {
    let mut map = Names::with_capacity(names.entries.len());
    for entry in names.entries {
        map.entry(entry.id).or_insert(entry.entries);
    }
    map
}

/// Names the rows that have no name. C# also replaces names that are in the file, with older ones after the user switched
/// the stripping off.
fn fill(doc: &mut ParamDoc, names: &Names) {
    let mut found = Vec::new();
    for (index, row) in doc.param().rows().iter().enumerate() {
        if row.name.as_deref().unwrap_or_default().is_empty() {
            let name = names.get(&row.id).and_then(|names| names.get(doc.occurrence(index)));
            found.extend(name.filter(|name| !name.is_empty()).map(|name| (index, name.clone())));
        }
    }
    if found.is_empty() {
        return;
    }
    let param = doc.param_mut();
    for (index, name) in found {
        if let Some(row) = param.row_mut(index) {
            row.name = Some(name);
        }
    }
}

/// Puts the names back into params that were just read. `project` is only the project's own files.
pub(super) fn restore(bank: &mut Bank, project: &dyn FileSystem, text: &Text) -> Vec<Warning> {
    let mut warnings = Vec::new();
    let mut failed = |path: &str, error| {
        let message = text("PARAM_RowNames_Failed_Stripped_Row_Names_Load", &[path]);
        warnings.push(Warning { message, error: Some(error) });
    };
    let mut by_param: HashMap<String, Names> = HashMap::new();
    match VfsPath::new(FOLDER).and_then(|folder| Ok((project.list(&folder)?, folder))) {
        Ok((files, folder)) if !files.is_empty() => {
            for file in files.iter().filter(|file| !file.is_folder && has_extension(&file.name, ".json")) {
                let names = folder.join(&file.name).and_then(|path| read_json::<RowNames>(&project.read(&path)?));
                match names {
                    Ok(names) => drop(by_param.entry(names.name.clone()).or_insert_with(|| by_id(names))),
                    Err(error) => failed(&format!("{FOLDER}/{}", file.name), error),
                }
            }
        }
        Ok(_) => {
            let old = VfsPath::new(OLD_FILE).and_then(|path| match project.try_read(&path)? {
                Some(data) => read_json::<OldRowNames>(&data).map(Some),
                None => Ok(None),
            });
            match old {
                Ok(old) => {
                    for param in old.into_iter().flat_map(|old| old.params) {
                        let mut names = Names::new();
                        for entry in param.entries {
                            names.entry(entry.id).or_default().push(entry.name);
                        }
                        by_param.entry(param.name).or_insert(names);
                    }
                }
                Err(error) => failed(OLD_FILE, error),
            }
        }
        Err(error) => failed(FOLDER, error),
    }
    for doc in bank.docs.values_mut() {
        if let Some(names) = by_param.get(&doc.name) {
            fill(doc, names);
        }
    }
    warnings
}

/// The file of a param, and the copy that is made of one that can't be read.
pub(super) fn paths(param: &str) -> Result<[VfsPath; 2]> {
    let path = VfsPath::new(&format!("{FOLDER}/{param}.json"))?;
    let copy = path.with_suffix(".bak")?;
    Ok([path, copy])
}

/// Writes the names of params that are about to be saved without them.
///
/// `are_complete`: that the names were restored when the params were loaded, so that a row without a name has none.
/// Otherwise the file may know the name, and keeps it. The names of rows that aren't there any more stay too, unlike in C#:
/// the params are written after this, and when that fails and the user gives up, the rows are still in them.
pub(super) fn write(files: &SaveFiles, params: &[(String, Arc<Param>)], are_complete: bool) -> Result<()> {
    let project = files.files().project();
    for (name, param) in params {
        let [path, copy] = paths(name)?;
        let review = files.files().review_save(&path)?;
        let old = project.try_read(&path)?;
        let mut old_ids = Vec::new();
        let mut known = match old.as_deref().map(read_json::<RowNames>) {
            Some(Ok(names)) => {
                old_ids = names.entries.iter().map(|entry| entry.id).collect();
                by_id(names)
            }
            Some(Err(_)) => {
                let data = old.as_deref().unwrap_or_default();
                let backup = files.files().review_save(&copy)?;
                if !data.is_empty() && !project.exists(&copy) {
                    files.files().write_reviewed(backup, &[(&copy, data)], &WriteOptions::NO_COPIES)?;
                }
                Names::new()
            }
            None => Names::new(),
        };
        let mut entries: Vec<RowNameEntry> = Vec::new();
        let mut places: HashMap<i32, usize> = HashMap::with_capacity(param.rows().len());
        for row in param.rows() {
            let place = *places.entry(row.id).or_insert(entries.len());
            if place == entries.len() {
                entries.push(RowNameEntry { id: row.id, entries: Vec::new() });
            }
            let names = &mut entries[place].entries;
            let mut name = row.name.clone().unwrap_or_default();
            if name.is_empty() && !are_complete {
                name = known.get(&row.id).and_then(|known| known.get(names.len())).cloned().unwrap_or_default();
            }
            names.push(name);
        }
        for id in old_ids.into_iter().filter(|id| !places.contains_key(id)) {
            let names = known.remove(&id).filter(|names| names.iter().any(|name| !name.is_empty()));
            entries.extend(names.map(|names| RowNameEntry { id, entries: names }));
        }
        let text = json::to_string(&RowNames { name: name.clone(), entries }, Encoder::Relaxed)?;
        if old.as_deref() != Some(text.as_bytes()) {
            files
                .files()
                .write_reviewed(review, &[(&path, text.as_bytes())], &WriteOptions::NO_COPIES)
                .map_err(|error| AppError { message: format!("{path}: {}", error.message), ..error })?;
        }
    }
    Ok(())
}
