use crate::{EnumRepr, EnumValue, FieldError, FieldType, Result, Value};
use sb_io::{Color, Quaternion, Vector2, Vector3, Vector4};
use std::fmt;

impl FieldType {
    /// The value a person typed. Vectors and colours are `1, 2, 3`, bools also 0 and 1, enums a name or number. Empty
    /// text is an empty string, or nothing where nothing is allowed and it isn't a string.
    pub fn parse(&self, text: &str) -> Result<Value> {
        let invalid = || FieldError::mismatch(self, format!("\"{text}\""));
        let trimmed = text.trim();
        macro_rules! number {
            ($type:ty) => {
                Value::from(trimmed.parse::<$type>().map_err(|_| invalid())?)
            };
        }
        let float = |text: &str| text.trim().parse::<f32>().map_err(|_| invalid());
        Ok(match self {
            Self::Bool => match trimmed {
                "0" => Value::Bool(false),
                "1" => Value::Bool(true),
                _ => Value::Bool(trimmed.to_ascii_lowercase().parse().map_err(|_| invalid())?),
            },
            Self::I8 => number!(i8),
            Self::U8 => number!(u8),
            Self::I16 => number!(i16),
            Self::U16 => number!(u16),
            Self::I32 => number!(i32),
            Self::U32 => number!(u32),
            Self::I64 => number!(i64),
            Self::U64 => number!(u64),
            Self::F32 => number!(f32),
            Self::F64 => number!(f64),
            Self::String => Value::String(text.to_string()),
            Self::Enum(ty) => {
                let value = ty.value_of(trimmed).or_else(|| trimmed.parse().ok()).ok_or_else(invalid)?;
                if !EnumRepr::contains(ty.repr, value) {
                    return Err(invalid());
                }
                EnumValue { ty: ty.clone(), value }.into()
            }
            Self::Vector2 | Self::Vector3 | Self::Vector4 | Self::Quaternion => {
                let parts = trimmed.split(',').map(float).collect::<Result<Vec<_>>>()?;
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
                match *trimmed.split(',').map(part).collect::<Result<Vec<_>>>()? {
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
