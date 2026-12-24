//! `gparam/value`: the ID, the time of day and the value of a row, for `props/edit` and `props/live`.
//!
//! The list of values has its own columns instead of a property grid, but edits them in the same way.

use sb_contract::{
    Action, AppError, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Result, Target, Widget,
};
use sb_core::props;
use sb_fields::{FieldType, Value as FieldValue};
use sb_settings::Localization;

use super::text;
use super::values::Style;
use crate::gparam_core::{Change, Field, GparamDoc, GparamEdit, GparamFiles, Group, ValueRow};

const ID: &str = "ID";
const TIME: &str = "TimeOfDay";
const VALUE: &str = "Value";

pub(super) struct ValueProvider;

struct Edited<'a> {
    id: u32,
    doc: &'a GparamDoc,
    group: &'a Group,
    field: &'a Field,
    row: &'a ValueRow,
}

/// C# edits one row at a time; its Mass Edit is for several.
fn find<'a>(project: &'a Project, target: &Target) -> Result<Edited<'a>> {
    let [id] = target.objects[..] else {
        return Err(AppError::invalid("One value is edited at a time"));
    };
    let files = project.parts.get::<GparamFiles>()?;
    let found = files.doc_of(id).and_then(|doc| {
        let field = doc.field(doc.field_of(id)?)?;
        Some(Edited { id, doc, group: doc.group(field.group)?, field, row: doc.row(id)? })
    });
    found.ok_or_else(|| AppError::not_found(text(project, "GPARAM_Edit_Target_Gone")))
}

impl PropertyProvider for ValueProvider {
    fn rows(&self, project: &Project, target: &Target, _open: &[String]) -> Result<Vec<PropertyRow>> {
        let edited = find(project, target)?;
        let row = |name: &str, label: &str, widget: Widget, texts: Vec<String>| {
            let mut row = PropertyRow::new(name, widget, "");
            row.label = text(project, label);
            row.cells[0].text = texts;
            row
        };
        let number = |step| Widget::Number { step: Some(step) };
        let mut rows = vec![row(ID, "GPARAM_ValueList_Row_ID_Header", number(1.0), vec![edited.row.id.to_string()])];
        if edited.doc.has_time_of_day() {
            let time = props::format(&FieldValue::F32(edited.row.time_of_day));
            rows.push(row(TIME, "GPARAM_ValueList_Row_Time_of_Day_Header", number(0.1), vec![time]));
        }
        let style = Style::of(project, edited.group, edited.field)?;
        let widget = style.widget(edited.field.value_type);
        rows.push(row(VALUE, "GPARAM_ValueList_Row_Value_Header", widget, style.texts(&edited.row.value)));
        Ok(rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let words = project.shared.get::<Localization>();
        let edited = find(project, target)?;
        let rows = &[edited.id];
        let action = match edit.path() {
            ID => match scalar(FieldType::I32, FieldValue::I32(edited.row.id), 1.0, edit, &words)? {
                FieldValue::I32(id) => GparamEdit::set_ids(project, rows, id)?,
                _ => None,
            },
            TIME => match scalar(FieldType::F32, FieldValue::F32(edited.row.time_of_day), 0.1, edit, &words)? {
                FieldValue::F32(time) => GparamEdit::set_times(project, rows, time)?,
                _ => None,
            },
            VALUE => {
                let style = Style::of(project, edited.group, edited.field)?;
                let value = match edit {
                    PropertyEdit::Set { text, .. } => style.with_texts(&edited.row.value, text, &words)?,
                    PropertyEdit::Step { part, steps, .. } => {
                        style.stepped(&edited.row.value, *part, *steps, &words)?
                    }
                    _ => return Err(unsupported()),
                };
                GparamEdit::set_values(project, rows, &value, Change::Set)?
            }
            _ => return Err(unsupported()),
        };
        Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![find(project, target)?.doc.id])
    }
}

fn unsupported() -> AppError {
    AppError::unsupported("A value of a GPARAM file has no such edit")
}

fn scalar(ty: FieldType, old: FieldValue, size: f64, edit: &PropertyEdit, words: &Localization) -> Result<FieldValue> {
    match edit {
        PropertyEdit::Set { text, .. } => match &text[..] {
            [Some(text)] => props::parse(&ty, text, words),
            _ => Ok(old),
        },
        PropertyEdit::Step { steps, .. } => props::step(&ty, &old, *steps, size, None, words),
        _ => Err(unsupported()),
    }
}
