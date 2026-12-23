//! The names of entries that aren't in an open map, such as those of a prefab, and the references between them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::Result;
use sb_fields::{FieldPath, Value};
use sb_maps::read::MapEntry;

use super::names::UsedNames;
use super::references::{Names, ReferenceFields, Scope};
use crate::session::{EntityKind, OpenMap};

/// Renames an entry with all references to it (`MsbUtils.RenameWithRefs`).
pub fn rename_entry(entries: &mut [Arc<dyn MapEntry>], target: usize, name: &str) -> Result<()> {
    rename_all(entries, &HashMap::from([(target, name.to_owned())]))
}

/// Puts a prefix before all names and the references between the entries (`PrefixNamesWithRefs`).
pub fn prefix_entries(entries: &mut [Arc<dyn MapEntry>], prefix: &str) -> Result<()> {
    let names = entries.iter().enumerate().map(|(index, entry)| (index, format!("{prefix}{}", entry.name()))).collect();
    rename_all(entries, &names)
}

/// Gives entries that go into a map other names where theirs are taken in its lists, and corrects the references
/// between them (`MakeUniqueWithReferences`). Gives the number of new names.
pub fn make_entries_unique(entries: &mut [Arc<dyn MapEntry>], map: &OpenMap) -> Result<usize> {
    let mut used = HashMap::new();
    let mut names = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let Some(kind) = EntityKind::of(entry.as_ref()) else { continue };
        let used = used.entry(kind).or_insert_with(|| UsedNames::of_kind(map, kind, &HashSet::new()));
        let name = used.unique(entry.name());
        if name != entry.name() {
            names.insert(index, name);
        }
    }
    rename_all(entries, &names)?;
    Ok(names.len())
}

/// Empties the references of an entry that mean none of these (`StripMsbReference`).
pub fn strip_references(entry: &mut Arc<dyn MapEntry>, kept: &[Arc<dyn MapEntry>]) -> Result<()> {
    let names = names_of(kept);
    let mut lost = Vec::new();
    ReferenceFields::default().visit(entry.as_ref(), &mut |path, scope, text| {
        if names.find(scope, text).is_none() {
            lost.push((path(), Value::Null));
        }
    });
    set_all(entry, lost)
}

/// A reference, and the entry that it meant before the names changed.
struct Meant {
    index: usize,
    path: FieldPath,
    scope: Scope,
    text: String,
    target: usize,
}

fn rename_all(entries: &mut [Arc<dyn MapEntry>], names: &HashMap<usize, String>) -> Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    let before = names_of(entries);
    let mut meant = Vec::new();
    let mut fields = ReferenceFields::default();
    for (index, entry) in entries.iter().enumerate() {
        fields.visit(entry.as_ref(), &mut |path, scope, text| {
            if let Some(target) = before.find(scope, text) {
                meant.push(Meant { index, path: path(), scope: scope.clone(), text: text.to_owned(), target });
            }
        });
    }
    for (index, name) in names {
        if let Some(entry) = entries.get_mut(*index) {
            set_all(entry, vec![("Name".parse()?, Value::String(name.clone()))])?;
        }
    }
    let after = names_of(entries);
    for Meant { index, path, scope, text: old, target } in meant {
        let text = entries.get(target).and_then(|entry| after.text_for(&scope, target, entry.name()));
        if let (Some(entry), Some(text)) = (entries.get_mut(index), text.filter(|text| *text != old)) {
            set_all(entry, vec![(path, Value::String(text))])?;
        }
    }
    Ok(())
}

fn names_of(entries: &[Arc<dyn MapEntry>]) -> Names<usize> {
    let kind = |entry: &dyn MapEntry| EntityKind::of(entry).unwrap_or(EntityKind::Models);
    Names::new(entries.iter().enumerate().map(|(index, entry)| (index, kind(entry.as_ref()), entry.as_ref())))
}

fn set_all(entry: &mut Arc<dyn MapEntry>, values: Vec<(FieldPath, Value)>) -> Result<()> {
    if values.is_empty() {
        return Ok(());
    }
    if Arc::get_mut(entry).is_none() {
        *entry = entry.copy_entry();
    }
    if let Some(entry) = Arc::get_mut(entry) {
        for (path, value) in values {
            path.set(entry, value)?;
        }
    }
    Ok(())
}
