//! The edits of the entries in a material: params, samplers and textures (`MaterialProperties.cs`,
//! `MaterialComparePanel.cs`, `MaterialShaderPanel.cs`, `MaterialTextureLink.cs`).

use std::collections::HashSet;

use sb_contract::{AppError, Project, Result};
use sb_settings::Localization;

use super::files::named;
use super::{EditMaterials, FileChange};
use crate::bank::{gone, MaterialBank, VanillaMaterials};
use crate::material::{short_name, Change, Entry, EntryField, EntryJson, EntryList, Field, FieldValue, Templates};

/// Puts an entry that was copied as JSON into a list: over the one at the index, or before it. An index behind the end is
/// the end.
pub fn paste_entry(
    project: &Project,
    file: u32,
    list: EntryList,
    index: usize,
    over: bool,
    text: &str,
) -> Result<EditMaterials> {
    let words = project.shared.get::<Localization>();
    let (source, name) = named(project, file)?;
    let (.., material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let count = material.len(list).ok_or_else(|| AppError::invalid("This material doesn't have such a list"))?;

    let json = EntryJson::from_text(text).ok_or_else(|| AppError::invalid(words.get("MAT_Entry_Paste_Not_Entry")))?;
    if json.kind != source.name() || json.list != list.name() {
        let names: [&str; 4] = [&json.kind, &json.list, source.name(), list.name()];
        let message = words.format("MAT_Entry_Paste_Wrong_List", &[&names[0], &names[1], &names[2], &names[3]]);
        return Err(AppError::invalid(message));
    }
    // It says which list it is from, but can hold an entry of another one
    let entry = json.to_entry().filter(|entry| entry.as_ref().place() == (source, list));
    let entry = entry.ok_or_else(|| AppError::invalid(words.get("MAT_Entry_Paste_Bad")))?;
    let change = match over && index < count {
        true => Change::Replace(list, index, entry),
        false => Change::Insert(list, index.min(count), entry),
    };
    let step = words.format("MAT_Action_Paste_Entry", &[&name]);
    Ok(EditMaterials::new(step, vec![FileChange::Content(file, change)]))
}

/// The entries of the game's material that this one doesn't have an entry of the same name for. None when the material is as
/// in the game or only in the project.
pub fn removed_entries(project: &Project, file: u32) -> Result<Vec<(EntryList, Entry)>> {
    let (binder, found, material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let Some(vanilla) = project.parts.get::<VanillaMaterials>()?.modified(binder, found) else {
        return Ok(Vec::new());
    };
    let names: HashSet<_> = material.entries().map(|(list, _, entry)| (list, entry.name())).collect();
    let missing = vanilla.entries().filter(|(list, _, entry)| !names.contains(&(*list, entry.name())));
    Ok(missing.map(|(list, _, entry)| (list, entry.to_owned())).collect())
}

/// Adds the [`removed_entries`] to the ends of their lists.
pub fn restore_entries(project: &Project, file: u32) -> Result<Option<EditMaterials>> {
    add_entries(project, file, removed_entries(project, file)?, "MAT_Action_Restore_Entries")
}

/// Adds what all other materials of the shader have and this one doesn't, as most of them have it.
pub fn add_missing(project: &Project, file: u32) -> Result<Option<EditMaterials>> {
    let (.., material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let missing = project.parts.get::<Templates>()?.missing(material);
    let entries = missing.into_iter().map(|entry| (entry.list, entry.entry)).collect();
    add_entries(project, file, entries, "MAT_Action_Add_Missing")
}

fn add_entries(
    project: &Project,
    file: u32,
    entries: Vec<(EntryList, Entry)>,
    step: &str,
) -> Result<Option<EditMaterials>> {
    let (.., material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let mut changes = Vec::with_capacity(entries.len());
    for list in [EntryList::Params, material.texture_list()] {
        let count = material.len(list).unwrap_or(0);
        let of_list = entries.iter().filter(|(of, _)| *of == list);
        changes.extend(of_list.enumerate().map(|(at, (_, entry))| Change::Insert(list, count + at, entry.clone())));
    }
    let (_, name) = named(project, file)?;
    Ok(EditMaterials::of(project.shared.get::<Localization>().format(step, &[&name]), file, changes))
}

/// The entry of the game's material with the name of this one, when they differ and the material as a whole does.
pub fn revert_entry(project: &Project, file: u32, list: EntryList, index: usize) -> Result<Option<EditMaterials>> {
    let (binder, found, material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let entry = material.entry(list, index).ok_or_else(gone)?;
    let vanilla = project.parts.get::<VanillaMaterials>()?.modified(binder, found);
    // Of several with the name the first one counts
    let same = vanilla.and_then(|vanilla| vanilla.list(list).find(|other| other.name() == entry.name()));
    let Some(same) = same.filter(|same| !same.is_same(entry)) else { return Ok(None) };
    let step = project.shared.get::<Localization>().format("MAT_Action_Revert_Entry", &[&short_name(&found.key)]);
    Ok(EditMaterials::of(step, file, vec![Change::Replace(list, index, same.to_owned())]))
}

/// Gives a key the value that its text has. `None` when it has that.
pub fn fix_key(project: &Project, file: u32, key: Field) -> Result<Option<EditMaterials>> {
    let (_, found, material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let (own, expected) = material.keys(key).ok_or_else(|| AppError::invalid("This is no key"))?;
    let changes = (own != expected).then_some(Change::Set(key, FieldValue::Key(expected))).into_iter().collect();
    let step = project.shared.get::<Localization>().format("MAT_Action_Fix_Key", &[&short_name(&found.key)]);
    Ok(EditMaterials::of(step, file, changes))
}

/// Points a sampler or texture at a texture by its name. The folder and extension of the old path stay, as the games' paths
/// are full ones and only the name counts.
pub fn set_texture(project: &Project, file: u32, index: usize, texture: &str) -> Result<Option<EditMaterials>> {
    let (_, found, material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let list = material.texture_list();
    let old = material.entry(list, index).and_then(|entry| entry.path()).ok_or_else(gone)?;
    let path = texture_path(old, texture);
    let field = Field::Entry(list, index, EntryField::Path);
    let changes = (old != path).then_some(Change::Set(field, FieldValue::Text(path))).into_iter().collect();
    let name = short_name(&found.key);
    let step = project.shared.get::<Localization>().format("MAT_Action_Edit", &[&field.to_string(), &name]);
    Ok(EditMaterials::of(step, file, changes))
}

fn texture_path(old: &str, texture: &str) -> String {
    let start = old.rfind(['\\', '/']).map_or(0, |at| at + 1);
    let (folder, name) = old.split_at(start);
    let extension = name.rfind('.').map_or("", |dot| &name[dot..]);
    let extension = if extension.len() < 2 { ".tif" } else { extension };
    format!("{folder}{texture}{extension}")
}
