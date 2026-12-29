//! The names of entries that aren't in an open map, such as those of a prefab, and the references between them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{DocId, Result};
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
    unique(entries, &mut HashMap::new(), |kind| UsedNames::of_kind(map, kind, &HashSet::new()))
}

fn unique(
    entries: &mut [Arc<dyn MapEntry>],
    used: &mut HashMap<EntityKind, UsedNames>,
    initial: impl Fn(EntityKind) -> UsedNames,
) -> Result<usize> {
    let mut names = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let Some(kind) = EntityKind::of(entry.as_ref()) else { continue };
        let used = used.entry(kind).or_insert_with(|| initial(kind));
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
    strip(entry, &targets_in(kept))
}

/// Preserve selection order while keeping references local to their source
/// map. A selected collision in a second map can have the very same name as
/// an unselected one in the first.
pub fn combine_entries(entries: Vec<(DocId, Arc<dyn MapEntry>)>) -> Result<Vec<Arc<dyn MapEntry>>> {
    let mut sources = indexmap::IndexMap::<DocId, Vec<usize>>::new();
    let mut result = Vec::with_capacity(entries.len());
    for (map, entry) in entries {
        sources.entry(map).or_default().push(result.len());
        result.push(entry);
    }
    let mut names = HashMap::new();
    for indices in sources.into_values() {
        let mut group: Vec<_> = indices.iter().map(|&i| result[i].clone()).collect();
        let targets = targets_in(&group);
        for entry in &mut group {
            strip(entry, &targets)?;
        }
        unique(&mut group, &mut names, |_| UsedNames::default())?;
        for (i, entry) in indices.into_iter().zip(group) {
            result[i] = entry;
        }
    }
    Ok(result)
}

fn strip(entry: &mut Arc<dyn MapEntry>, targets: &Targets<usize>) -> Result<()> {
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
