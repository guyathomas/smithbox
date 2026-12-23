//! What differs between two banks. A row differs when no row with its ID in the other bank has the same bytes; its name
//! doesn't count (`ParamBank.ComputeParamDiff`, `ParamVanillaStatus.cs`).
//!
//! C# compares an ID beyond the last one of the other bank with the rows of the ID before, when it is there twice, and
//! calls the rows with ID -1 changed when they are the first. Neither is done here.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{DocId, Result, TaskContext, VanillaStatus};

use super::{ParamBanks, ParamDoc};

/// With whose rows those of a param are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Against {
    Project,
    Vanilla,
}

/// The rows of a param that differ from those of another, with the state of both.
#[derive(Debug, Default)]
pub(super) struct DiffCache(Mutex<HashMap<(DocId, DocId), Entry>>);

#[derive(Debug)]
struct Entry {
    changes: (u64, u64),
    rows: Arc<HashSet<u32>>,
}

impl DiffCache {
    fn get(&self, doc: &ParamDoc, other: &ParamDoc) -> Option<Arc<HashSet<u32>>> {
        let cache = self.0.lock();
        let entry = cache.get(&(doc.id, other.id))?;
        (entry.changes == (doc.changes(), other.changes())).then(|| entry.rows.clone())
    }

    fn put(&self, doc: &ParamDoc, other: &ParamDoc, rows: Arc<HashSet<u32>>) {
        let entry = Entry { changes: (doc.changes(), other.changes()), rows };
        self.0.lock().insert((doc.id, other.id), entry);
    }

    fn get_or_compute(&self, doc: &ParamDoc, other: &ParamDoc) -> Arc<HashSet<u32>> {
        self.get(doc, other).unwrap_or_else(|| {
            let rows = Arc::new(changed_rows(doc, other));
            self.put(doc, other, rows.clone());
            rows
        })
    }
}

fn changed_rows(doc: &ParamDoc, other: &ParamDoc) -> HashSet<u32> {
    if !same_layout(doc, other) {
        return doc.rows().iter().copied().collect();
    }
    let changed = (0..doc.rows().len()).filter(|index| is_changed(doc, *index, other));
    changed.map(|index| doc.row_uid(index)).collect()
}

fn same_layout(doc: &ParamDoc, other: &ParamDoc) -> bool {
    match (doc.param().applied_paramdef(), other.param().applied_paramdef()) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.param_type == b.param_type && a.data_version == b.data_version,
        _ => false,
    }
}

fn is_changed(doc: &ParamDoc, index: usize, other: &ParamDoc) -> bool {
    let mut same = other.rows_with_id(doc.param().rows()[index].id);
    !same.any(|other_index| doc.param().rows_equal(index, other.param(), other_index).unwrap_or(false))
}

impl ParamBanks {
    fn counterpart(&self, doc: &ParamDoc, against: Against) -> Option<&ParamDoc> {
        let bank = match against {
            Against::Project => &self.primary,
            Against::Vanilla => &self.vanilla,
        };
        bank.get(&doc.name).filter(|other| other.id != doc.id)
    }

    /// The rows of a param, of whatever bank, that differ. Of a param of the game against the project, that is what the
    /// project changed or removed. Empty when the other bank doesn't have the param.
    ///
    /// Always of the current state. It is kept until one of the two changes; the first time takes about a millisecond for
    /// each megabyte of rows. See [`refresh_diffs`](Self::refresh_diffs).
    pub fn changed_rows(&self, doc: DocId, against: Against) -> Arc<HashSet<u32>> {
        let doc = self.doc(doc);
        let other = doc.and_then(|doc| self.counterpart(doc, against));
        doc.zip(other).map(|(doc, other)| self.diffs.get_or_compute(doc, other)).unwrap_or_default()
    }

    /// How a row compares with the game's: `Added` when the game has none with its ID. `None` when the game doesn't have
    /// the param.
    pub fn status(&self, row: u32) -> VanillaStatus {
        let Some((doc, index)) = self.find(row) else { return VanillaStatus::None };
        let Some(vanilla) = self.counterpart(doc, Against::Vanilla) else { return VanillaStatus::None };
        if vanilla.rows_with_id(doc.param().rows()[index].id).len() == 0 {
            return VanillaStatus::Added;
        }
        let known = self.diffs.get(doc, vanilla).map(|rows| rows.contains(&row));
        match known.unwrap_or_else(|| !same_layout(doc, vanilla) || is_changed(doc, index, vanilla)) {
            true => VanillaStatus::Modified,
            false => VanillaStatus::Unchanged,
        }
    }

    /// The game's row to show beside one: with the same ID, and the same place among the rows with it.
    pub fn vanilla_row(&self, row: u32) -> Option<(&ParamDoc, usize)> {
        let (doc, index) = self.find(row)?;
        let vanilla = self.counterpart(doc, Against::Vanilla)?;
        let index = vanilla.rows_with_id(doc.param().rows()[index].id).nth(doc.occurrence(index))?;
        Some((vanilla, index))
    }

    /// How a field of a row compares with that of [`vanilla_row`](Self::vanilla_row). `field` is the index of the field in
    /// the paramdef (`Column::field_index`), because names repeat and the game's file can be of another version, with other
    /// columns. `None` when there is nothing to compare with.
    pub fn field_status(&self, row: u32, field: usize) -> VanillaStatus {
        let Some((doc, index)) = self.find(row) else { return VanillaStatus::None };
        if self.counterpart(doc, Against::Vanilla).is_none() {
            return VanillaStatus::None;
        }
        let Some((vanilla, other)) = self.vanilla_row(row) else { return VanillaStatus::Added };
        let value = |doc: &ParamDoc, index: usize| {
            let column = doc.param().columns().iter().find(|column| column.field_index() == field)?;
            doc.param().value(index, column).ok()
        };
        match (value(doc, index), value(vanilla, other)) {
            (Some(ours), Some(theirs)) if ours == theirs => VanillaStatus::Unchanged,
            (Some(_), Some(_)) => VanillaStatus::Modified,
            _ => VanillaStatus::None,
        }
    }

    /// Whether a field has another value than the game's.
    pub fn field_differs(&self, row: u32, field: usize) -> bool {
        self.field_status(row, field) == VanillaStatus::Modified
    }

    /// Compares params with the game's outside of any lock, so that [`changed_rows`](Self::changed_rows) has the answer
    /// ready. Nothing needs it to be right; it is for many params at once.
    pub fn refresh_diffs(cx: &TaskContext, docs: &[DocId]) -> Result<()> {
        let pairs = cx.read(|project| {
            let banks = project.parts.get::<Self>()?;
            let pair = |doc: &DocId| {
                let doc = banks.doc(*doc)?;
                Some((doc.clone(), banks.counterpart(doc, Against::Vanilla)?.clone()))
            };
            Ok(docs.iter().filter_map(pair).collect::<Vec<_>>())
        })?;
        for (doc, vanilla) in pairs {
            cx.check()?;
            let rows = Arc::new(changed_rows(&doc, &vanilla));
            cx.read(|project| {
                project.parts.get::<Self>()?.diffs.put(&doc, &vanilla, rows);
                Ok(())
            })?;
        }
        Ok(())
    }
}
