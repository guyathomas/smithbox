use std::collections::HashSet;
use std::ops::Range;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_params::paramdef::DefType;
use sb_params::{Column, Value};
use sb_settings::Localization;

use super::text;
use super::values::ParamField;
use crate::bank::{DocEdit, ParamBanks};

/// A new value for one field of one row, or of a stay param by its `uid`. The value has to be of the field's type, as
/// [`parse_field`](super::parse_field) gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldEdit {
    pub row: u32,
    pub field: ParamField,
    pub value: Value,
}

/// Sets fields, IDs and names (`PropertiesChangedAction.cs`), of rows in any params of the project.
pub struct SetFields {
    changes: Vec<Change>,
    docs: Vec<DocId>,
    description: Description,
}

/// Swapped with what is there, so that it always holds the other state.
struct Change {
    doc: DocId,
    row: u32,
    put: Put,
}

pub(super) enum Put {
    Id(i32),
    Name(Option<String>),
    Value(Column, Value),
    /// A part of the row as it was. A text can have more behind its end than reading and writing it keeps.
    Bytes(Range<usize>, Vec<u8>),
}

impl SetFields {
    /// Edits that change nothing are left out; `None` when none is left, so that there is no step to undo. An error, such as
    /// for a row that is gone, means that nothing can be done.
    pub fn new(project: &Project, edits: Vec<FieldEdit>) -> Result<Option<Self>> {
        let banks = project.parts.get::<ParamBanks>()?;
        let mut seen = HashSet::new();
        let mut changes = Vec::with_capacity(edits.len());
        let mut name = None;
        for FieldEdit { row, field, value } in edits {
            let key = match field {
                ParamField::Id => usize::MAX,
                ParamField::Name => usize::MAX - 1,
                ParamField::Column(column) => column.field_index(),
            };
            let is_first = seen.insert((row, key));
            let (doc, old, label) = match banks.find(row) {
                Some((doc, index)) => {
                    let label = (field.name(doc.param()).to_owned(), Some(doc.param().rows()[index].id));
                    (doc.id, field.value(doc.param(), index)?, label)
                }
                None => match (banks.stay_param(row), field) {
                    (Some(stay), ParamField::Column(column)) => (stay.id, stay.value(&column)?, (String::new(), None)),
                    _ => return Err(gone()),
                },
            };
            if !project.documents().is_open(doc) {
                return Err(read_only());
            }
            check(&field, &old, &value)?;
            // A second edit of a field is compared with the first one's result, so leave that to the caller
            if is_first && old == value {
                continue;
            }
            name = Some(label);
            let put = match (field, value) {
                (ParamField::Id, value) => Put::Id(value.to_i32()?),
                (ParamField::Name, value) => Put::Name(Some(value.to_string())),
                (ParamField::Column(column), value) => Put::Value(column, value),
            };
            changes.push(Change { doc, row, put });
        }
        let words = project.shared.get::<Localization>();
        let name = match name {
            Some((field, Some(id))) if changes.len() == 1 => {
                words.format("PARAM_Action_Name_Edit_Field", &[&field, &id])
            }
            Some(_) if changes.len() == 1 => text(project, "PARAM_Action_Name_Edit_Value"),
            _ => text(project, "PARAM_Action_Name_Edit_Values"),
        };
        Ok(Self::of(changes, name))
    }

    /// Whole rows with other bytes, which have the layout of their param.
    pub(super) fn of_puts(project: &Project, puts: Vec<(u32, Put)>) -> Result<Option<Self>> {
        let banks = project.parts.get::<ParamBanks>()?;
        let change = |(row, put)| {
            let doc = banks.find(row).ok_or_else(gone)?.0.id;
            project.documents().is_open(doc).then_some(Change { doc, row, put }).ok_or_else(read_only)
        };
        let changes = puts.into_iter().map(change).collect::<Result<_>>()?;
        Ok(Self::of(changes, text(project, "PARAM_Action_Name_Edit_Values")))
    }

    fn of(changes: Vec<Change>, name: String) -> Option<Self> {
        let mut docs = Vec::new();
        for change in &changes {
            if !docs.contains(&change.doc) {
                docs.push(change.doc);
            }
        }
        (!changes.is_empty()).then(|| Self { changes, docs, description: Description::new(name) })
    }

    /// How the history calls it, instead of `Edit weight (row 100)` or `Edit Values`.
    #[must_use]
    pub fn described(self, description: Description) -> Self {
        Self { description, ..self }
    }

    fn swap(&mut self, project: &mut Project, backwards: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<ParamBanks>()?;
        // All of them, before anything changes
        for change in &self.changes {
            let is_there = match banks.find(change.row) {
                Some((doc, _)) => doc.id == change.doc,
                None => banks.stay_param(change.row).is_some_and(|stay| stay.id == change.doc),
            };
            if !is_there {
                return Err(gone());
            }
        }
        let count = self.changes.len();
        for at in 0..count {
            let change = &mut self.changes[if backwards { count - 1 - at } else { at }];
            change.put = match banks.find(change.row) {
                Some(_) => swap(&mut banks.edit(change.doc)?, change.row, &change.put)?,
                None => match &change.put {
                    Put::Value(column, value) => Put::Value(*column, banks.edit_stay(change.doc, column, value)?),
                    _ => return Err(gone()),
                },
            };
        }
        let mut rows: Vec<_> = self.changes.iter().map(|change| change.row).collect();
        rows.sort_unstable();
        rows.dedup();
        Ok(Changes { docs: self.docs.clone(), ids: ChangedIds::These(rows), reveal: None })
    }
}

/// So that nothing can fail halfway.
fn check(field: &ParamField, old: &Value, new: &Value) -> Result<()> {
    let fits = match (old, new) {
        (Value::Bytes(old), Value::Bytes(new)) => old.len() == new.len(),
        _ => std::mem::discriminant(old) == std::mem::discriminant(new),
    };
    match fits {
        true => Ok(()),
        false => Err(AppError::invalid(format!("The value {new} isn't of the type of {field:?}"))),
    }
}

pub(super) fn swap(doc: &mut DocEdit<'_>, row: u32, put: &Put) -> Result<Put> {
    Ok(match put {
        Put::Id(id) => Put::Id(doc.set_id(row, *id)?),
        Put::Name(name) => Put::Name(doc.set_name(row, name.clone())?),
        Put::Bytes(range, bytes) => Put::Bytes(range.clone(), swap_bytes(doc, row, range, bytes)?),
        Put::Value(column, value) => {
            let size = match column.display_type() {
                DefType::FixStr => column.array_length(),
                DefType::FixStrW => column.array_length() * 2,
                _ => return Ok(Put::Value(*column, doc.set(row, column, value)?)),
            };
            let range = column.byte_offset() as usize..(column.byte_offset() + size) as usize;
            let index = doc.doc().index(row).ok_or_else(gone)?;
            let old = doc.doc().param().row_data(index)?[range.clone()].to_vec();
            doc.set(row, column, value)?;
            Put::Bytes(range, old)
        }
    })
}

fn swap_bytes(doc: &mut DocEdit<'_>, row: u32, range: &Range<usize>, bytes: &[u8]) -> Result<Vec<u8>> {
    let index = doc.doc().index(row).ok_or_else(gone)?;
    let mut data = doc.doc().param().row_data(index)?.to_vec();
    let part = data.get_mut(range.clone()).filter(|part| part.len() == bytes.len());
    let old = part.ok_or_else(|| AppError::internal("The row has another size"))?.to_vec();
    data[range.clone()].copy_from_slice(bytes);
    doc.set_data(row, &data)?;
    Ok(old)
}

fn read_only() -> AppError {
    AppError::invalid("Only rows of the project can be edited")
}

fn gone() -> AppError {
    AppError::not_found("The row isn't there any more")
}

impl Action for SetFields {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
