use std::collections::{HashMap, HashSet};

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_params::{DetachedRow, Param};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::fields::{swap, FieldEdit, Put, SetFields};
use super::text;
use super::values::ParamField;
use super::views::ParamViews;
use crate::bank::{ParamBanks, ParamDoc};

/// Makes a param the same as the game's (`ResetParamToVanillaAction.cs`): changed rows get their values back and keep their
/// name, added ones go, deleted ones come back, and all are in the game's order. The n-th row with an ID is the n-th with it
/// in the game's.
pub struct ResetToVanilla {
    doc: DocId,
    changed: Vec<(u32, Put)>,
    removed: Vec<u32>,
    /// While they aren't in the param.
    removed_rows: Vec<(usize, u32, DetachedRow)>,
    restored: Vec<(u32, DetachedRow)>,
    order: Vec<u32>,
    old_order: Vec<u32>,
    description: Description,
}

/// What a reset does, for the question before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct ResetCounts {
    pub changed: usize,
    pub removed: usize,
    pub restored: usize,
}

/// Whether the rows of the two mean the same, byte for byte.
fn same_rows(param: &Param, vanilla: &Param) -> bool {
    param.applied_paramdef().is_some()
        && param.param_type == vanilla.param_type
        && param.row_size() == vanilla.row_size()
        && param.big_endian == vanilla.big_endian
        && param.columns() == vanilla.columns()
}

impl ResetToVanilla {
    /// `None` when it is like the game's already. `Refused` when the game doesn't have it, or in another version.
    pub fn new(project: &Project, doc: &ParamDoc) -> Result<Option<Self>> {
        let words = project.shared.get::<Localization>();
        let refused = |key: &str| AppError::refused(words.get(key));
        let vanilla = project.parts.get::<ParamBanks>()?.vanilla.get(&doc.name);
        let vanilla =
            vanilla.ok_or_else(|| refused("PARAM_ParamWindow_Context_Action_Reset_To_Vanilla_No_Vanilla_TT"))?.param();
        let param = doc.param();
        if !same_rows(param, vanilla) {
            return Err(refused("PARAM_ParamWindow_Context_Action_Reset_To_Vanilla_Incompatible_TT"));
        }
        let mut by_id: HashMap<i32, std::collections::VecDeque<usize>> = HashMap::new();
        for (index, row) in param.rows().iter().enumerate() {
            by_id.entry(row.id).or_default().push_back(index);
        }
        let mut kept = HashSet::new();
        let (mut changed, mut restored, mut order) = (Vec::new(), Vec::new(), Vec::with_capacity(vanilla.rows().len()));
        for (index, row) in vanilla.rows().iter().enumerate() {
            let Some(ours) = by_id.get_mut(&row.id).and_then(|indices| indices.pop_front()) else {
                let uid = project.new_id();
                restored.push((uid, vanilla.copy_row(index)?));
                order.push(uid);
                continue;
            };
            let uid = doc.row_uid(ours);
            let data = vanilla.row_data(index)?;
            if param.row_data(ours)? != data {
                changed.push((uid, Put::Bytes(0..data.len(), data.to_vec())));
            }
            kept.insert(uid);
            order.push(uid);
        }
        let removed: Vec<_> = doc.rows().iter().copied().filter(|row| !kept.contains(row)).collect();
        if changed.is_empty() && order == doc.rows() {
            return Ok(None);
        }
        let description = Description::new(text(project, "PARAM_Action_Name_Reset_Param"));
        let (removed_rows, old_order) = (Vec::new(), Vec::new());
        Ok(Some(Self { doc: doc.id, changed, removed, removed_rows, restored, order, old_order, description }))
    }

    pub fn counts(&self) -> ResetCounts {
        let Self { changed, removed, restored, .. } = self;
        ResetCounts { changed: changed.len(), removed: removed.len(), restored: restored.len() }
    }

    fn changes(&self) -> Changes {
        Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None }
    }
}

impl Action for ResetToVanilla {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        let old_order = doc.doc().rows().to_vec();
        let restored: HashSet<_> = self.restored.iter().map(|(uid, _)| uid).collect();
        let before = self.order.iter().filter(|row| !restored.contains(row)).chain(&self.removed);
        let mut expected: Vec<_> = before.copied().collect();
        let mut found = old_order.clone();
        expected.sort_unstable();
        found.sort_unstable();
        if expected != found {
            return Err(AppError::conflict("The rows aren't those it was made for"));
        }
        self.removed_rows = doc.remove(&self.removed)?;
        for (row, put) in &mut self.changed {
            *put = swap(&mut doc, *row, put)?;
        }
        let first = doc.doc().rows().len();
        let rows = self.restored.iter().enumerate().map(|(at, (uid, row))| (first + at, *uid, row.clone()));
        doc.insert(rows.collect())?;
        doc.reorder(&self.order)?;
        self.old_order = old_order;
        ParamViews::deselect(project, &self.removed_rows);
        Ok(self.changes())
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        if doc.doc().rows() != self.order {
            return Err(AppError::conflict("The rows aren't those it left"));
        }
        let restored: Vec<_> = self.restored.iter().map(|(uid, _)| *uid).collect();
        let gone = doc.remove(&restored)?;
        for (row, put) in &mut self.changed {
            *put = swap(&mut doc, *row, put)?;
        }
        let first = doc.doc().rows().len();
        let rows = std::mem::take(&mut self.removed_rows).into_iter().enumerate();
        doc.insert(rows.map(|(at, (_, uid, row))| (first + at, uid, row)).collect())?;
        doc.reorder(&self.old_order)?;
        ParamViews::deselect(project, &gone);
        Ok(self.changes())
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Gives rows the values of the game's, and leaves their names (`ParamRowOperations.SetRowToDefault`). A row the game
/// doesn't have as often is compared with the first one with its ID; one it doesn't have at all stays. `None` when that
/// changes nothing.
pub fn reset_rows(project: &Project, doc: &ParamDoc, rows: &[u32]) -> Result<Option<SetFields>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let Some(vanilla) = banks.vanilla.get(&doc.name) else { return Ok(None) };
    let param = doc.param();
    let is_same = same_rows(param, vanilla.param());
    let (mut whole, mut single) = (Vec::new(), Vec::new());
    for row in rows {
        let Some(index) = doc.index(*row) else { continue };
        let first = vanilla.rows_with_id(param.rows()[index].id).next();
        let Some(other) = banks.vanilla_row(*row).map(|(_, index)| index).or(first) else { continue };
        if is_same {
            let data = vanilla.param().row_data(other)?;
            if data != param.row_data(index)? {
                whole.push((*row, Put::Bytes(0..data.len(), data.to_vec())));
            }
            continue;
        }
        for column in param.columns() {
            let field = ParamField::Column(*column);
            let theirs = match same_field(param, vanilla.param(), &field) {
                Some(theirs) => theirs.value(vanilla.param(), other)?,
                None => continue,
            };
            let ours = field.value(param, index)?;
            if std::mem::discriminant(&ours) == std::mem::discriminant(&theirs) && ours != theirs {
                single.push(FieldEdit { row: *row, field, value: theirs });
            }
        }
    }
    match is_same {
        true => SetFields::of_puts(project, whole),
        false => SetFields::new(project, single),
    }
}

/// By the paramdef when both have the same, or else by the name.
fn same_field(param: &Param, other: &Param, field: &ParamField) -> Option<ParamField> {
    match (field, param.applied_paramdef(), other.applied_paramdef()) {
        (ParamField::Column(column), Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b) => {
            ParamField::at(other, column.field_index())
        }
        _ => ParamField::of(other, field.name(param)),
    }
}
