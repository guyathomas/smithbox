use std::collections::{BTreeSet, HashSet};

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_fields::Value;
use sb_msb::MsbEntry;
use sb_project::project_model::names::culture_key;
use sb_project::vfs::WriteOptions;

use super::entry::{EntryKey, OpenEntry, Resolved, Resolver};
use super::plan::{Plan, PlannedChange};
use super::references::{explain, keep_references, Place};
use super::run::{MapAccess, MapFailure, Monitor, QueryMatch};
use super::source::{EditorMaps, OpenState};
use crate::read::{find_map, write_map, MapFile};

/// What an edit or a deletion did, and what is left for the Map Editor to do (`MsbMassEditApplier.Result`).
#[derive(Debug, Clone, Default)]
pub struct Applied {
    /// The entries that were changed or deleted, with those in `edits` and `deletions`.
    pub applied: usize,
    /// The entries left alone because they changed since they were found, or are gone.
    pub stale: usize,
    /// The entries left alone because their map is open in another view.
    pub other_view: usize,
    /// The maps that were written to the project. They weren't open, so this can't be undone.
    pub written: Vec<String>,
    /// The maps that couldn't be read or written. Their files are as they were.
    pub failed: Vec<MapFailure>,
    /// For the maps that are open: not done yet. Run all as one action, so that one undo takes them back.
    pub edits: Vec<OpenEdit>,
    pub deletions: Vec<OpenDeletion>,
    /// The user stopped it before all maps were done.
    pub cancelled: bool,
}

/// Changes to an entry of an open map.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenEdit {
    pub map: String,
    pub entity: u32,
    /// What the user reviewed, for checking again after taking the editor lock.
    pub expected: EntryKey,
    pub changes: Vec<FieldChange>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldChange {
    pub path: String,
    /// What it was a moment ago. If it is something else by now, leave the entry alone.
    pub old: Value,
    pub new: Value,
}

/// An entry of an open map to delete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenDeletion {
    pub map: String,
    pub entity: u32,
    /// What the user reviewed, for checking again after taking the editor lock.
    pub expected: EntryKey,
}

/// The maps of matches that aren't open, which an edit writes straight to the project, in the order of their names
/// (`MsbMassEditApplier.GetUnloadedMaps`).
pub fn unopened_maps<'a>(
    editor: Option<&dyn EditorMaps>,
    matches: impl IntoIterator<Item = &'a QueryMatch>,
) -> Vec<String> {
    let maps: HashSet<_> = matches.into_iter().map(|found| found.map.name.as_str()).collect();
    let mut maps: Vec<_> = maps.into_iter().filter(|map| state(editor, map) == OpenState::Closed).collect();
    maps.sort_by_cached_key(|map| culture_key(map));
    maps.into_iter().map(str::to_owned).collect()
}

/// Carries out a plan that was made from these matches (`MsbMassEditApplier.ApplyEdit`). An entry whose values aren't
/// those the plan was made from is left alone, so that an edit never builds on something that the user didn't see.
pub fn apply_edit(
    access: &MapAccess,
    matches: &[QueryMatch],
    plan: &Plan,
    write: &WriteOptions,
    monitor: &dyn Monitor,
) -> Applied {
    let mut by_match: IndexMap<usize, Vec<&PlannedChange>> = IndexMap::new();
    for change in &plan.changes {
        by_match.entry(change.found).or_default().push(change);
    }
    let edits = by_match.into_iter().filter_map(|(found, changes)| {
        let found = matches.get(found)?;
        Some((found.map.name.as_str(), Work { found, changes }))
    });
    Applier { access, write, monitor, result: Applied::default() }.run(edits, false)
}

/// Deletes the entries of the matches (`MsbMassEditApplier.ApplyDelete`). A map in which something else still refers to
/// one of them isn't written.
pub fn apply_delete<'a>(
    access: &MapAccess,
    matches: impl IntoIterator<Item = &'a QueryMatch>,
    write: &WriteOptions,
    monitor: &dyn Monitor,
) -> Applied {
    let deletions = matches.into_iter().map(|found| (found.map.name.as_str(), Work { found, changes: Vec::new() }));
    Applier { access, write, monitor, result: Applied::default() }.run(deletions, true)
}

/// What to do with one entry.
struct Work<'a> {
    found: &'a QueryMatch,
    /// None to delete it.
    changes: Vec<&'a PlannedChange>,
}

impl Work<'_> {
    fn resolve<'a>(&self, resolver: &mut Resolver<'a>) -> Option<Resolved<'a>> {
        let key = &self.found.entry;
        let row = resolver.for_write(key)?;
        if key.occurrences.is_some_and(|count| count > 1) {
            // Two duplicates can swap positions without changing their names or the size of
            // the group. The review already holds the original fields for a mass edit.
            let mut fields = self.found.fields.as_ref()?.iter();
            if !fields.all(|(field, old)| sb_fields::get(row.object, &field.path).is_ok_and(|value| value == *old)) {
                return None;
            }
        }
        Some(row)
    }
}

struct Applier<'a> {
    access: &'a MapAccess<'a>,
    write: &'a WriteOptions,
    monitor: &'a dyn Monitor,
    result: Applied,
}

impl Applier<'_> {
    fn run<'w>(mut self, work: impl Iterator<Item = (&'w str, Work<'w>)>, is_delete: bool) -> Applied {
        let mut by_map: IndexMap<&str, Vec<Work>> = IndexMap::new();
        for (map, work) in work {
            by_map.entry(map).or_default().push(work);
        }
        let all = by_map.len();
        for (done, (map, work)) in by_map.into_iter().enumerate() {
            if self.monitor.check().is_err() {
                self.result.cancelled = true;
                break;
            }
            self.monitor.message(map);
            self.apply_to_map(map, &work, is_delete);
            self.monitor.progress(done + 1, all);
        }
        self.result
    }

    fn apply_to_map(&mut self, map: &str, work: &[Work], is_delete: bool) {
        let state = state(self.access.editor, map);
        match (state, self.access.editor) {
            (OpenState::Elsewhere, _) => self.result.other_view += work.len(),
            (OpenState::Here, Some(editor)) => {
                let result = &mut self.result;
                let mut lend = |open: &[OpenEntry]| {
                    if is_delete {
                        delete_from_open(map, open, work, result);
                    } else {
                        edit_open(map, open, work, result);
                    }
                };
                if !editor.with_entries(map, &mut lend) {
                    // It was closed this very moment, and what the user saw with it
                    self.result.stale += work.len();
                }
            }
            _ => {
                if let Err(error) = self.apply_to_file(map, work, is_delete) {
                    self.result.failed.push(MapFailure { map: map.to_owned(), error });
                }
            }
        }
    }

    /// Reads the map again, changes it and writes it.
    fn apply_to_file(&mut self, name: &str, work: &[Work], is_delete: bool) -> Result<()> {
        let project = self.access.project;
        let text = |key: &str| (self.access.text)(key, &[name]);
        let map = find_map(project, name).ok_or_else(|| AppError::not_found(text("MAP_MassEditTool_Map_Not_Found")))?;
        let file = self.access.read_saved(&map)?;
        let mut file = file.ok_or_else(|| AppError::not_found(text("MAP_MassEditTool_Map_Not_Read")))?;

        let found = resolve_all(&file, work);
        let applied = if is_delete {
            // One that was matched twice counts once
            let places: BTreeSet<_> = found.into_iter().flatten().collect();
            self.result.stale += work.len() - places.len();
            delete_from_file(&mut file, &places)?;
            places.len()
        } else {
            let edited = edit_file(&mut file, work, &found)?;
            self.result.stale += work.len() - edited;
            edited
        };
        if applied > 0 {
            write_map(project, &map, &mut file, self.write).map_err(|error| explain(&file, error))?;
            tracing::info!("{}", text("MAP_MassEditTool_Written"));
            self.result.written.push(name.to_owned());
            self.result.applied += applied;
        }
        Ok(())
    }
}

fn state(editor: Option<&dyn EditorMaps>, map: &str) -> OpenState {
    editor.map_or(OpenState::Closed, |editor| editor.state(map))
}

fn edit_open(map: &str, open: &[OpenEntry], work: &[Work], result: &mut Applied) {
    let mut resolver = Resolver::of_open(open);
    for item in work {
        let found = item.resolve(&mut resolver).filter(|found| is_as_planned(found.object, &item.changes));
        let Some(entity) = found.and_then(|found| found.id) else {
            result.stale += 1;
            continue;
        };
        let changes = item.changes.iter().map(|change| FieldChange {
            path: change.field.path.clone(),
            old: change.old.clone(),
            new: change.new.clone(),
        });
        result.edits.push(OpenEdit {
            map: map.to_owned(),
            expected: item.found.entry.clone(),
            entity,
            changes: changes.collect(),
        });
        result.applied += 1;
    }
}

fn delete_from_open(map: &str, open: &[OpenEntry], work: &[Work], result: &mut Applied) {
    let mut resolver = Resolver::of_open(open);
    let mut taken = HashSet::new();
    for item in work {
        match item.resolve(&mut resolver).and_then(|found| found.id).filter(|id| taken.insert(*id)) {
            Some(entity) => {
                result.deletions.push(OpenDeletion { map: map.to_owned(), expected: item.found.entry.clone(), entity });
                result.applied += 1;
            }
            None => result.stale += 1,
        }
    }
}

/// Where the entries are now. `None` for those that are gone.
fn resolve_all(file: &MapFile, work: &[Work]) -> Vec<Option<Place>> {
    let mut resolver = Resolver::new(file);
    work.iter().map(|item| Some((item.found.entry.category, item.resolve(&mut resolver)?.index))).collect()
}

/// Whether the fields still have the values that the changes were planned from.
fn is_as_planned(entry: &dyn MsbEntry, changes: &[&PlannedChange]) -> bool {
    changes.iter().all(|change| sb_fields::get(entry, &change.field.path).is_ok_and(|value| value == change.old))
}

/// Gives how many entries were changed.
fn edit_file(file: &mut MapFile, work: &[Work], found: &[Option<Place>]) -> Result<usize> {
    let mut edited = 0;
    for (Work { changes, .. }, found) in work.iter().zip(found) {
        let Some((category, index)) = *found else { continue };
        let entry = category.param_mut(file).entry_mut(index);
        let Some(entry) = entry.filter(|entry| is_as_planned(*entry, changes)) else { continue };
        for change in changes {
            sb_fields::set(entry, &change.field.path, change.new.clone())?;
        }
        edited += 1;
    }
    Ok(edited)
}

fn delete_from_file(file: &mut MapFile, places: &BTreeSet<Place>) -> Result<()> {
    keep_references(file, places)?;
    // The last first, so that the positions of the others stay
    for (category, index) in places.iter().rev() {
        category.param_mut(file).remove(*index);
    }
    Ok(())
}
