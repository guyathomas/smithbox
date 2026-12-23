//! Params in which rows can share an ID (`ParamRowGroups.cs`). What it does with delta patches goes with those.

use std::collections::HashMap;

use indexmap::IndexMap;
use sb_params::Param;

use crate::assets::ParamAssets;

/// Whether the rows with one ID are one group, which is compared and merged as a whole (`Table Params.json`).
pub fn is_table_param(assets: &ParamAssets, name: &str) -> bool {
    assets.table_params.contains(name)
}

/// The indices of the rows of each ID, in the order of the param.
pub fn row_groups(param: &Param) -> IndexMap<i32, Vec<usize>> {
    let mut groups: IndexMap<i32, Vec<usize>> = IndexMap::new();
    for (index, row) in param.rows().iter().enumerate() {
        groups.entry(row.id).or_default().push(index);
    }
    groups
}

/// The same rows in the same order. Names don't count.
pub fn group_equals(param: &Param, rows: &[usize], other: &Param, other_rows: &[usize]) -> bool {
    rows.len() == other_rows.len()
        && rows.iter().zip(other_rows).all(|(a, b)| match (param.row_data(*a), other.row_data(*b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        })
}

/// Where a new ID goes: before the first row with a greater one.
pub fn sorted_index(param: &Param, id: i32) -> usize {
    param.rows().iter().position(|row| row.id > id).unwrap_or(param.rows().len())
}

/// The place of each row that names it in delta patches: how many rows with its ID are directly before it. In a param that
/// begins with ID 0 those rows count from 1, because C# always did and the patches have it.
pub fn position_of(param: &Param) -> Vec<(i32, usize)> {
    let (mut last, mut place) = (0, 0);
    let next = |row: &sb_params::Row| {
        place = if row.id == last { place + 1 } else { 0 };
        last = row.id;
        (row.id, place)
    };
    param.rows().iter().map(next).collect()
}

/// The first row at such a place.
pub fn row_at_position(param: &Param, id: i32, place: usize) -> Option<usize> {
    position_of(param).iter().position(|found| *found == (id, place))
}

/// Where a row goes that shall have this place: before the one that has it now, behind the last row with its ID, or by the
/// order of a new ID (`InsertRowAtPosition`).
pub fn group_index(param: &Param, id: i32, place: usize) -> usize {
    let rows: HashMap<usize, usize> =
        param.rows().iter().enumerate().filter(|(_, row)| row.id == id).map(|(index, _)| index).enumerate().collect();
    let Some(last) = rows.len().checked_sub(1).and_then(|last| rows.get(&last)) else {
        return sorted_index(param, id);
    };
    let is_from_one = id == 0 && param.rows().first().is_some_and(|row| row.id == 0);
    let place = place.checked_sub(usize::from(is_from_one));
    place.and_then(|place| rows.get(&place)).copied().unwrap_or(last + 1)
}
