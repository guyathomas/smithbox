use std::borrow::Cow;

use sb_contract::{AppError, Result};
use sb_core::props;
use sb_fields::{FieldType, Value as FieldValue};
use sb_params::paramdef::DefType;
use sb_params::{format_f32, format_f64, parse_integer, Column, Param, Value};
use sb_settings::{Localization, Settings};

use crate::assets::FieldMeta;
use crate::bank::{ParamDoc, StayParam};

/// What a row has: its fields, and beside them its ID and its name, which count as fields named `ID` and `Name`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamField {
    Id,
    Name,
    Column(Column),
}

impl ParamField {
    /// `ID`, `Name`, or the internal name of a field. The first one, when several have it.
    pub fn of(param: &Param, name: &str) -> Option<Self> {
        match name {
            "ID" => Some(Self::Id),
            "Name" => Some(Self::Name),
            _ => param.column(name).copied().map(Self::Column),
        }
    }

    /// The field at an index of the paramdef. `None` when this version of the param doesn't have it.
    pub fn at(param: &Param, field_index: usize) -> Option<Self> {
        param.columns().iter().find(|column| column.field_index() == field_index).copied().map(Self::Column)
    }

    /// The same field in a param of the same type that can be of another version: at the same place, with the same name.
    pub fn in_other(&self, param: &Param, other: &Param) -> Option<Self> {
        let Self::Column(column) = self else { return Some(*self) };
        let name = |param: &Param, column: &Column| param.field(column).map(|field| field.internal_name.clone());
        let wanted = name(param, column)?;
        let is_same = |found: &&Column| {
            found.byte_offset() == column.byte_offset() && name(other, found).as_deref() == Some(&*wanted)
        };
        other.columns().iter().find(is_same).copied().map(Self::Column)
    }

    /// The internal name, or `ID` or `Name`.
    pub fn name<'a>(&self, param: &'a Param) -> &'a str {
        match self {
            Self::Id => "ID",
            Self::Name => "Name",
            Self::Column(column) => param.field(column).map_or("", |field| &field.internal_name),
        }
    }

    /// The value in the row at an index. A row without a name has an empty one.
    pub fn value(&self, param: &Param, index: usize) -> Result<Value> {
        let row = || param.rows().get(index).ok_or_else(gone);
        Ok(match self {
            Self::Id => Value::I32(row()?.id),
            Self::Name => Value::Text(row()?.name.clone().unwrap_or_default()),
            Self::Column(column) => param.value(index, column)?,
        })
    }

    /// The name of its type and the least and greatest value. `None` for what isn't a whole number.
    fn integer(&self) -> Option<(&'static str, i64, i64)> {
        macro_rules! range {
            ($name:literal, $type:ty) => {
                ($name, i64::from(<$type>::MIN), i64::from(<$type>::MAX))
            };
        }
        let Self::Column(column) = self else {
            return (*self == Self::Id).then_some(range!("Int32", i32));
        };
        let (name, min, max) = match column.display_type() {
            DefType::S8 => range!("SByte", i8),
            DefType::S16 => range!("Int16", i16),
            DefType::S32 | DefType::B32 => range!("Int32", i32),
            DefType::U16 => range!("UInt16", u16),
            DefType::U32 => range!("UInt32", u32),
            DefType::U8 => range!("Byte", u8),
            DefType::Dummy8 if !column.is_byte_array() => range!("Byte", u8),
            _ => return None,
        };
        Some(match column.bit_size() {
            Some(bits) => (name, 0, max.min((1 << bits) - 1)),
            None => (name, min, max),
        })
    }

    fn is_f32(&self) -> bool {
        matches!(self, Self::Column(column) if matches!(column.display_type(), DefType::F32 | DefType::Angle32))
    }
}

fn gone() -> AppError {
    AppError::not_found("The row isn't there any more")
}

/// `NotFound` when the param doesn't have the row.
pub fn field_value(doc: &ParamDoc, row: u32, field: &ParamField) -> Result<Value> {
    field.value(doc.param(), doc.index(row).ok_or_else(gone)?)
}

impl StayParam {
    /// The field with this internal name.
    pub fn field(&self, name: &str) -> Option<ParamField> {
        let has_name = |column: &&Column| column.field(self.def()).is_some_and(|field| field.internal_name == name);
        self.columns().iter().find(has_name).copied().map(ParamField::Column)
    }
}

/// How the user's settings change what a text means.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputRules {
    /// A whole number out of range becomes the nearest one in it, instead of being refused.
    pub clamp: bool,
    /// The value is shown the way the game does: 0.25 as 75.
    pub inverted_percentage: bool,
}

impl InputRules {
    pub fn of(settings: &Settings, meta: Option<&FieldMeta>) -> Self {
        let settings = &settings.param_editor;
        Self {
            clamp: settings.ParamEditor_Field_Input_Clamp_Out_Of_Range,
            inverted_percentage: settings.ParamEditor_Field_Input_Display_Traditional_Percentage
                && meta.is_some_and(|meta| meta.is_inverted_percentage),
        }
    }
}

/// The least and the greatest value the user can type. For a bitfield that is less than its type holds, and what is more
/// would lose its upper bits. `None` for what isn't a whole number.
pub fn integer_range(field: &ParamField) -> Option<(i64, i64)> {
    field.integer().map(|(_, min, max)| (min, max))
}

/// The value the user typed, of the field's type, or why it isn't one (`ParamFieldInput.cs`).
pub fn parse_field(field: &ParamField, text: &str, rules: InputRules, words: &Localization) -> Result<Value> {
    if let Some((name, min, max)) = field.integer() {
        let number = typed_integer(text.trim()).and_then(|number| match rules.clamp {
            true => Some(number.clamp(min.into(), max.into())),
            false => (i128::from(min)..=max.into()).contains(&number).then_some(number),
        });
        let Some(number) = number else {
            let bits = match field {
                ParamField::Column(column) => column.bit_size(),
                _ => None,
            };
            let name = bits.map_or(name.to_owned(), |bits| words.format("PARAM_FieldInput_Bitfield_Type", &[&bits]));
            return Err(AppError::invalid(words.format("PARAM_FieldInput_Invalid_Value_TT", &[&name, &min, &max])));
        };
        return typed(field, Value::Text(number.to_string()));
    }
    let ParamField::Column(column) = field else { return Ok(Value::Text(text.to_owned())) };
    match column.display_type() {
        DefType::FixStr | DefType::FixStrW => Ok(Value::Text(text.to_owned())),
        DefType::Dummy8 => {
            let length = column.array_length();
            Value::parse_bytes(text.trim(), length as usize)
                .map_err(|_| AppError::invalid(words.format("PARAM_Edit_Invalid_Bytes", &[&text.trim(), &length])))
        }
        _ if field.is_f32() => match props::parse(&FieldType::F32, &decimal_point(text, words)?, words)? {
            FieldValue::F32(shown) if rules.inverted_percentage => Ok(Value::F32(1.0 - shown / 100.0)),
            FieldValue::F32(value) => Ok(Value::F32(value)),
            _ => Err(AppError::internal("A number has another type")),
        },
        _ => match props::parse(&FieldType::F64, &decimal_point(text, words)?, words)? {
            FieldValue::F64(value) => Ok(Value::F64(value)),
            _ => Err(AppError::internal("A number has another type")),
        },
    }
}

/// A comma is a decimal point here, as in the fields of C#. The parser takes it for one between thousands: 1,5 would be 15.
fn decimal_point<'a>(text: &'a str, words: &Localization) -> Result<Cow<'a, str>> {
    match text.matches([',', '.']).count() {
        _ if !text.contains(',') => Ok(text.into()),
        1 => Ok(text.replace(',', ".").into()),
        _ => Err(AppError::invalid(words.format("PROPS_Invalid_Number", &[&text.trim()]))),
    }
}

/// Also reads `f123`, the name of an effect.
fn typed_integer(text: &str) -> Option<i128> {
    let number = |text: &str| parse_integer::<i128>(text).ok();
    match text.starts_with('f') {
        true => number(&text.replace('f', "")).filter(|number| i64::try_from(*number).is_ok()),
        false => number(text),
    }
}

/// The value in the type of the field.
pub(super) fn typed(field: &ParamField, value: Value) -> Result<Value> {
    Ok(match field {
        ParamField::Id => Value::I32(value.to_i32()?),
        ParamField::Name => Value::Text(value.to_string()),
        ParamField::Column(column) => value.convert(column.display_type(), !column.is_byte_array())?,
    })
}

/// A percentage as the game shows it, with 3 decimals as in C# when they are enough to get the value back.
fn percentage(value: f32) -> f32 {
    let shown = (1.0 - value) * 100.0;
    let short = ((f64::from(shown) * 1000.0).round() / 1000.0) as f32;
    // Adding 0 makes a 0 of -0
    if 1.0 - short / 100.0 == value {
        short + 0.0
    } else {
        shown
    }
}

/// The text to edit. [`parse_field`] with the same rules gives the value back, apart from what a percentage rounds. Small
/// numbers have no exponent, as far as C# shows them: 0.0000005, not 5E-07.
pub fn format_field(value: &Value, rules: InputRules) -> String {
    let (text, number) = match value {
        Value::F32(value) => {
            let shown = if rules.inverted_percentage { percentage(*value) } else { *value };
            (format_f32(shown), f64::from(shown))
        }
        Value::F64(value) => (format_f64(*value), *value),
        value => return value.to_string(),
    };
    let Some((digits, exponent)) = text.split_once("E-") else { return text };
    let exponent: usize = exponent.parse().unwrap_or(usize::MAX);
    if exponent > 10 {
        return text;
    }
    let digits: String = digits.chars().filter(char::is_ascii_digit).collect();
    let sign = if number < 0.0 { "-" } else { "" };
    format!("{sign}0.{}{digits}", "0".repeat(exponent - 1))
}

/// The value after so many steps of a drag: 1 for whole numbers, which stay in their range, and 0.1 for others.
pub fn step_field(
    field: &ParamField,
    value: &Value,
    steps: f64,
    rules: InputRules,
    words: &Localization,
) -> Result<Value> {
    let (ty, range) = match integer_range(field) {
        Some((min, max)) => (FieldType::I64, Some((min.into(), max.into()))),
        None if field.is_f32() => (FieldType::F32, None),
        None if matches!(value, Value::F64(_)) => (FieldType::F64, None),
        None => return Err(AppError::invalid(words.format("PROPS_Invalid_Number", &[&value.to_string()]))),
    };
    let size = props::step_size(&ty).unwrap_or(1.0);
    let old = props::parse(&ty, &format_field(value, rules), words)?;
    let new = props::step(&ty, &old, steps, size, range, words)?;
    parse_field(field, &props::format(&new), rules, words)
}
