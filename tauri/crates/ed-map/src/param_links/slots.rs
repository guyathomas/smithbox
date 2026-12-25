//! `RandomAppearParam`: for which of the hundred numbers that a session draws a map object is there (`RandomAppearPanel`).

use ed_param::bank::{ParamBanks, ParamDoc};
use ed_param::edit_core::{FieldEdit, IfTaken, InsertRows, NewNames, ParamField, Place, SetFields, HISTORY};
use sb_contract::{AppError, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_params::{Column, Param, Value};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::active_row;
use crate::placement_rules::variations::SLOTS;

const ALL: u128 = (1 << SLOTS) - 1;

/// A row by its ID and its name, which can be empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct NamedRow {
    pub id: i32,
    pub name: String,
}

/// The slots of a row, and the row with the others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RandomSlots {
    pub docs: Vec<DocId>,
    pub param: String,
    /// The unique id of the row.
    pub row: u32,
    pub id: i32,
    pub slots: Vec<bool>,
    /// How many rows have its ID. The game uses the first of them.
    pub same_id: u32,
    /// The first row with exactly the slots that this one doesn't have.
    pub other_half: Option<NamedRow>,
    /// The next ID that no row has.
    pub free_id: i32,
}

/// The columns of the slots in their order. `None` unless the param has all of them.
fn columns(param: &Param) -> Option<Vec<Column>> {
    let mut found = [None; SLOTS];
    for column in param.columns().iter().filter(|column| column.bit_size() == Some(1)) {
        let name = &param.field(column)?.internal_name;
        let slot = name.split_at_checked(4).filter(|(start, _)| start.eq_ignore_ascii_case("slot"));
        let slot = slot.and_then(|(_, number)| number.parse::<usize>().ok()).filter(|slot| *slot < SLOTS);
        if let Some(slot) = slot {
            found[slot].get_or_insert(*column);
        }
    }
    found.into_iter().collect()
}

/// A bit for each slot that is set.
fn mask(param: &Param, index: usize, columns: &[Column]) -> u128 {
    let is_set =
        |column: &Column| param.value(index, column).and_then(|value| value.to_i32()).is_ok_and(|bit| bit != 0);
    let bits = (0..).zip(columns).filter(|(_, column)| is_set(column));
    bits.fold(0, |mask, (slot, _): (u32, _)| mask | 1 << slot)
}

fn has(mask: u128, slot: usize) -> bool {
    mask >> slot & 1 == 1
}

/// Of the row that is active in a view. `None` for a param without slots.
pub(super) fn slots_of(project: &Project, view: u32) -> Result<Option<RandomSlots>> {
    let Some((doc, index)) = active_row(project, view)? else { return Ok(None) };
    let param = doc.param();
    let Some(columns) = columns(param) else { return Ok(None) };
    let own = mask(param, index, &columns);
    let id = param.rows()[index].id;
    let other = (0..param.rows().len()).find(|other| mask(param, *other, &columns) == !own & ALL);
    let named = |index: usize| {
        let row = &param.rows()[index];
        NamedRow { id: row.id, name: row.name.clone().unwrap_or_default() }
    };
    Ok(Some(RandomSlots {
        docs: vec![doc.id],
        param: doc.name.clone(),
        row: doc.row_uid(index),
        id,
        slots: (0..SLOTS).map(|slot| has(own, slot)).collect(),
        same_id: doc.rows_with_id(id).len() as u32,
        other_half: other.map(named),
        free_id: (id.saturating_add(1).max(0)..=i32::MAX).find(|id| !param.contains_row(*id)).unwrap_or(i32::MAX),
    }))
}

/// What to do with the slots of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum SlotChange {
    /// Sets or clears one.
    One {
        slot: u32,
        on: bool,
    },
    All,
    None,
    /// The set ones are cleared and the others set.
    Invert,
}

fn row_with_slots(project: &Project, row: u32) -> Result<(&ParamDoc, usize, Vec<Column>)> {
    let gone = || AppError::not_found("The row isn't there any more");
    let (doc, index) = project.parts.get::<ParamBanks>()?.find(row).ok_or_else(gone)?;
    let columns = columns(doc.param()).ok_or_else(|| AppError::invalid("The param has no random appear slots"))?;
    Ok((doc, index, columns))
}

/// Changes the slots of a row in one step.
pub(super) fn change(project: &mut Project, row: u32, change: SlotChange) -> Result<()> {
    project.take_back()?;
    let words = project.shared.get::<Localization>();
    let (doc, index, columns) = row_with_slots(project, row)?;
    let old = mask(doc.param(), index, &columns);
    let (new, name) = match change {
        SlotChange::One { slot, .. } if slot as usize >= SLOTS => {
            return Err(AppError::invalid(format!("There is no slot {slot}")));
        }
        SlotChange::One { slot, on } => {
            let bit = 1 << slot;
            (if on { old | bit } else { old & !bit }, words.format("PARAM_RandomAppear_Edit_Slot", &[&slot]))
        }
        SlotChange::All => (ALL, words.get("PARAM_RandomAppear_All").to_owned()),
        SlotChange::None => (0, words.get("PARAM_RandomAppear_None").to_owned()),
        SlotChange::Invert => (!old & ALL, words.get("PARAM_RandomAppear_Invert").to_owned()),
    };
    let changed = (0..).zip(&columns).filter(|(slot, _)| has(old, *slot) != has(new, *slot));
    let edit = |(slot, column): (usize, &Column)| {
        Ok(FieldEdit { row, field: ParamField::Column(*column), value: bit(column, has(new, slot))? })
    };
    let edits = changed.map(edit).collect::<Result<Vec<_>>>()?;
    if let Some(action) = SetFields::new(project, edits)? {
        project.execute(HISTORY, Box::new(action.described(Description::new(name))))?;
    }
    Ok(())
}

fn bit(column: &Column, on: bool) -> Result<Value> {
    Ok(column.parse_value(if on { "1" } else { "0" })?)
}

/// Whether the param of a row has another one with this ID.
pub(super) fn is_taken(project: &Project, row: u32, id: i32) -> Result<bool> {
    Ok(row_with_slots(project, row)?.0.param().contains_row(id))
}

/// Adds a copy of a row that has exactly the other slots, and selects it in the view.
pub(super) fn add_other_half(project: &mut Project, view: u32, row: u32, id: i32) -> Result<()> {
    project.take_back()?;
    let words = project.shared.get::<Localization>();
    let (doc, index, columns) = row_with_slots(project, row)?;
    let param = doc.param();
    if id < 0 || param.contains_row(id) {
        return Err(AppError::refused(words.format("PARAM_RandomAppear_Make_Complement_Taken_TT", &[&id])));
    }
    let own = mask(param, index, &columns);
    let mut new = param.copy_row(index)?;
    new.name = Some(words.format("PARAM_RandomAppear_Complement_Name", &[&new.id]));
    new.id = id;
    for (slot, column) in columns.iter().enumerate() {
        column.write(&mut new.data, param.big_endian, &bit(column, !has(own, slot))?)?;
    }
    let add = InsertRows::new(doc.id, vec![new], Place::ById(IfTaken::Next(1)), NewNames::Keep).selected_in(view);
    project.execute(HISTORY, Box::new(add)).map(drop)
}
