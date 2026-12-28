//! The patch for what differs from the game, or for chosen rows (`ParamDeltaExporter.cs`, `ParamRowGroups.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::Result;
use sb_params::{Column, Param, Row};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::patch::{DeltaState, FieldDelta, GroupDelta, ParamDelta, RowDelta};
use crate::bank::ParamDoc;
use crate::edit_core::{group_equals, row_groups};

/// Which rows of a param go into a patch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ExportRows {
    /// Those that differ from the game's.
    Modified,
    /// Those that are selected.
    #[default]
    Selected,
    All,
}

/// The rows by the ID and index that patches name them with, see [`position_of`](crate::edit_core::position_of). When an ID is in several places of the
/// param, a later row takes the key of an earlier one, but not its place in the order (`BuildPositionMap`).
pub fn position_map(param: &Param) -> IndexMap<(i32, i32), usize> {
    positions(param.rows().iter().map(|row| row.id))
}

pub(super) fn positions(ids: impl Iterator<Item = i32>) -> IndexMap<(i32, i32), usize> {
    let (mut last, mut place) = (0, 0);
    let key = |id| {
        place = if id == last { place + 1 } else { 0 };
        last = id;
        (id, place)
    };
    ids.map(key).zip(0..).collect()
}

/// A param can't have as many rows as an `i32` can count.
fn as_index(place: usize) -> i32 {
    i32::try_from(place).unwrap_or(i32::MAX)
}

/// Writes rows of a param as a patch holds them.
pub struct RowWriter<'a> {
    param: &'a Param,
    columns: Vec<(&'a Column, Arc<str>)>,
}

impl<'a> RowWriter<'a> {
    pub fn new(param: &'a Param) -> Self {
        let named = |column: &'a Column| Some((column, Arc::from(param.field(column)?.internal_name.as_str())));
        Self { param, columns: param.columns().iter().filter_map(named).collect() }
    }

    /// With every field, as an added one.
    fn whole(&self, row: usize, index: i32) -> Result<RowDelta> {
        let field = |(column, name): &(&Column, Arc<str>)| {
            Ok(FieldDelta { field: name.clone(), value: self.param.value(row, column)?.to_string() })
        };
        let Row { id, name, .. } = &self.param.rows()[row];
        let name = Some(name.clone().unwrap_or_default());
        let fields = self.columns.iter().map(field).collect::<Result<_>>()?;
        Ok(RowDelta { id: *id, index, name, fields, state: DeltaState::Added })
    }

    /// All rows with an ID with every field (`SerializeGroup`). `rows` are their indices.
    pub fn group(&self, id: i32, rows: &[usize], state: DeltaState) -> Result<GroupDelta> {
        let rows = rows.iter().enumerate().map(|(at, row)| self.whole(*row, as_index(at)));
        Ok(GroupDelta { id, state, rows: rows.collect::<Result<_>>()? })
    }

    /// The fields whose text isn't that of the game's row. One that the game's version doesn't have is left out.
    fn changed(&self, row: usize, vanilla: &VanillaRows, vanilla_row: usize) -> Result<Vec<FieldDelta>> {
        let mut fields = Vec::new();
        if self.param.row_data(row)? == vanilla.param.row_data(vanilla_row)? {
            return Ok(fields);
        }
        for (column, name) in &self.columns {
            let Some(theirs) = vanilla.columns.get(name.as_ref()) else { continue };
            let value = self.param.value(row, column)?.to_string();
            if value != vanilla.param.value(vanilla_row, theirs)?.to_string() {
                fields.push(FieldDelta { field: name.clone(), value });
            }
        }
        Ok(fields)
    }
}

struct VanillaRows<'a> {
    param: &'a Param,
    /// The first with each name.
    columns: HashMap<&'a str, &'a Column>,
}

impl<'a> VanillaRows<'a> {
    fn new(param: &'a Param) -> Self {
        let mut columns = HashMap::new();
        for column in param.columns() {
            if let Some(field) = param.field(column) {
                columns.entry(field.internal_name.as_str()).or_insert(column);
            }
        }
        Self { param, columns }
    }
}

/// The groups that differ from those of another param, sorted by ID (`DiffGroups`).
pub fn diff_groups(param: &Param, baseline: &Param) -> Result<Vec<GroupDelta>> {
    let writer = RowWriter::new(param);
    let (ours, theirs) = (row_groups(param), row_groups(baseline));
    let mut groups = Vec::new();
    for (id, rows) in &ours {
        match theirs.get(id) {
            None => groups.push(writer.group(*id, rows, DeltaState::Added)?),
            Some(old) if !group_equals(param, rows, baseline, old) => {
                groups.push(writer.group(*id, rows, DeltaState::Modified)?);
            }
            Some(_) => {}
        }
    }
    let deleted = theirs.keys().filter(|id| !ours.contains_key(*id));
    groups.extend(deleted.map(|id| GroupDelta { id: *id, state: DeltaState::Deleted, rows: Vec::new() }));
    groups.sort_by_key(|group| group.id);
    Ok(groups)
}

/// The groups with these IDs, or all, whether they differ or not.
fn whole_groups(param: &Param, vanilla: &Param, ids: Option<&HashSet<i32>>) -> Result<Vec<GroupDelta>> {
    let writer = RowWriter::new(param);
    let known: HashSet<_> = vanilla.rows().iter().map(|row| row.id).collect();
    let state = |id: &i32| if known.contains(id) { DeltaState::Modified } else { DeltaState::Added };
    let groups = row_groups(param).into_iter().filter(|(id, _)| ids.is_none_or(|ids| ids.contains(id)));
    groups.map(|(id, rows)| writer.group(id, &rows, state(&id))).collect()
}

/// The rows that differ from the game's row with the same ID and index, and those that only one of the two has.
pub(crate) fn changed_rows(param: &Param, vanilla: &Param) -> Result<Vec<RowDelta>> {
    let (writer, columns) = (RowWriter::new(param), VanillaRows::new(vanilla));
    let (ours, theirs) = (position_map(param), position_map(vanilla));
    let mut rows = Vec::new();
    for ((id, index), row) in &ours {
        let Some(vanilla_row) = theirs.get(&(*id, *index)) else {
            rows.push(writer.whole(*row, *index)?);
            continue;
        };
        let fields = writer.changed(*row, &columns, *vanilla_row)?;
        if !fields.is_empty() {
            let name = param.rows()[*row].name.clone();
            rows.push(RowDelta { id: *id, index: *index, name, fields, state: DeltaState::Modified });
        }
    }
    let deleted = theirs.iter().filter(|(key, _)| !ours.contains_key(*key));
    rows.extend(deleted.map(|((id, index), row)| {
        let name = vanilla.rows()[*row].name.clone();
        RowDelta { id: *id, index: *index, name, fields: Vec::new(), state: DeltaState::Deleted }
    }));
    Ok(rows)
}

/// Rows with every field, as added ones: those with these ids, or all.
fn whole_rows(doc: &ParamDoc, selected: Option<&HashSet<u32>>) -> Result<Vec<RowDelta>> {
    let writer = RowWriter::new(doc.param());
    let rows = position_map(doc.param()).into_iter();
    let rows = rows.filter(|(_, row)| selected.is_none_or(|selected| selected.contains(&doc.row_uid(*row))));
    rows.map(|((_, index), row)| writer.whole(row, index)).collect()
}

/// What a patch holds of a param. `selected` are the ids of the rows for [`ExportRows::Selected`]; of a table param it takes
/// their whole groups.
pub fn export_param(
    doc: &ParamDoc,
    vanilla: &Param,
    is_table: bool,
    which: ExportRows,
    selected: &HashSet<u32>,
) -> Result<ParamDelta> {
    let param = doc.param();
    let chosen = (which == ExportRows::Selected).then_some(selected);
    let (mut rows, mut groups) = (Vec::new(), Vec::new());
    match (is_table, which) {
        (true, ExportRows::Modified) => groups = diff_groups(param, vanilla)?,
        (true, _) => {
            let id_of = |uid: &u32| doc.index(*uid).map(|row| param.rows()[row].id);
            let ids = chosen.map(|rows| rows.iter().filter_map(id_of).collect());
            groups = whole_groups(param, vanilla, ids.as_ref())?;
        }
        (false, ExportRows::Modified) => rows = changed_rows(param, vanilla)?,
        (false, _) => rows = whole_rows(doc, chosen)?,
    }
    Ok(ParamDelta { name: doc.name.clone(), rows, groups })
}
