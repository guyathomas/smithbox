//! One step of an upgrade: what the project changed in the older version, put into the newer one
//! (`RegulationStepMerge.cs`).
//!
//! Rows are told apart by their ID and their order among those with it. A field that the project didn't change takes the
//! value of the newer version, and one that it did keeps its value.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use sb_contract::Result;
use sb_params::{DetachedRow, Param, Value};
use sb_settings::Localization;

use super::diff::{ParamDiff, RegulationDiff, RowKey};
use super::fields::{format, resized, row_keys, same_value, FieldMap, ParamLayout};
use super::loader::Params;
use crate::assets::source::in_parallel;

/// A row that the project and the game both changed. The project wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub version: u64,
    pub param: String,
    /// In the project, as it was before the step to that version.
    pub row: RowKey,
    /// None when both added a row with this ID.
    pub fields: Vec<FieldConflict>,
}

/// The values as texts, as in a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldConflict {
    pub field: String,
    pub ours: String,
    pub old: String,
    pub new: String,
}

/// Params that the project doesn't have or that are new are taken as they are, and those that the newer version doesn't have
/// any more are left out.
pub fn merge(
    ours: &Params,
    old: &Params,
    new: &Params,
    diff: &RegulationDiff,
    words: &Localization,
) -> Result<(Params, Vec<Conflict>)> {
    let diffs: HashMap<&str, &ParamDiff> = diff.params.iter().map(|param| (param.name.as_str(), param)).collect();
    let params: Vec<_> = new.iter().collect();
    let merged = in_parallel(&params, |(name, new)| match (ours.get(*name), old.get(*name)) {
        (Some(ours), Some(old)) => {
            let merge = Merge::new(ours, old, new, diffs.get(name.as_str()).copied(), words)?;
            merge_param(name, &merge, new, diff.to_version)
        }
        _ => Ok((Arc::clone(new), Vec::new())),
    });
    let mut result = Params::with_capacity(new.len());
    let mut conflicts = Vec::new();
    for ((name, _), merged) in params.into_iter().zip(merged) {
        let (param, of_param) = merged?;
        result.insert(name.clone(), param);
        conflicts.extend(of_param);
    }
    Ok((result, conflicts))
}

/// What the project did to a row of the older version, or that it added one. With the indices of the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operation {
    Match,
    Modify { ours: usize, old: usize },
    Rename { ours: usize },
    Delete,
    Add { ours: usize },
}

fn merge_param(name: &str, merge: &Merge, new: &Arc<Param>, version: u64) -> Result<(Arc<Param>, Vec<Conflict>)> {
    let mut operations = merge.operations()?;
    if operations.values().flatten().all(|operation| *operation == Operation::Match) {
        return Ok((new.clone(), Vec::new()));
    }

    let keys = row_keys(merge.ours);
    let mut added: Vec<i32> = operations.iter().filter(|(_, of_id)| has_added(of_id)).map(|(id, _)| *id).collect();
    added.sort_unstable();
    let mut added = added.into_iter().peekable();
    let mut result = Param::new_like(new);
    let mut conflicts = Vec::new();
    let mut last = 0;
    for (index, row) in new.rows().iter().enumerate() {
        // Where the IDs of the newer version aren't in order, the added rows wait for the end
        while let Some(id) = added.next_if(|id| (last..row.id).contains(id)) {
            merge.add_rows(&mut result, operations.remove(&id))?;
        }
        last = row.id;

        let mut operation = Operation::Match;
        if let Some(of_id) = operations.get_mut(&row.id) {
            operation = of_id.pop_front().unwrap_or(Operation::Match);
            if of_id.is_empty() {
                operations.remove(&row.id);
            }
        }
        let mut merged = new.copy_row(index)?;
        match operation {
            Operation::Match => {}
            Operation::Delete => continue,
            Operation::Rename { ours } => merged.name.clone_from(&merge.ours.rows()[ours].name),
            Operation::Add { ours } => {
                conflicts.push(Conflict { version, param: name.to_owned(), row: keys[ours], fields: Vec::new() });
                merged = merge.added_row(ours)?;
            }
            Operation::Modify { ours, old } => {
                let fields = merge.change_row(&mut merged, ours, old, index)?;
                if !fields.is_empty() {
                    conflicts.push(Conflict { version, param: name.to_owned(), row: keys[ours], fields });
                }
            }
        }
        result.add_row(merged)?;
    }
    for id in added {
        merge.add_rows(&mut result, operations.remove(&id))?;
    }
    Ok((Arc::new(result), conflicts))
}

fn has_added(operations: &VecDeque<Operation>) -> bool {
    // They are behind all others
    matches!(operations.back(), Some(Operation::Add { .. }))
}

/// A value that the game changed in nearly all rows.
struct Remap {
    field: usize,
    from: Value,
    to: Value,
}

struct Merge<'a> {
    ours: &'a Param,
    old: &'a Param,
    new: &'a Param,
    ours_layout: ParamLayout,
    old_layout: ParamLayout,
    new_layout: ParamLayout,
    map: FieldMap,
    /// For each older field the one of the project's param, which can have another layout than the game's.
    ours_for_old: Vec<Option<usize>>,
    /// Whether rows can be compared and taken as they are.
    is_plain: bool,
    defaults: Vec<(usize, Value)>,
    remaps: Vec<Remap>,
}

impl<'a> Merge<'a> {
    fn new(
        ours: &'a Param,
        old: &'a Param,
        new: &'a Param,
        diff: Option<&ParamDiff>,
        words: &Localization,
    ) -> Result<Self> {
        let [ours_layout, old_layout, new_layout] = [ours, old, new].map(ParamLayout::of);
        let map = FieldMap::new(&old_layout, &new_layout, diff.map_or(&[], |diff| &diff.field_moves));
        let mut defaults = Vec::new();
        let mut remaps = Vec::new();
        for (key, value) in diff.iter().flat_map(|diff| &diff.field_defaults) {
            if let Some(field) = new_layout.index(key) {
                defaults.push((field, new_layout.fields[field].parse(value, words)?));
            }
        }
        for (key, values) in diff.iter().flat_map(|diff| &diff.value_remaps) {
            let Some(field) = new_layout.index(key) else { continue };
            let parse = |text: &str| new_layout.fields[field].parse(text, words);
            for (from, to) in values {
                remaps.push(Remap { field, from: parse(from)?, to: parse(to)? });
            }
        }
        Ok(Self {
            ours_for_old: old_layout.fields.iter().map(|field| ours_layout.counterpart(field)).collect(),
            is_plain: map.is_identical && ours_layout.is_same(&old_layout),
            ours,
            old,
            new,
            ours_layout,
            old_layout,
            new_layout,
            map,
            defaults,
            remaps,
        })
    }

    /// What was done to the rows with each ID, in their order.
    fn operations(&self) -> Result<HashMap<i32, VecDeque<Operation>>> {
        let mut rows: HashMap<i32, VecDeque<usize>> = HashMap::with_capacity(self.ours.rows().len());
        for (index, row) in self.ours.rows().iter().enumerate() {
            rows.entry(row.id).or_default().push_back(index);
        }
        let mut operations: HashMap<i32, VecDeque<Operation>> = HashMap::with_capacity(rows.len());
        for (old, row) in self.old.rows().iter().enumerate() {
            let operation = match rows.get_mut(&row.id).and_then(VecDeque::pop_front) {
                None => Operation::Delete,
                Some(ours) if !self.is_same_row(ours, old)? => Operation::Modify { ours, old },
                Some(ours) if self.ours.rows()[ours].name != row.name => Operation::Rename { ours },
                Some(_) => Operation::Match,
            };
            operations.entry(row.id).or_default().push_back(operation);
        }
        for (id, rows) in rows.into_iter().filter(|(_, rows)| !rows.is_empty()) {
            operations.entry(id).or_default().extend(rows.into_iter().map(|ours| Operation::Add { ours }));
        }
        Ok(operations)
    }

    fn is_same_row(&self, ours: usize, old: usize) -> Result<bool> {
        let (row, old_row) = (self.ours.row_data(ours)?, self.old.row_data(old)?);
        if self.is_plain {
            return Ok(row == old_row);
        }
        for (field, ours) in self.old_layout.fields.iter().zip(&self.ours_for_old) {
            let Some(ours) = ours else { return Ok(false) };
            if !self.ours_layout.fields[*ours].is_same(row, field, old_row)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn add_rows(&self, result: &mut Param, operations: Option<VecDeque<Operation>>) -> Result<()> {
        for operation in operations.into_iter().flatten() {
            if let Operation::Add { ours } = operation {
                result.add_row(self.added_row(ours)?)?;
            }
        }
        Ok(())
    }

    /// A row that the project added, in the newer layout.
    fn added_row(&self, ours: usize) -> Result<DetachedRow> {
        let mut row = self.ours.copy_row(ours)?;
        if !self.is_plain {
            // The bits that belong to no field stay where they are
            let data = std::mem::take(&mut row.data);
            row.data = resized(&data, self.new_layout.row_size);
            let zeroes = vec![0; self.new_layout.row_size as usize];
            for (field, old) in self.new_layout.fields.iter().zip(&self.map.older) {
                match old.and_then(|old| self.ours_for_old[old]) {
                    Some(ours) => field.copy_from(&mut row.data, &self.ours_layout.fields[ours], &data)?,
                    None => field.copy_from(&mut row.data, field, &zeroes)?,
                }
            }
            for (field, value) in &self.defaults {
                self.new_layout.fields[*field].write(&mut row.data, value)?;
            }
        }
        for Remap { field, from, to } in &self.remaps {
            let field = &self.new_layout.fields[*field];
            if same_value(&field.read(&row.data)?, from) {
                field.write(&mut row.data, to)?;
            }
        }
        Ok(row)
    }

    /// Puts what the project changed into a row of the newer version, and gives what the game changed too.
    fn change_row(&self, row: &mut DetachedRow, ours: usize, old: usize, new: usize) -> Result<Vec<FieldConflict>> {
        row.name.clone_from(&self.ours.rows()[ours].name);
        let (ours_row, old_row, new_row) =
            (self.ours.row_data(ours)?, self.old.row_data(old)?, self.new.row_data(new)?);
        let mut conflicts = Vec::new();
        for (field, old) in self.new_layout.fields.iter().zip(&self.map.older) {
            let Some((old, ours)) = old.and_then(|old| Some((old, self.ours_for_old[old]?))) else { continue };
            let (old_field, ours_field) = (&self.old_layout.fields[old], &self.ours_layout.fields[ours]);
            if ours_field.is_same(ours_row, old_field, old_row)? {
                continue;
            }
            field.copy_from(&mut row.data, ours_field, ours_row)?;
            if !old_field.is_same(old_row, field, new_row)? && !ours_field.is_same(ours_row, field, new_row)? {
                conflicts.push(FieldConflict {
                    field: field.key.clone(),
                    ours: format(&ours_field.read(ours_row)?),
                    old: format(&old_field.read(old_row)?),
                    new: format(&field.read(new_row)?),
                });
            }
        }
        Ok(conflicts)
    }
}
