//! Patches from before groups existed hold table params as rows, numbered in the project they came from.

use std::collections::HashSet;

use indexmap::IndexMap;
use sb_contract::Result;
use sb_params::Param;

use super::export::RowWriter;
use super::patch::{DeltaState, GroupDelta, ParamDelta, RowDelta};
use crate::edit_core::row_groups;

/// Makes whole groups of the rows of a table param, by applying them to the groups of the param they are for. A group that
/// is in the patch already counts more than rows with its ID (`ConvertPositionRows`).
pub fn convert_position_rows(delta: &ParamDelta, param: &Param) -> Result<ParamDelta> {
    let mut groups = delta.groups.clone();
    if !delta.rows.is_empty() {
        let known: HashSet<_> = delta.groups.iter().map(|group| group.id).collect();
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
    }
    Ok(ParamDelta { name: delta.name.clone(), rows: Vec::new(), groups })
}

/// `first` is the index that the first row of the group has. All indices are those of the group as it was, so that no
/// change moves the next one to another row.
fn apply(id: i32, mut base: Vec<RowDelta>, deltas: &[&RowDelta], first: i64) -> GroupDelta {
    let mut deleted = vec![false; base.len()];
    // By the row they go before
    let mut added = vec![Vec::new(); base.len() + 1];
    for delta in deltas {
        let at = usize::try_from(i64::from(delta.index) - first).ok().filter(|at| *at < base.len());
        match (delta.state, at) {
            (DeltaState::Deleted, Some(at)) => deleted[at] = true,
            (DeltaState::Deleted, None) => {}
            (DeltaState::Modified, Some(at)) => base[at].merge(delta),
            // Older exports wrote rows at the end of a group as modified
            (_, at) => {
                let mut row = base.get(at.unwrap_or(0)).cloned().unwrap_or_default();
                row.name = Some(String::new());
                row.merge(delta);
                added[at.unwrap_or(base.len())].push(row);
            }
        }
    }
    let was_there = !base.is_empty();
    let kept = base.into_iter().zip(deleted).map(|(row, is_deleted)| (!is_deleted).then_some(row));
    let rows = added.into_iter().zip(kept.chain([None])).flat_map(|(added, kept)| added.into_iter().chain(kept));
    let rows: Vec<_> =
        (0..).zip(rows).map(|(index, row)| RowDelta { id, index, state: DeltaState::Added, ..row }).collect();
    let state = match (rows.is_empty(), was_there) {
        (true, _) => DeltaState::Deleted,
        (false, true) => DeltaState::Modified,
        (false, false) => DeltaState::Added,
    };
    GroupDelta { id, state, rows }
}
