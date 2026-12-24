//! Finding again what was found (`GparamQueryRunner.TryResolve`).

use crate::gparam_core::{GparamDoc, ValueRow};

/// A group or field of a file. The id is only known when the file was open.
#[derive(Debug, Clone)]
pub(crate) struct Spot {
    pub id: Option<u32>,
    pub key: String,
    pub index: usize,
}

/// Where something is that was found: a group, a field or a value.
#[derive(Debug, Clone)]
pub(crate) struct Spots {
    pub group: Spot,
    pub field: Option<Spot>,
    pub row: Option<RowSpot>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct RowSpot {
    pub id: Option<u32>,
    pub index: usize,
    /// An ID has one value for each time, so both of them say which one it is.
    pub value_id: i32,
    pub time_of_day: f32,
}

impl RowSpot {
    pub fn new(id: Option<u32>, index: usize, row: &ValueRow) -> Self {
        Self { id, index, value_id: row.id, time_of_day: row.time_of_day }
    }
}

/// The same as ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Resolved {
    pub group: u32,
    pub field: Option<u32>,
    pub row: Option<u32>,
}

impl Spots {
    /// `None` when it isn't there any more.
    pub fn resolve(&self, doc: &GparamDoc) -> Option<Resolved> {
        let has_key = |id: u32| doc.group(id).is_some_and(|group| group.key == self.group.key);
        let group = find(doc.groups(), self.group.id, self.group.index, has_key)?;
        let Some(spot) = &self.field else { return Some(Resolved { group, field: None, row: None }) };
        let has_key = |id: u32| doc.field(id).is_some_and(|field| field.key == spot.key);
        let field = find(&doc.group(group)?.fields, spot.id, spot.index, has_key)?;
        let Some(spot) = &self.row else { return Some(Resolved { group, field: Some(field), row: None }) };
        let is_same = |id: u32| {
            let time = |time: f32| if time.is_nan() { None } else { Some(time) };
            doc.row(id).is_some_and(|row| row.id == spot.value_id && time(row.time_of_day) == time(spot.time_of_day))
        };
        let row = find(&doc.field(field)?.rows, spot.id, spot.index, is_same)?;
        Some(Resolved { group, field: Some(field), row: Some(row) })
    }
}

/// The object itself while it is there. Otherwise the first one that fits, but rather the one at the place where it was found.
fn find(ids: &[u32], id: Option<u32>, index: usize, fits: impl Fn(u32) -> bool) -> Option<u32> {
    if let Some(id) = id.filter(|id| ids.contains(id)) {
        return Some(id);
    }
    let at_place = ids.get(index).copied().filter(|id| fits(*id));
    at_place.or_else(|| ids.iter().copied().find(|id| fits(*id)))
}
