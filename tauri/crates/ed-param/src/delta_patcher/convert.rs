//! Patches from before groups existed hold table params as rows, numbered in the project they came from.

use std::borrow::Cow;
use std::collections::HashSet;
use std::rc::Rc;

use indexmap::IndexMap;
use sb_contract::Result;
use sb_params::Param;

use super::export::RowWriter;
use super::patch::{DeltaState, GroupDelta, ParamDelta, RowDelta};
use crate::edit_core::row_groups;

/// All rows that an ID shall have.
pub(super) struct WholeGroup<'a> {
    pub id: i32,
    pub state: DeltaState,
    pub rows: Vec<GroupRow<'a>>,
}

/// A row of a group. An added one is only made when it is needed: it has a text for every field, while the patch may have
/// none.
pub(super) enum GroupRow<'a> {
    /// Of a group that the patch has.
    Given(&'a RowDelta),
    /// Of the param, with the changes that the patch has for it.
    Own(Rc<RowDelta>),
    /// A copy of one of the param, but for what the patch has.
    Added(Rc<RowDelta>, &'a RowDelta),
}

impl GroupRow<'_> {
    pub fn delta(&self) -> Cow<'_, RowDelta> {
        match self {
            Self::Given(row) => Cow::Borrowed(row),
            Self::Own(row) => Cow::Borrowed(row),
            Self::Added(copied, delta) => {
                let mut row = RowDelta { name: Some(String::new()), ..RowDelta::clone(copied) };
                row.merge(delta);
                Cow::Owned(row)
            }
        }
    }
}

/// The groups of a patch for a table param, and those that its rows make of the param they are for. A group that is in the
/// patch already counts more than rows with its ID.
pub(super) fn whole_groups<'a>(delta: &'a ParamDelta, param: &Param) -> Result<Vec<WholeGroup<'a>>> {
    let mut groups = given_groups(delta);
    if delta.rows.is_empty() {
        return Ok(groups);
    }
    let known: HashSet<_> = groups.iter().map(|group| group.id).collect();
    let mut by_id: IndexMap<i32, Vec<&RowDelta>> = IndexMap::new();
    for row in delta.rows.iter().filter(|row| !known.contains(&row.id)) {
        by_id.entry(row.id).or_default().push(row);
    }
    let (writer, own) = (RowWriter::new(param), row_groups(param));
    for (id, rows) in by_id {
        let base = own.get(&id).map_or(&[][..], |rows| rows);
        let first = i64::from(id == 0 && param.rows().first().is_some_and(|row| row.id == 0));
        let base = writer.group(id, base, DeltaState::Added)?.rows;
        groups.push(apply(id, base, &rows, first));
    }
    groups.sort_by_key(|group| group.id);
    Ok(groups)
}

pub(super) fn given_groups(delta: &ParamDelta) -> Vec<WholeGroup<'_>> {
    let groups = delta.groups.iter().map(|group| WholeGroup {
        id: group.id,
        state: group.state,
        rows: group.rows.iter().map(GroupRow::Given).collect(),
    });
    groups.collect()
}

/// `first` is the index that the first row of the group has. All indices are those of the group as it was, so that no
/// change moves the next one to another row.
fn apply<'a>(id: i32, base: Vec<RowDelta>, deltas: &[&'a RowDelta], first: i64) -> WholeGroup<'a> {
    let mut base: Vec<_> = base.into_iter().map(Rc::new).collect();
    let mut deleted = vec![false; base.len()];
    // By the row they go before
    let mut added: Vec<_> = (0..=base.len()).map(|_| Vec::new()).collect();
    for delta in deltas {
        let at = usize::try_from(i64::from(delta.index) - first).ok().filter(|at| *at < base.len());
        match (delta.state, at) {
            (DeltaState::Deleted, Some(at)) => deleted[at] = true,
            (DeltaState::Deleted, None) => {}
            (DeltaState::Modified, Some(at)) => Rc::make_mut(&mut base[at]).merge(delta),
            // Older exports wrote rows at the end of a group as modified
            (_, at) => {
                let copied = base.get(at.unwrap_or(0)).cloned().unwrap_or_default();
                added[at.unwrap_or(base.len())].push(GroupRow::Added(copied, delta));
            }
        }
    }
    let was_there = !base.is_empty();
    let kept = base.into_iter().zip(deleted).map(|(row, is_deleted)| (!is_deleted).then_some(GroupRow::Own(row)));
    let rows = added.into_iter().zip(kept.chain([None])).flat_map(|(added, kept)| added.into_iter().chain(kept));
    let rows: Vec<_> = rows.collect();
    let state = match (rows.is_empty(), was_there) {
        (true, _) => DeltaState::Deleted,
        (false, true) => DeltaState::Modified,
        (false, false) => DeltaState::Added,
    };
    WholeGroup { id, state, rows }
}

/// Makes whole groups of the rows of a table param, by applying them to the groups of the param they are for
/// (`ConvertPositionRows`).
pub fn convert_position_rows(delta: &ParamDelta, param: &Param) -> Result<ParamDelta> {
    let group = |WholeGroup { id, state, rows }: WholeGroup| {
        let row = |(index, row): (i32, GroupRow)| match row {
            GroupRow::Given(row) => row.clone(),
            row => RowDelta { id, index, state: DeltaState::Added, ..row.delta().into_owned() },
        };
        GroupDelta { id, state, rows: (0..).zip(rows).map(row).collect() }
    };
    let groups = whole_groups(delta, param)?.into_iter().map(group).collect();
    Ok(ParamDelta { name: delta.name.clone(), rows: Vec::new(), groups })
}
