use crate::{EnumRepr, EnumValue, FieldError, FieldType, Result, Value};
use sb_io::{Color, Quaternion, Vector2, Vector3, Vector4};
use std::fmt;
use std::str::FromStr;

impl FieldType {
    /// The value a person typed. Vectors and colours are `1, 2, 3`, bools also 0 and 1, enums a name or number. Empty
    /// text is an empty string, or nothing where nothing is allowed and it isn't a string.
    ///
    /// As in the fields of the C# program, a single float can have a decimal comma, and full-width digits count. Unlike
    /// there, a number that doesn't fit is refused, and so is one with something else after it.
    pub fn parse(&self, text: &str) -> Result<Value> {
        let invalid = || FieldError::mismatch(self, format!("\"{text}\""));
        let trimmed = text.trim();
        let plain = half_width(trimmed);
        let point = || if plain.contains('.') { plain.clone() } else { plain.replacen(',', ".", 1) };
        macro_rules! number {
            ($type:ty) => {
                Value::from(plain.parse::<$type>().map_err(|_| invalid())?)
            };
        }
        macro_rules! unsigned {
            ($type:ty) => {
                Value::from(if is_minus_zero(&plain) { 0 } else { plain.parse::<$type>().map_err(|_| invalid())? })
            };
        }
        Ok(match self {
            Self::Bool => match plain.as_str() {
                "0" => Value::Bool(false),
                "1" => Value::Bool(true),
                _ => Value::Bool(plain.to_ascii_lowercase().parse().map_err(|_| invalid())?),
            },
            Self::I8 => number!(i8),
            Self::U8 => unsigned!(u8),
            Self::I16 => number!(i16),
            Self::U16 => unsigned!(u16),
            Self::I32 => number!(i32),
            Self::U32 => unsigned!(u32),
            Self::I64 => number!(i64),
            Self::U64 => unsigned!(u64),
            Self::F32 => Value::F32(float(&point(), f32::is_infinite).ok_or_else(invalid)?),
            Self::F64 => Value::F64(float(&point(), f64::is_infinite).ok_or_else(invalid)?),
            Self::String => Value::String(text.to_string()),
            Self::Enum(ty) => {
                let value = ty.value_of(trimmed).or_else(|| plain.parse().ok()).ok_or_else(invalid)?;
                if !EnumRepr::contains(ty.repr, value) {
                    return Err(invalid());
                }
                EnumValue { ty: ty.clone(), value }.into()
            }
            Self::Vector2 | Self::Vector3 | Self::Vector4 | Self::Quaternion => {
                let part = |text: &str| float(text.trim(), f32::is_infinite).ok_or_else(invalid);
                let parts = plain.split(',').map(part).collect::<Result<Vec<_>>>()?;
                match (self, parts.as_slice()) {
                    (Self::Vector2, &[x, y]) => Vector2::new(x, y).into(),
                    (Self::Vector3, &[x, y, z]) => Vector3::new(x, y, z).into(),
                    (Self::Vector4, &[x, y, z, w]) => Vector4::new(x, y, z, w).into(),
                    (Self::Quaternion, &[x, y, z, w]) => Quaternion::new(x, y, z, w).into(),
                    _ => return Err(invalid()),
                }
            }
            Self::Color => {
                let part = |text: &str| text.trim().parse::<u8>().map_err(|_| invalid());
                match *plain.split(',').map(part).collect::<Result<Vec<_>>>()? {
                    [r, g, b] => Color { r, g, b, a: 255 }.into(),
                    [r, g, b, a] => Color { r, g, b, a }.into(),
                    _ => return Err(invalid()),
                }
            }
            Self::Optional(inner) => match inner.required() {
                Self::String => inner.parse(text)?,
                _ if trimmed.is_empty() => Value::Null,
                _ => inner.parse(text)?,
            },
            Self::Array(..) | Self::List(_) | Self::Object(_) | Self::AnyOf(..) => return Err(invalid()),
        })
    }
}

/// Refuses a number that is too large, which Rust and C# would make infinity.
fn float<T: FromStr + Copy>(text: &str, is_infinite: fn(T) -> bool) -> Option<T> {
    let value = text.parse().ok()?;
    (!is_infinite(value) || !text.contains(|c: char| c.is_ascii_digit())).then_some(value)
}

/// .NET takes this for an unsigned number.
fn is_minus_zero(text: &str) -> bool {
    text.strip_prefix('-').is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b == b'0'))
}

/// Turns full-width characters, which Japanese keyboards type, into ASCII.
fn half_width(text: &str) -> String {
    let half = |c: char| match u32::from(c) {
        code @ 0xFF01..=0xFF5E => char::from_u32(code - 0xFF01 + 0x21).unwrap_or(c),
        _ => c,
    };
    text.chars().map(half).collect()
}

/// What a person reads, which `FieldType::parse` takes back for plain values. Floats are as short as they can be
/// without becoming another number.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Null => Ok(()),
            Self::Bool(v) => v.fmt(f),
            Self::I8(v) => v.fmt(f),
            Self::U8(v) => v.fmt(f),
            Self::I16(v) => v.fmt(f),
            Self::U16(v) => v.fmt(f),
            Self::I32(v) => v.fmt(f),
            Self::U32(v) => v.fmt(f),
            Self::I64(v) => v.fmt(f),
            Self::U64(v) => v.fmt(f),
            Self::F32(v) => v.fmt(f),
            Self::F64(v) => v.fmt(f),
            Self::String(v) => f.write_str(v),
            Self::Vector2(v) => write!(f, "{}, {}", v.x, v.y),
            Self::Vector3(v) => write!(f, "{}, {}, {}", v.x, v.y, v.z),
            Self::Vector4(v) => write!(f, "{}, {}, {}, {}", v.x, v.y, v.z, v.w),
            Self::Quaternion(v) => write!(f, "{}, {}, {}, {}", v.x, v.y, v.z, v.w),
            Self::Color(c) => write!(f, "{}, {}, {}, {}", c.r, c.g, c.b, c.a),
            Self::Enum(v) => match v.name() {
                Some(name) => f.write_str(name),
                None => v.value.fmt(f),
            },
            Self::Bytes(bytes) => list(f, bytes),
            Self::Array(items) => list(f, items),
            Self::Object(object) => f.write_str(&object.ty.name),
        }
    }
}

fn list<T: fmt::Display>(f: &mut fmt::Formatter, items: &[T]) -> fmt::Result {
    f.write_str("[")?;
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        item.fmt(f)?;
    }
    f.write_str("]")
}
