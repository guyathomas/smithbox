//! A colour whose parts are three fields (`FieldColorPicker`).

use sb_contract::{AppError, Decoration, Project, Result};
use sb_edit::Edit;
use sb_params::Value;
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::json;
use ts_rs::TS;

use super::decorate::Field;
use super::resolve::Rows;
use crate::assets::{ColorEditor, ParamMeta};
use crate::bank::ParamBanks;
use crate::edit_core::{FieldEdit, ParamField, SetFields, HISTORY};
use crate::search_engine::RowRef;

/// What the parts of a colour go up to.
const BYTE: f64 = 255.0;

/// Under the field that the metadata places the colour at.
pub fn picker(of: &Field) -> Option<Decoration> {
    if !of.settings.ParamEditor_Field_List_Display_Color_Picker {
        return None;
    }
    let editor = editor_at(of.meta, of.name)?;
    let parts = parts(&of.row, editor)?;
    let most = most(&parts);
    let color: Vec<_> = parts.iter().map(|(_, _, value)| value / most).collect();
    let data = json!({ "label": editor.name, "row": of.row.uid()?, "field": of.name, "color": color });
    Some(Decoration::Custom { name: "param/color".to_owned(), data })
}

fn editor_at<'a>(meta: &'a ParamMeta, field: &str) -> Option<&'a ColorEditor> {
    meta.color_editors.iter().find(|editor| editor.placed_field == field)
}

/// Red, green and blue, with their values as they are.
fn parts(row: &RowRef, editor: &ColorEditor) -> Option<[(ParamField, Value, f64); 3]> {
    let mut parts = editor.fields.split(',').map(|name| {
        let field = ParamField::of(row.doc.param(), name.trim())?;
        let value = row.value(&field).ok()?;
        let number = value.to_f64().ok()?;
        Some((field, value, number))
    });
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// Whole numbers go up to 255. Others do if one is greater than 1; C# reads each by itself and always writes up to 255.
fn most(parts: &[(ParamField, Value, f64); 3]) -> f64 {
    let is_part = |(_, value, number): &(ParamField, Value, f64)| {
        matches!(value, Value::F32(_) | Value::F64(_)) && *number <= 1.0
    };
    if parts.iter().all(is_part) {
        1.0
    } else {
        BYTE
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetColor {
    pub row: u32,
    /// The one that the colour is placed at.
    pub field: String,
    /// Red, green and blue, from 0 to 1.
    pub color: [f64; 3],
}

/// Sets the three fields in one step. One that would only be rounded stays as it is.
pub fn set(project: &mut Project, args: SetColor) -> Result<()> {
    project.take_back()?;
    let banks = project.parts.get::<ParamBanks>()?;
    let words = project.shared.get::<Localization>();
    let rows = Rows { banks, assets: project.parts.get()?, words: &words };
    let gone = || AppError::not_found(words.get("PROPS_Gone"));
    let (doc, index) = banks.find(args.row).ok_or_else(gone)?;
    let row = RowRef::new(doc, index).ok_or_else(gone)?;
    let editor = rows.meta(doc).and_then(|meta| editor_at(meta, &args.field)).ok_or_else(gone)?;
    let parts = parts(&row, editor).ok_or_else(gone)?;
    let most = most(&parts);
    let edits = parts.into_iter().zip(args.color).filter_map(|((field, old, number), part)| {
        let part = part.clamp(0.0, 1.0);
        let value = match old {
            Value::F32(_) | Value::F64(_) if ((number / most - part) * BYTE).abs() < 0.5 => return None,
            Value::F32(_) => Value::F32((part * most) as f32),
            Value::F64(_) => Value::F64(part * most),
            _ => Value::I32((part * most).round() as i32),
        };
        Some((field, value))
    });
    let edit = |(field, value): (ParamField, Value)| {
        let ParamField::Column(column) = field else { return Err(gone()) };
        let value = value.convert(column.display_type(), true)?;
        Ok(FieldEdit { row: args.row, field, value })
    };
    let edits = edits.map(edit).collect::<Result<Vec<_>>>()?;
    if let Some(action) = SetFields::new(project, edits)? {
        project.execute(HISTORY, Box::new(action))?;
    }
    Ok(())
}
