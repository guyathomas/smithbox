//! The edits of whole files: copies, new names, deletions, and content from elsewhere (`MatFileActions.cs`,
//! `MaterialFileList.cs`, `MatDataTransfer.cs`).

use std::sync::Arc;

use sb_contract::{AppError, Project, Result};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{EditMaterials, FileChange};
use crate::bank::{MaterialBank, MaterialFile, VanillaMaterials};
use crate::material::{
    is_blank, same_name, short_name, with_short_name, Change, Field, FieldValue, Material, MaterialJson, MaterialSource,
};

/// What a name is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum NameUse {
    Duplicate,
    Rename,
}

/// Whether a file can get a name. Neither a problem nor a result: it is the name the file has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NameCheck {
    /// Why it can't, for the user.
    pub problem: Option<String>,
    /// The whole path the file would have in the binder.
    pub result: Option<String>,
}

/// Checks the short name that the user typed for a copy of a file or for the file itself.
pub fn name_problem(project: &Project, file: u32, name: &str, usage: NameUse) -> Result<NameCheck> {
    let words = project.shared.get::<Localization>();
    let bank = project.parts.get::<MaterialBank>()?;
    let (binder, file, _) = bank.material(file)?;
    let name = name.trim();
    let problem = |problem| Ok(NameCheck { problem: Some(problem), result: None });
    if name.is_empty() {
        return problem(words.get("MAT_FileList_Name_Empty").to_owned());
    }
    if !is_file_name(name) {
        return problem(words.get("MAT_FileList_Name_Invalid").to_owned());
    }
    let old = short_name(&file.key);
    if usage == NameUse::Rename && old == name {
        return Ok(NameCheck { problem: None, result: None });
    }
    // Only the case of its own name can change
    let is_own = usage == NameUse::Rename && same_name(old, name);
    if !is_own && bank.is_name_taken(binder.source, name) {
        return problem(words.format("MAT_FileList_Name_Taken", &[&name]));
    }
    Ok(NameCheck { problem: None, result: Some(with_short_name(&file.key, name)) })
}

/// Whether Windows allows it in the name of a file (`Path.GetInvalidFileNameChars`), on any system.
pub(crate) fn is_file_name(name: &str) -> bool {
    !name.contains(|c| c < ' ' || matches!(c, '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/'))
}

/// The name for a copy: the short name with `_copy`, numbered until no material of this kind has it.
pub fn unique_name(bank: &MaterialBank, file: u32) -> Result<String> {
    let (binder, file, _) = bank.material(file)?;
    Ok(free_name(bank, binder.source, &format!("{}_copy", short_name(&file.key)), ""))
}

fn free_name(bank: &MaterialBank, source: MaterialSource, wanted: &str, before_number: &str) -> String {
    let mut name = wanted.to_owned();
    let mut number = 2;
    while bank.is_name_taken(source, &name) {
        name = format!("{wanted}{before_number}{number}");
        number += 1;
    }
    name
}

/// The key of a file with its new name. An error says what is wrong with the name.
fn new_key(project: &Project, file: u32, name: &str, usage: NameUse) -> Result<Option<Arc<str>>> {
    let check = name_problem(project, file, name, usage)?;
    match check.problem {
        Some(problem) => Err(AppError::refused(problem)),
        None => Ok(check.result.map(Into::into)),
    }
}

/// The path that a MATBIN was made from has its file name in the games, so it follows a new name when it had the old one,
/// and the key follows it.
pub(crate) fn follow_name(material: &Material, old: &str, new: &str) -> Vec<Change> {
    match material.get(Field::SourcePath) {
        Some(FieldValue::Text(path)) if same_name(short_name(&path), old) => {
            material.text_changes(Field::SourcePath, &with_short_name(&path, new))
        }
        _ => Vec::new(),
    }
}

fn apply(material: &mut Material, changes: &[Change]) {
    for change in changes {
        material.change(change);
    }
}

/// Adds a copy of a material right after it. The copy is selected in the view.
pub fn duplicate(project: &Project, view: u32, file: u32, name: &str) -> Result<EditMaterials> {
    duplicate_with_textures(project, view, file, name, |_| None)
}

/// A variant may redirect some of its samplers. Keep those edits in the
/// insertion so that undo removes only the copy and never edits the original.
pub fn duplicate_with_textures(
    project: &Project,
    view: u32,
    file: u32,
    name: &str,
    redirect: impl Fn(&str) -> Option<String>,
) -> Result<EditMaterials> {
    let key = new_key(project, file, name, NameUse::Duplicate)?.ok_or_else(crate::bank::gone)?;
    let bank = project.parts.get::<MaterialBank>()?;
    let (binder, index, _) = bank.find(file).ok_or_else(crate::bank::gone)?;
    let (_, source, material) = bank.material(file)?;
    let mut material = Material::clone(material);
    let mut changes = follow_name(&material, short_name(&source.key), name.trim());
    let list = material.texture_list();
    for (index, texture) in material.list(list).enumerate() {
        if let Some(path) = texture.path().and_then(&redirect) {
            let field = Field::Entry(list, index, crate::material::EntryField::Path);
            changes.push(Change::Set(field, FieldValue::Text(path)));
        }
    }
    apply(&mut material, &changes);

    let words = project.shared.get::<Localization>();
    let step = words.format("MAT_Action_Duplicate", &[&short_name(&source.key)]);
    let copy = MaterialFile::new(project.new_id(), key, material);
    let id = copy.id;
    Ok(EditMaterials::new(step, vec![FileChange::Insert(binder.doc, index + 1, copy)]).selecting(view, id))
}

/// `None` when it is the name it has.
pub fn rename(project: &Project, file: u32, name: &str) -> Result<Option<EditMaterials>> {
    let Some(key) = new_key(project, file, name, NameUse::Rename)? else { return Ok(None) };
    let (_, old, material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let (old, name) = (short_name(&old.key), name.trim());
    let mut changes = vec![FileChange::Rename(file, key)];
    changes.extend(follow_name(material, old, name).into_iter().map(|change| FileChange::Content(file, change)));
    let words = project.shared.get::<Localization>();
    Ok(Some(EditMaterials::new(words.format("MAT_Action_Rename", &[&old, &name]), changes)))
}

pub fn delete(project: &Project, file: u32) -> Result<EditMaterials> {
    let (_, name) = named(project, file)?;
    let words = project.shared.get::<Localization>();
    Ok(EditMaterials::new(words.format("MAT_Action_Delete", &[&name]), vec![FileChange::Remove(file)]))
}

/// The material in a JSON text, if it is one for this kind of binder.
fn read_json(project: &Project, text: &str, source: MaterialSource) -> Result<(MaterialJson, Material)> {
    let words = project.shared.get::<Localization>();
    let json =
        MaterialJson::from_text(text).ok_or_else(|| AppError::invalid(words.get("MAT_Transfer_Not_Material")))?;
    if json.source() != Some(source) {
        let message = words.format("MAT_Transfer_Wrong_Kind", &[&json.kind, &source.name()]);
        return Err(AppError::invalid(message));
    }
    let bad = |param: String| AppError::invalid(words.format("MAT_Transfer_Bad_Param", &[&param]));
    let material = json.to_material().map_err(bad)?;
    Ok((json, material))
}

/// Replaces what is in a material with one that was copied as JSON. Its name stays.
pub fn paste_over(project: &Project, file: u32, text: &str) -> Result<EditMaterials> {
    let (source, name) = named(project, file)?;
    let (_, material) = read_json(project, text, source)?;
    let words = project.shared.get::<Localization>();
    let changes = vec![FileChange::Content(file, Change::Content(Box::new(material)))];
    Ok(EditMaterials::new(words.format("MAT_Action_Paste_Over", &[&name]), changes))
}

/// Adds the material of a JSON text after the file `near` and in its folder, under the name that the text gives, numbered
/// if that is taken. It is selected in the view.
pub fn import(project: &Project, view: u32, near: u32, text: &str) -> Result<EditMaterials> {
    let bank = project.parts.get::<MaterialBank>()?;
    let (binder, index, near) = bank.find(near).ok_or_else(crate::bank::gone)?;
    let (json, mut material) = read_json(project, text, binder.source)?;
    let words = project.shared.get::<Localization>();
    let wanted = if is_blank(&json.name) { "Imported" } else { json.name.trim() };
    let name = free_name(bank, binder.source, wanted, "_");
    if !is_file_name(&name) {
        return Err(AppError::invalid(words.get("MAT_FileList_Name_Invalid")));
    }
    if name != wanted {
        let changes = follow_name(&material, wanted, &name);
        apply(&mut material, &changes);
    }
    let file = MaterialFile::new(project.new_id(), with_short_name(&near.key, &name).into(), material);
    let id = file.id;
    let changes = vec![FileChange::Insert(binder.doc, index + 1, file)];
    Ok(EditMaterials::new(words.format("MAT_Action_Import", &[&name]), changes).selecting(view, id))
}

/// Makes a material what it is in the game. `None` when it is that already, or the game doesn't have it.
pub fn revert(project: &Project, file: u32) -> Result<Option<EditMaterials>> {
    let (binder, found, _) = project.parts.get::<MaterialBank>()?.material(file)?;
    let vanilla = project.parts.get::<VanillaMaterials>()?;
    let Some(material) = vanilla.modified(binder, found) else { return Ok(None) };
    let words = project.shared.get::<Localization>();
    let changes = vec![Change::Content(Box::new(Material::clone(material)))];
    Ok(EditMaterials::of(words.format("MAT_Action_Revert", &[&short_name(&found.key)]), file, changes))
}

/// The kind and the short name of a material.
pub(super) fn named(project: &Project, file: u32) -> Result<(MaterialSource, &str)> {
    let (binder, file, _) = project.parts.get::<MaterialBank>()?.material(file)?;
    Ok((binder.source, short_name(&file.key)))
}
