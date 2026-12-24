//! The names of entries that aren't in an open map, such as those of a prefab, and the references between them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::Result;
use sb_fields::{FieldPath, Value};
use sb_maps::read::MapEntry;

use super::names::UsedNames;
use crate::entities::{visit_references, Rules, Scope, Targets};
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
    let targets = targets_in(kept);
    let mut lost = Vec::new();
    visit_references(entry.as_ref(), &mut |path, scope, name| {
        if targets.find(scope, name).is_none() {
            lost.push((path.to_vec().into(), Value::Null));
        }
    });
    set_all(entry, lost)
}

/// A reference, and the entry that it meant before the names changed.
struct Meant {
    index: usize,
    path: FieldPath,
    scope: Scope,
    name: String,
    target: usize,
}

fn rename_all(entries: &mut [Arc<dyn MapEntry>], names: &HashMap<usize, String>) -> Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    let before = targets_in(entries);
    let mut meant = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        visit_references(entry.as_ref(), &mut |path, scope, name| {
            if let Some(target) = before.find(scope, name) {
                let (path, scope, name) = (path.to_vec().into(), scope.clone(), name.to_owned());
                meant.push(Meant { index, path, scope, name, target });
            }
        });
    }
    for (index, name) in names {
        if let Some(entry) = entries.get_mut(*index) {
            set_all(entry, vec![("Name".parse()?, Value::String(name.clone()))])?;
        }
    }
    let after = targets_in(entries);
    for Meant { index, path, scope, name: old, target } in meant {
        let name = entries.get(target).and_then(|entry| after.text_for(&scope, target, entry.name()));
        if let (Some(entry), Some(name)) = (entries.get_mut(index), name.filter(|name| *name != old)) {
            set_all(entry, vec![(path, Value::String(name))])?;
        }
    }
    Ok(())
}

fn targets_in(entries: &[Arc<dyn MapEntry>]) -> Targets<usize> {
    Targets::new(Rules::LOOSE, entries.iter().enumerate().map(|(index, entry)| (index, entry.as_ref())))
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
