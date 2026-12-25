//! Values as text and back. Numbers cross to the page as text only, and only Rust calculates with them.

use std::borrow::Cow;

use sb_contract::{AppError, Result};
use sb_fields::{EnumRepr, FieldType, Value};
use sb_settings::settings::Localization;

/// What a person reads and edits: as `Value` prints it, but `True` and `False` as in C#, and bytes in
/// hexadecimal.
pub fn format(value: &Value) -> String {
    match value {
        Value::Bytes(bytes) => {
            let mut text = String::with_capacity(bytes.len() * 3);
            for byte in bytes {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&format!("{byte:02X}"));
            }
            text
        }
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        value => value.to_string(),
    }
}

/// One text for each part that has a field of its own: several for vectors and colours.
pub(super) fn parts(value: &Value) -> Vec<String> {
    let floats = |parts: &[f32]| parts.iter().map(f32::to_string).collect();
    match value {
        Value::Vector2(v) => floats(&[v.x, v.y]),
        Value::Vector3(v) => floats(&[v.x, v.y, v.z]),
        Value::Vector4(v) => floats(&[v.x, v.y, v.z, v.w]),
        Value::Quaternion(v) => floats(&[v.x, v.y, v.z, v.w]),
        Value::Color(c) => [c.r, c.g, c.b, c.a].iter().map(u8::to_string).collect(),
        value => vec![format(value)],
    }
}

/// The type of the parts that [`parts`] splits a value of this type into, and their number.
pub(super) fn part_type(ty: &FieldType) -> Option<(FieldType, usize)> {
    Some(match ty {
        FieldType::Vector2 => (FieldType::F32, 2),
        FieldType::Vector3 => (FieldType::F32, 3),
        FieldType::Vector4 | FieldType::Quaternion => (FieldType::F32, 4),
        FieldType::Color => (FieldType::U8, 4),
        _ => return None,
    })
}

/// The value a person typed, as [`FieldType::parse`] reads it, or the reason in his language. Also takes bytes in
/// hexadecimal. A bitfield has a smaller range than its type, so check that afterwards.
pub fn parse(field: &FieldType, text: &str, words: &Localization) -> Result<Value> {
    let ty = field.required();
    let shown = text.trim();
    let bytes = |expected: Option<usize>| {
        let bytes = parse_bytes(text).filter(|bytes| expected.is_none_or(|count| bytes.len() == count));
        bytes.map(Value::Bytes).ok_or_else(|| match expected {
            Some(count) => words.format("PROPS_Invalid_Bytes_Count", &[&shown, &count]),
            None => words.format("PROPS_Invalid_Bytes", &[&shown]),
        })
    };
    let text = match ty {
        FieldType::F32 | FieldType::F64 => {
            decimal_point(text).ok_or_else(|| AppError::invalid(words.format("PROPS_Invalid_Number", &[&shown])))?
        }
        _ => text.into(),
    };
    let result = match ty {
        FieldType::Array(element, count) if **element == FieldType::U8 => bytes(Some(*count)),
        FieldType::List(element) if **element == FieldType::U8 => bytes(None),
        _ => field.parse(&text).map_err(|_| match (ty, integer_range(ty)) {
            (FieldType::Enum(_), _) => words.format("PROPS_Invalid_Option", &[&shown]),
            (_, Some((min, max))) => {
                words.format("PROPS_Invalid_Integer", &[&shown, &min.to_string(), &max.to_string()])
            }
            (FieldType::F32 | FieldType::F64, _) => words.format("PROPS_Invalid_Number", &[&shown]),
            (FieldType::Bool, _) => words.format("PROPS_Invalid_Bool", &[&shown]),
            _ => words.format("PROPS_Invalid_Value", &[&shown]),
        }),
    };
    result.map_err(AppError::invalid)
}

/// A comma is a decimal point here, as in the fields of C#. [`FieldType::parse`] takes it for one between thousands: 1,5 would
/// be 15. None when it isn't clear which one is meant.
fn decimal_point(text: &str) -> Option<Cow<'_, str>> {
    match text.matches([',', '.']).count() {
        _ if !text.contains(',') => Some(text.into()),
        1 => Some(text.replace(',', ".").into()),
        _ => None,
    }
}

/// `00 FF 1a`, `00ff1a`, `0x00, 0xFF` and `0 ff`.
fn parse_bytes(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '-')).filter(|word| !word.is_empty()) {
        let digits = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")).unwrap_or(word);
        // Also so that the text can be cut anywhere, and because from_str_radix takes a sign
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        if digits.len() == 1 {
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
        } else if digits.len().is_multiple_of(2) {
            for at in (0..digits.len()).step_by(2) {
                bytes.push(u8::from_str_radix(&digits[at..at + 2], 16).ok()?);
            }
        } else {
            return None;
        }
    }
    Some(bytes)
}

/// The least and the greatest value of an integer or enum.
pub fn integer_range(ty: &FieldType) -> Option<(i128, i128)> {
    macro_rules! range {
        ($type:ty) => {
            (<$type>::MIN as i128, <$type>::MAX as i128)
        };
    }
    Some(match ty {
        FieldType::I8 => range!(i8),
        FieldType::U8 => range!(u8),
        FieldType::I16 => range!(i16),
        FieldType::U16 => range!(u16),
        FieldType::I32 => range!(i32),
        FieldType::U32 => range!(u32),
        FieldType::I64 => range!(i64),
        FieldType::U64 => range!(u64),
        FieldType::Enum(ty) => match ty.repr {
            EnumRepr::I8 => range!(i8),
            EnumRepr::U8 => range!(u8),
            EnumRepr::I16 => range!(i16),
            EnumRepr::U16 => range!(u16),
            EnumRepr::I32 => range!(i32),
            EnumRepr::U32 => range!(u32),
            EnumRepr::I64 => range!(i64),
        },
        FieldType::Optional(inner) => return integer_range(inner),
        _ => return None,
    })
}

/// `Enemy` of `SoulsFormats.MSBE+Part+Enemy`.
pub fn short_name(type_name: &str) -> &str {
    type_name.rsplit(['+', '.']).next().unwrap_or_default()
}

/// What one step of a drag adds, as in the C# property views. `None` for what isn't a number or has parts of its own.
pub fn step_size(ty: &FieldType) -> Option<f64> {
    match ty.required() {
        FieldType::F32 | FieldType::F64 | FieldType::Vector2 | FieldType::Vector3 | FieldType::Vector4 => Some(0.1),
        FieldType::Quaternion => Some(0.01),
        FieldType::Enum(_) => None,
        ty => integer_range(ty).map(|_| 1.0),
    }
}

/// A number after so many steps. A whole number stops at the ends of its range, or of `range`. A float keeps the decimals
/// it has: 0.1 and one step of 0.1 are 0.2, not 0.2000000030.
pub fn step(
    ty: &FieldType,
    value: &Value,
    steps: f64,
    size: f64,
    range: Option<(i128, i128)>,
    words: &Localization,
) -> Result<Value> {
    let by = steps * size;
    let refuse = || AppError::invalid(words.format("PROPS_Invalid_Value", &[&format(value)]));
    if !by.is_finite() {
        return Err(refuse());
    }
    if by == 0.0 {
        return Ok(value.clone());
    }
    if let Some(number) = value.as_integer() {
        let (min, max) = range.or_else(|| integer_range(ty)).ok_or_else(refuse)?;
        // The cast stops at the ends of i128
        let moved = number.saturating_add(by.round() as i128).clamp(min, max);
        return ty.parse(&moved.to_string()).map_err(|_| refuse());
    }
    let text = format(value);
    let number = text.parse::<f64>().ok().filter(|number| number.is_finite()).ok_or_else(refuse)?;
    let decimals = |text: &str| text.split_once('.').map_or(0, |(_, decimals)| decimals.len());
    let decimals = decimals(&text).max(decimals(&size.to_string()));
    // Adding 0 turns -0 into 0
    let rounded = format!("{:.decimals$}", number + by).parse::<f64>().map_err(|_| refuse())? + 0.0;
    ty.parse(&format!("{rounded}")).map_err(|_| refuse())
}
