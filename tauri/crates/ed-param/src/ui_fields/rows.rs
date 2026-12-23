//! Makes the rows of the property grid.

use sb_contract::props::{Choice, Options};
use sb_contract::{Cell, ColumnKind, PropertyRow, Widget};
use sb_core::props::Cells;
use sb_params::Value;
use sb_settings::ParamEditorSettings;

use super::fields::{Fields, Item, ID, NAME};
use crate::assets::{EnumOption, FieldMeta, ParamEnum};
use crate::edit_core::{format_field, InputRules};

/// The value of a field, by the index of its column, in each place that is shown or compared with. `None` where there is
/// no such row or field.
pub struct Values {
    /// Of each row that is edited, at least one.
    pub edited: Vec<Option<Value>>,
    pub vanilla: Option<Value>,
    pub columns: Vec<(ColumnKind, Option<Value>)>,
}

pub struct Rows<'a> {
    pub fields: &'a Fields<'a>,
    /// Whether the setting for offsets counts.
    pub offsets: bool,
    /// Which of the columns after the first are shown. All are compared.
    pub shown: &'a [bool],
    pub values: &'a dyn Fn(usize) -> Values,
}

impl Rows<'_> {
    /// `rows` are those of `Fields::arrange`.
    pub fn arranged(&self, items: Vec<Item>) -> Vec<PropertyRow> {
        items.into_iter().map(|item| self.item(item)).collect()
    }

    fn item(&self, item: Item) -> PropertyRow {
        match item {
            Item::Line => self.line(),
            Item::Field { column, depth } => PropertyRow { depth, ..self.field(column) },
            Item::Heading { path, label, chance, count } => {
                let mut row = PropertyRow::new(path, Widget::Group, "");
                row.name.clone_from(&label);
                row.label = label;
                row.cells = self.no_cells();
                if !chance.is_empty() {
                    row.cells[0].text = vec![chance];
                }
                row.children = count as u32;
                row.read_only = true;
                row
            }
        }
    }

    pub fn line(&self) -> PropertyRow {
        let mut row = PropertyRow::new("-", Widget::Group, "");
        row.label.clear();
        row.cells = self.no_cells();
        row.read_only = true;
        row
    }

    fn no_cells(&self) -> Vec<Cell> {
        vec![Cell::default(); 1 + self.shown.iter().filter(|shown| **shown).count()]
    }

    /// The name or the ID of the row.
    pub fn of_row(&self, path: &str, values: &Values) -> PropertyRow {
        let is_name = path == NAME;
        let (key, widget) = match is_name {
            true => ("PARAM_FieldWindow_Name_Prop", Widget::Text { multiline: false }),
            false => ("PARAM_FieldWindow_ID_Prop", Widget::Number { step: None }),
        };
        debug_assert!(is_name || path == ID);
        let mut row = PropertyRow::new(path, widget, "");
        row.label = self.fields.words.get(key).to_owned();
        row.cells = self.cells(values, &|value| value.to_string());
        if is_name {
            // Nearly every named row differs from the game's, which has no names
            row.cells[0].differs = false;
        }
        row
    }

    pub fn field(&self, column: usize) -> PropertyRow {
        let fields = self.fields;
        let values = (self.values)(column);
        let meta = fields.meta(column);
        let options = fields.options(column);
        let look = Look::of(meta, fields.settings, &values);
        let mut row = PropertyRow::new(fields.paths[column].clone(), widget(look, options, &values), "");
        row.name.clone_from(&fields.field(column).internal_name);
        row.label = fields.label(column, self.offsets);
        row.help = fields.help(column);
        row.cells = self.cells(&values, &|value| look.text(value));
        row
    }

    fn cells(&self, values: &Values, text: &dyn Fn(&Value) -> String) -> Vec<Cell> {
        let edited: Vec<_> = values.edited.iter().map(|value| value.as_ref().map(comparable)).collect();
        let columns: Vec<_> =
            values.columns.iter().map(|(kind, value)| (*kind, value.as_ref().map(comparable))).collect();
        let vanilla = values.vanilla.as_ref().map(comparable);
        let mut cells = Cells { edited: &edited, vanilla: vanilla.as_ref(), columns: &columns }.make();
        let all = values.edited.first().into_iter().chain(values.columns.iter().map(|(_, value)| value));
        for (cell, value) in cells.iter_mut().zip(all) {
            cell.text = value.iter().map(text).collect();
        }
        let mut shown = std::iter::once(true).chain(self.shown.iter().copied());
        cells.retain(|_| shown.next() == Some(true));
        cells
    }
}

/// How a value is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// `True` for 1 and `False` for 0.
    Bool,
    Plain(InputRules),
}

impl Look {
    fn of(meta: Option<&FieldMeta>, settings: &ParamEditorSettings, values: &Values) -> Self {
        let first = values.edited.first().and_then(Option::as_ref);
        if meta.is_some_and(|meta| meta.is_bool) && first.and_then(as_bool).is_some() {
            return Self::Bool;
        }
        Self::Plain(InputRules {
            inverted_percentage: settings.ParamEditor_Field_Input_Display_Traditional_Percentage
                && meta.is_some_and(|meta| meta.is_inverted_percentage),
            ..InputRules::default()
        })
    }

    fn text(self, value: &Value) -> String {
        match (self, as_bool(value)) {
            (Self::Bool, Some(true)) => "True".to_owned(),
            (Self::Bool, Some(false)) => "False".to_owned(),
            (Self::Bool, None) => value.to_string(),
            (Self::Plain(rules), _) => format_field(value, rules),
        }
    }
}

/// 0 or 1. Other numbers are true in the game too, but a checkbox would hide them.
fn as_bool(value: &Value) -> Option<bool> {
    let number = match value {
        Value::Bytes(_) | Value::Text(_) => return None,
        value => value.to_f64().ok()?,
    };
    match number {
        0.0 => Some(false),
        1.0 => Some(true),
        _ => None,
    }
}

fn widget(look: Look, options: Option<&ParamEnum>, values: &Values) -> Widget {
    if look == Look::Bool {
        return Widget::Bool;
    }
    match values.edited.iter().flatten().next() {
        Some(Value::Bytes(_)) | None => Widget::Text { multiline: false },
        Some(Value::Text(_)) => Widget::Text { multiline: false },
        Some(_) if options.is_some() => {
            Widget::Enum { options: Options::Named(options.map(|options| options.key.clone()).unwrap_or_default()) }
        }
        Some(Value::F32(_) | Value::F64(_)) => Widget::Number { step: Some(0.1) },
        // As in C#, where whole numbers are typed
        Some(_) => Widget::Number { step: None },
    }
}

pub fn choices(options: &ParamEnum, language: &str) -> Vec<Choice> {
    let choice = |option: &EnumOption| Choice {
        value: option.key.clone(),
        label: format!("{}: {}", option.key, option.name(language)),
    };
    options.options.iter().map(choice).collect()
}

pub(crate) fn comparable(value: &Value) -> sb_fields::Value {
    use sb_fields::Value as To;
    match value {
        Value::I8(v) => To::I8(*v),
        Value::U8(v) => To::U8(*v),
        Value::I16(v) => To::I16(*v),
        Value::U16(v) => To::U16(*v),
        Value::I32(v) => To::I32(*v),
        Value::U32(v) => To::U32(*v),
        Value::F32(v) => To::F32(*v),
        Value::F64(v) => To::F64(*v),
        Value::Bytes(v) => To::Bytes(v.clone()),
        Value::Text(v) => To::String(v.clone()),
    }
}
