//! Changes to faces. They are steps in the history of the params, so the Param Editor can undo them and saves them.

use ed_param::bank::{ParamBanks, ParamDoc};
use ed_param::edit_core::{FieldEdit, IfTaken, InsertRows, NewNames, ParamField, Place, SetFields, HISTORY};
use sb_contract::{AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_params::{Column, DetachedRow, Param, Value};

/// A number for the type of the field. `None` if it doesn't fit.
fn typed(param: &Param, field: &str, value: f64) -> Option<(Column, Value)> {
    let column = param.column(field)?;
    let value = Value::F64(value).convert(column.display_type(), !column.is_byte_array()).ok()?;
    Some((*column, value))
}

/// Gives rows new values in one step, each its own. Fields that the param of a row doesn't have and values that don't fit are
/// left out. `None` if nothing changes.
pub(super) fn set_fields(
    project: &mut Project,
    rows: &[(u32, Vec<(String, f64)>)],
    name: String,
) -> Result<Option<Changes>> {
    // A value that is only shown while it is dragged isn't the old one
    project.take_back()?;
    let banks = project.parts.get::<ParamBanks>()?;
    let mut edits = Vec::new();
    for (row, values) in rows {
        let gone = || AppError::not_found("The row isn't there any more");
        let param = banks.find(*row).ok_or_else(gone)?.0.param();
        for (field, value) in values {
            if let Some((column, value)) = typed(param, field, *value) {
                edits.push(FieldEdit { row: *row, field: ParamField::Column(column), value });
            }
        }
    }
    let Some(step) = SetFields::new(project, edits)? else { return Ok(None) };
    project.execute(HISTORY, Box::new(step.described(Description::new(name)))).map(Some)
}

/// A copy of a row with other values. As for [`set_fields`], what doesn't fit is left out.
pub(super) fn copy_with(doc: &ParamDoc, index: usize, values: &[(String, f64)]) -> Result<DetachedRow> {
    let param = doc.param();
    let mut row = param.copy_row(index)?;
    for (field, value) in values {
        if let Some((column, value)) = typed(param, field, *value) {
            column.write(&mut row.data, param.big_endian, &value)?;
        }
    }
    Ok(row)
}

/// Adds faces to a param in one step: each at its ID, or at the next one that is free. Returns their ids in the project.
pub(super) fn add(project: &mut Project, doc: DocId, rows: Vec<DetachedRow>) -> Result<Vec<u32>> {
    let step = InsertRows::new(doc, rows, Place::ById(IfTaken::Next(1)), NewNames::Suffix);
    let changes = project.execute(HISTORY, Box::new(step))?;
    Ok(match changes.ids {
        ChangedIds::These(rows) => rows,
        ChangedIds::All => Vec::new(),
    })
}
