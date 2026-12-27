//! What the values of fields look like as text and as numbers.

use std::borrow::Cow;
use std::ops::Deref;

use sb_fields::{EnumValue, FieldType, Value};
use sb_params::{format_f32_short, format_f64};
use ts_rs::TS;

use super::number::{is_plain_whole, parse_number, parse_numbers, push, push_f32};

/// A value as text, with a number for an enum (`MsbQueryMatcher.FormatValue`): vectors and colors as their components
/// split by commas. Null is empty.
pub fn value_text(value: &Value) -> String {
    let mut text = String::new();
    push_value(&mut text, value);
    text
}

/// A value as it is listed: like [`value_text`], but an enum as `Name (1)`.
pub fn shown_value(value: &Value) -> String {
    match value {
        Value::Enum(value) => format!("{} ({})", enum_name(value), value.value),
        value => value_text(value),
    }
}

/// Items of a list that are shown in a text.
const SHOWN_ITEMS: usize = 8;

/// A short text for a value, to compare two (`MapVanillaCompare.Format`).
pub fn short_text(value: &Value) -> String {
    let numbers = |numbers: &[f32]| numbers.iter().map(|number| format_f32_short(*number, 4)).collect::<Vec<_>>();
    match value {
        Value::Null => "null".to_owned(),
        Value::String(text) => format!("\"{text}\""),
        Value::F32(number) => format_f32_short(*number, 4),
        Value::Vector2(v) => numbers(&[v.x, v.y]).join(", "),
        Value::Vector3(v) => numbers(&[v.x, v.y, v.z]).join(", "),
        Value::Enum(value) => enum_name(value).into_owned(),
        // Its type is what tells it from the other
        Value::Object(object) => object.ty.name.rsplit(['+', '.']).next().unwrap_or_default().to_owned(),
        Value::Bytes(_) | Value::Array(_) => {
            let count = value.len().unwrap_or_default();
            let shown = (0..count.min(SHOWN_ITEMS)).filter_map(|index| value.item(index));
            let shown = shown.map(|item| short_text(&item)).collect::<Vec<_>>().join(", ");
            let rest = if count > SHOWN_ITEMS { format!(", … ({count})") } else { String::new() };
            format!("[{shown}{rest}]")
        }
        value => value_text(value),
    }
}

/// The name of an enum's value, or its number if it has none (`Enum.ToString`).
pub fn enum_name(value: &EnumValue) -> Cow<'_, str> {
    value.name().map_or_else(|| value.value.to_string().into(), Cow::Borrowed)
}

fn push_value(out: &mut String, value: &Value) {
    match value {
        Value::Bool(value) => out.push_str(if *value { "True" } else { "False" }),
        Value::I8(value) => push(out, format_args!("{value}")),
        Value::U8(value) => push(out, format_args!("{value}")),
        Value::I16(value) => push(out, format_args!("{value}")),
        Value::U16(value) => push(out, format_args!("{value}")),
        Value::I32(value) => push(out, format_args!("{value}")),
        Value::U32(value) => push(out, format_args!("{value}")),
        Value::I64(value) => push(out, format_args!("{value}")),
        Value::U64(value) => push(out, format_args!("{value}")),
        Value::F32(value) => push_f32(out, *value),
        Value::F64(value) => out.push_str(&format_f64(*value)),
        Value::String(value) => out.push_str(value),
        Value::Vector2(v) => push_components(out, &[v.x, v.y]),
        Value::Vector3(v) => push_components(out, &[v.x, v.y, v.z]),
        Value::Vector4(v) => push_components(out, &[v.x, v.y, v.z, v.w]),
        Value::Quaternion(v) => {
            for (name, component) in [("{X:", v.x), (" Y:", v.y), (" Z:", v.z), (" W:", v.w)] {
                out.push_str(name);
                push_f32(out, component);
            }
            out.push('}');
        }
        Value::Color(c) => push(out, format_args!("{}, {}, {}, {}", c.r, c.g, c.b, c.a)),
        Value::Enum(value) => push(out, format_args!("{}", value.value)),
        // Their items and fields are listed instead
        Value::Null | Value::Bytes(_) | Value::Array(_) | Value::Object(_) => {}
    }
}

fn push_components(out: &mut String, components: &[f32]) {
    for (i, component) in components.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        push_f32(out, *component);
    }
}

/// The numbers in the text of a value.
pub(super) enum Numbers {
    Few([f64; 4], usize),
    Many(Vec<f64>),
}

impl Deref for Numbers {
    type Target = [f64];

    fn deref(&self) -> &[f64] {
        match self {
            Self::Few(numbers, count) => numbers.get(..*count).unwrap_or_default(),
            Self::Many(numbers) => numbers,
        }
    }
}

impl Numbers {
    /// The same as reading the text of the value, but for most values without making it. `None` if it isn't numbers.
    pub fn of(value: &Value) -> Option<Self> {
        let few = |numbers: &[f64]| {
            let mut all = [0.0; 4];
            all.iter_mut().zip(numbers).for_each(|(to, from)| *to = *from);
            Some(Self::Few(all, numbers.len()))
        };
        match value {
            Value::Bool(value) => few(&[f64::from(u8::from(*value))]),
            Value::F32(value) => few(&[from_text(*value)]),
            Value::F64(value) => few(&[*value]),
            Value::Vector2(v) => few(&[v.x, v.y].map(from_text)),
            Value::Vector3(v) => few(&[v.x, v.y, v.z].map(from_text)),
            Value::Vector4(v) => few(&[v.x, v.y, v.z, v.w].map(from_text)),
            Value::Color(c) => few(&[c.r, c.g, c.b, c.a].map(f64::from)),
            Value::String(text) => parse_numbers(text).map(Self::Many),
            value => few(&[value.as_integer()? as f64]),
        }
    }
}

/// The number that the text of an `f32` stands for: 0.1 rather than 0.10000000149.
fn from_text(value: f32) -> f64 {
    if is_plain_whole(value) || !value.is_finite() {
        return value.into();
    }
    let mut text = String::new();
    push_f32(&mut text, value);
    parse_number(&text).unwrap_or_else(|| value.into())
}

/// The kinds of value, which decide what a step can do with them (`MsbMassEditFieldKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, TS)]
#[ts(rename = "MapFieldKind")]
pub enum FieldKind {
    Unsupported,
    Number,
    Vector,
    Bool,
    Enum,
    Text,
}

impl FieldKind {
    pub fn of(ty: &FieldType) -> Self {
        match ty.required() {
            FieldType::Bool => Self::Bool,
            FieldType::I8 | FieldType::U8 | FieldType::I16 | FieldType::U16 | FieldType::I32 | FieldType::U32 => {
                Self::Number
            }
            FieldType::I64 | FieldType::U64 | FieldType::F32 | FieldType::F64 => Self::Number,
            FieldType::String => Self::Text,
            FieldType::Vector2 | FieldType::Vector3 | FieldType::Vector4 => Self::Vector,
            FieldType::Enum(_) => Self::Enum,
            _ => Self::Unsupported,
        }
    }
}

/// What .NET calls a type (`Type.Name`), such as `Single`. Messages name types like this.
pub fn type_name(ty: &FieldType) -> &str {
    let short = |name| str::rsplit(name, ['.', '+']).next().unwrap_or(name);
    match ty.required() {
        FieldType::Bool => "Boolean",
        FieldType::I8 => "SByte",
        FieldType::U8 => "Byte",
        FieldType::I16 => "Int16",
        FieldType::U16 => "UInt16",
        FieldType::I32 => "Int32",
        FieldType::U32 => "UInt32",
        FieldType::I64 => "Int64",
        FieldType::U64 => "UInt64",
        FieldType::F32 => "Single",
        FieldType::F64 => "Double",
        FieldType::String => "String",
        FieldType::Vector2 => "Vector2",
        FieldType::Vector3 => "Vector3",
        FieldType::Vector4 => "Vector4",
        FieldType::Quaternion => "Quaternion",
        FieldType::Color => "Color",
        FieldType::Enum(ty) => short(&ty.name),
        FieldType::Object(ty) => short(&ty.name),
        FieldType::AnyOf(name, _) => short(name),
        FieldType::Array(..) => "Array",
        FieldType::List(_) => "List",
        FieldType::Optional(ty) => type_name(ty),
    }
}
