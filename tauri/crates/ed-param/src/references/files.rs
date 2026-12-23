//! Values that name a file of the game (`ExternalReferenceHelper`). It is looked for in a game whose archives were unpacked
//! into folders.

use std::path::{Path, PathBuf};

use sb_contract::services::Platform;
use sb_contract::{AppError, Decoration, Project, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::json;
use ts_rs::TS;

use super::decorate::Field;
use super::resolve::Rows;
use crate::assets::ExtRef;
use crate::bank::ParamBanks;
use crate::edit_core::{field_value, ParamField};

/// For each file one entry for that of the project and one for that of the game, as far as they are there.
pub fn entries(of: &Field) -> Vec<Decoration> {
    let mut entries = Vec::new();
    let Some(row) = of.row.uid().filter(|_| !of.field.ext_refs.is_empty()) else { return entries };
    let Ok(model) = of.project.parts.get::<ProjectModel>() else { return entries };
    for (index, file) in of.field.ext_refs.iter().enumerate() {
        let paths = paths(file, &of.value.to_string());
        for is_modded in [true, false] {
            let is_there = paths.first().is_some_and(|path| join(&folder(model, is_modded), path).exists());
            if !is_there {
                continue;
            }
            // As in C#, which has no translation of this
            let name = format!("{} {}", if is_modded { "modded" } else { "vanilla" }, file.name);
            entries.push(Decoration::Action {
                label: of.words.format("PARAM_FieldDecorator_ExtRef_Go_To_File_Action", &[&name]),
                tip: None,
                command: "param/references/reveal".to_owned(),
                args: json!({ "row": row, "field": of.name, "file": index, "isModded": is_modded }),
            });
        }
    }
    entries
}

/// C# looks for the files of the project in the folder of the game too.
fn folder(model: &ProjectModel, is_modded: bool) -> PathBuf {
    match is_modded {
        true => PathBuf::from(&model.descriptor.project_path),
        false => PathBuf::from(&model.descriptor.data_path),
    }
}

fn join(folder: &Path, path: &str) -> PathBuf {
    path.split('\\').fold(folder.to_owned(), |folder, part| folder.join(part))
}

/// The file and then what is in it, each inside the one before, with the value put in.
fn paths(file: &ExtRef, value: &str) -> Vec<String> {
    file.paths.iter().map(|path| put(path, value)).collect()
}

/// `string.Format` for the formats of the metadata: `{0}`, `{0:D9}` and `{0:000'_'000}`.
fn put(path: &str, value: &str) -> String {
    let Some((start, rest)) = path.split_once("{0") else { return path.to_owned() };
    let Some((format, end)) = rest.split_once('}') else { return path.to_owned() };
    let (sign, digits) = value.strip_prefix('-').map_or(("", value), |digits| ("-", digits));
    let text = match format.strip_prefix(':') {
        None => value.to_owned(),
        Some(format) => match format.strip_prefix('D').and_then(|length| length.parse().ok()) {
            Some(length) => format!("{sign}{digits:0>length$}"),
            None => format!("{sign}{}", custom(format, digits)),
        },
    };
    format!("{start}{text}{}", put(end, value))
}

/// `000'_'000`: a digit for each 0, from the right, and what is in quotes as it is. More digits than that come first.
fn custom(format: &str, digits: &str) -> String {
    let mut left: Vec<_> = digits.chars().collect();
    let mut parts = Vec::new();
    let mut is_quoted = false;
    for c in format.chars().rev() {
        match c {
            '\'' => is_quoted = !is_quoted,
            '0' if !is_quoted => parts.push(left.pop().unwrap_or('0')),
            c => parts.push(c),
        }
    }
    left.into_iter().chain(parts.into_iter().rev()).collect()
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileOfField {
    pub row: u32,
    pub field: String,
    /// Which of those that the metadata has for the field.
    pub file: u32,
    pub is_modded: bool,
}

/// Shows the file in the file manager. If it was unpacked too, that is the innermost one there is.
pub fn reveal(cx: &TaskContext, args: FileOfField) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let (folder, parts) = cx.read(|project| place(project, &words, &args))?;
    let mut path = folder.clone();
    for part in parts {
        // `sfx\a.ffxbnd.dcx` was unpacked into `sfx\a-ffxbnd-dcx`
        let unpacked = join(&path, &part.replace('.', "-"));
        if unpacked.is_dir() {
            path = unpacked;
            continue;
        }
        let packed = join(&path, &part);
        if packed.is_file() {
            path = packed;
        }
        break;
    }
    let shown = path.display().to_string();
    let platform = cx.shared().service::<dyn Platform>();
    let platform = platform.ok_or_else(|| AppError::unsupported("There is no file manager"))?;
    match () {
        () if path == folder => {
            Err(AppError::not_found(words.format("PARAM_FieldDecorator_ExtRef_Go_To_File_Error", &[&shown])))
        }
        () if path.is_dir() => platform.open_folder(&shown),
        () => platform.reveal_file(&shown),
    }
}

/// The folder that the file of a field is looked for in, and its [`paths`].
fn place(project: &Project, words: &Localization, args: &FileOfField) -> Result<(PathBuf, Vec<String>)> {
    let banks = project.parts.get::<ParamBanks>()?;
    let rows = Rows { banks, assets: project.parts.get()?, words };
    let gone = || AppError::not_found(words.get("PROPS_Gone"));
    let (doc, _) = banks.find(args.row).ok_or_else(gone)?;
    let field = ParamField::of(doc.param(), &args.field).ok_or_else(gone)?;
    let ParamField::Column(column) = field else { return Err(gone()) };
    let meta = rows.meta(doc).and_then(|meta| meta.fields.get(column.field_index())).ok_or_else(gone)?;
    let file = meta.ext_refs.get(args.file as usize).ok_or_else(gone)?;
    let model = project.parts.get::<ProjectModel>()?;
    let value = field_value(doc, args.row, &field)?.to_string();
    Ok((folder(model, args.is_modded), paths(file, &value)))
}

#[cfg(test)]
mod tests {
    use super::put;

    #[test]
    fn a_value_in_a_path() {
        assert_eq!(put(r"sfx\f{0:D9}.fxr", "1234"), r"sfx\f000001234.fxr");
        assert_eq!(put(r"sfx\f{0:D9}.fxr", "-5"), r"sfx\f-000000005.fxr");
        assert_eq!(put("aeg{0:000'_'000}.bnk", "99065"), "aeg099_065.bnk");
        assert_eq!(put("aeg{0:000'_'000}.bnk", "1099065"), "aeg1099_065.bnk");
        assert_eq!(put("a{0}b{0:D2}", "7"), "a7b07");
        assert_eq!(put("MENU_#####.dds", "7"), "MENU_#####.dds");
    }
}
