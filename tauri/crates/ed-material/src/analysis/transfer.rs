//! Materials as JSON, for the clipboard and for files (`MatDataTransfer.cs`).

use std::path::Path;

use sb_contract::list::VanillaStatus;
use sb_contract::{AppError, Changes, DocId, Project, Registry, Result, TaskContext};
use sb_settings::json;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{gone, text_of, Binder, MaterialBank, MaterialFile, VanillaMaterials};
use crate::edit::{import_text, OfFile};
use crate::material::{short_name, EntryJson, EntryList, Material, MaterialJson, SetEntryJson, SetJson};

pub fn register(r: &mut Registry) {
    r.query("material/file/json", |project, args: OfFile| file_text(project, args.file));
    r.query("material/entry/json", entry_text);
    r.task("material/file/export", |cx, args| export(&cx, args));
    r.task("material/file/import", |cx, args| import(&cx, args));
    r.query("material/modified-count", |project, args: OfBinder| Ok(modified(project, args.binder)?.len()));
    r.task("material/export-modified", |cx, args| export_modified(&cx, args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfEntryText {
    pub file: u32,
    pub list: EntryList,
    pub index: usize,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ExportFile {
    pub file: u32,
    /// The whole path of the file to write.
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ImportFile {
    /// The view that selects the new material and has the edit in its history.
    pub view: u32,
    /// The new material comes after this one, in its binder and folder.
    pub near: u32,
    /// The whole path of the file to read.
    pub path: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfBinder {
    /// Null for all binders.
    pub binder: Option<DocId>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ExportModified {
    /// Null for all binders.
    pub binder: Option<DocId>,
    /// The whole path of the file to write.
    pub path: String,
}

/// A file that was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Exported {
    /// With `.json` at the end, also when the wanted one had none.
    pub path: String,
    /// How many materials are in it.
    pub materials: usize,
}

/// JSON has no infinite numbers.
fn not_finite(project: &Project) -> AppError {
    AppError::unsupported(project.shared.get::<Localization>().get("MAT_Transfer_Not_Finite"))
}

fn json_of(file: &MaterialFile, material: &Material) -> MaterialJson {
    MaterialJson::new(short_name(&file.key), material)
}

fn file_text(project: &Project, file: u32) -> Result<String> {
    let (_, file, material) = project.parts.get::<MaterialBank>()?.material(file)?;
    json_of(file, material).to_text().ok_or_else(|| not_finite(project))
}

fn entry_text(project: &Project, args: OfEntryText) -> Result<String> {
    let (.., material) = project.parts.get::<MaterialBank>()?.material(args.file)?;
    let entry = material.entry(args.list, args.index).ok_or_else(gone)?;
    EntryJson::new(entry).to_text().ok_or_else(|| not_finite(project))
}

fn export(cx: &TaskContext, args: ExportFile) -> Result<Exported> {
    let (text, name) = cx.read(|project| Ok((text_of(project.shared.get()), file_text(project, args.file)?)))?;
    let path = write(cx, &args.path, &name)?;
    tracing::info!("{}", text("MAT_Transfer_Exported", &[&path]));
    Ok(Exported { path, materials: 1 })
}

/// Writes a file where the user wants it, which isn't in the project as a rule.
fn write(cx: &TaskContext, path: &str, json: &str) -> Result<String> {
    let has_extension = path.len() >= 5 && path.as_bytes()[path.len() - 5..].eq_ignore_ascii_case(b".json");
    let path = if has_extension { path.to_owned() } else { format!("{path}.json") };
    if !Path::new(&path).is_absolute() {
        return Err(AppError::invalid("The path of the file isn't a whole one"));
    }
    std::fs::write(&path, json).map_err(|error| failed(cx, "MAT_Transfer_Export_Failed", &path, error))?;
    Ok(path)
}

fn failed(cx: &TaskContext, key: &str, path: &str, error: std::io::Error) -> AppError {
    let text = text_of(cx.shared().get::<Localization>());
    AppError { message: format!("{}: {error}", text(key, &[path])), ..AppError::from(error) }
}

/// Null when there was nothing to do.
fn import(cx: &TaskContext, args: ImportFile) -> Result<Option<Changes>> {
    let data =
        std::fs::read(&args.path).map_err(|error| failed(cx, "MAT_Transfer_Import_Failed", &args.path, error))?;
    let text = json::decode(&data);
    cx.edit(|project| {
        let changes = import_text(project, args.view, args.near, &text)?;
        let bank = project.parts.get::<MaterialBank>()?;
        let new = changes.iter().flat_map(|changes| &changes.reveal).flat_map(|reveal| &reveal.objects).next();
        if let Some((binder, _, file)) = new.and_then(|file| bank.find(*file)) {
            let words = project.shared.get::<Localization>();
            tracing::info!("{}", words.format("MAT_Transfer_Imported", &[&short_name(&file.key), &binder.name]));
        }
        Ok(changes)
    })
}

/// The materials that differ from the game's or aren't in the game, in the order in which binders override each other.
fn modified(project: &Project, binder: Option<DocId>) -> Result<Vec<(&Binder, &MaterialFile, &Material)>> {
    let bank = project.parts.get::<MaterialBank>()?;
    let vanilla = project.parts.get::<VanillaMaterials>()?;
    let binders = bank.binders().iter().filter(|of| binder.is_none_or(|binder| of.doc == binder));
    let files = binders.flat_map(|binder| binder.files().iter().map(move |file| (binder, file)));
    let is_modified = |status| matches!(status, VanillaStatus::Added | VanillaStatus::Modified);
    let files = files.filter(|(binder, file)| is_modified(vanilla.status(binder, file)));
    Ok(files.filter_map(|(binder, file)| Some((binder, file, &**file.material()?))).collect())
}

/// Writes every material that isn't as in the game to one file, with its binder and name, to merge them into another
/// project.
fn export_modified(cx: &TaskContext, args: ExportModified) -> Result<Exported> {
    let (text, json, materials) = cx.read(|project| {
        let text = text_of(project.shared.get::<Localization>());
        let entries: Vec<_> = modified(project, args.binder)?
            .into_iter()
            .map(|(binder, file, material)| SetEntryJson {
                binder: binder.path.as_str().to_owned(),
                key: file.key.to_string(),
                material: Some(json_of(file, material)),
            })
            .collect();
        if entries.is_empty() {
            return Err(AppError::refused(text("MAT_Transfer_Export_Modified_None", &[])));
        }
        let materials = entries.len();
        let json = SetJson::new(entries).to_text().ok_or_else(|| not_finite(project))?;
        Ok((text, json, materials))
    })?;
    let path = write(cx, &args.path, &json)?;
    tracing::info!("{}", text("MAT_Transfer_Export_Modified_Done", &[&materials.to_string(), &path]));
    Ok(Exported { path, materials })
}
