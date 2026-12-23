use crate::dotnet;
use crate::paramdef::DefType;
use sb_io::{Error, Result};
use serde::Serialize;
use std::fmt::{self, Display};

/// The value of a cell, or of a field's default, minimum, maximum or increment. The variant is the type C# boxes.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Value {
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    F32(f32),
    F64(f64),
    Bytes(Vec<u8>),
    Text(String),
}

/// Values are equal when the type is the same too. Unlike Rust's floats, NaN equals itself, as in .NET, so a cell
/// never counts as changed when it wasn't.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::I8(a), Self::I8(b)) => a == b,
            (Self::U8(a), Self::U8(b)) => a == b,
            (Self::I16(a), Self::I16(b)) => a == b,
            (Self::U16(a), Self::U16(b)) => a == b,
            (Self::I32(a), Self::I32(b)) => a == b,
            (Self::U32(a), Self::U32(b)) => a == b,
            (Self::F32(a), Self::F32(b)) => a == b || a.is_nan() && b.is_nan(),
            (Self::F64(a), Self::F64(b)) => a == b || a.is_nan() && b.is_nan(),
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            (Self::Text(a), Self::Text(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Value {}

/// The text the Param Editor shows and exports: .NET's number formats, and `[1|2|3]` for byte arrays.
impl Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::I8(v) => write!(f, "{v}"),
            Self::U8(v) => write!(f, "{v}"),
            Self::I16(v) => write!(f, "{v}"),
            Self::U16(v) => write!(f, "{v}"),
            Self::I32(v) => write!(f, "{v}"),
            Self::U32(v) => write!(f, "{v}"),
            Self::F32(v) => f.write_str(&dotnet::format_f32(*v)),
            Self::F64(v) => f.write_str(&dotnet::format_f64(*v)),
            Self::Bytes(bytes) => {
                f.write_str("[")?;
                for (i, byte) in bytes.iter().enumerate() {
                    write!(f, "{}{byte}", if i > 0 { "|" } else { "" })?;
                }
                f.write_str("]")
            }
            Self::Text(text) => f.write_str(text),
        }
    }
}

macro_rules! to_integer {
    ($name:ident, $type:ty) => {
        /// Fails if the value is out of range. Halves round to the even number.
        pub fn $name(&self) -> Result<$type> {
            if let Self::Text(text) = self {
                return dotnet::parse_integer(text);
            }
            let value = match self {
                Self::F32(v) => round_to_integer(f64::from(*v)),
                Self::F64(v) => round_to_integer(*v),
                _ => self.integer(),
            };
            value
                .ok_or_else(|| self.not_convertible())?
                .try_into()
                .map_err(|_| Error::invalid_data(format!("{self} is too large or too small for its type.")))
        }
    };
}

/// Conversions between types, as .NET's `Convert` does them.
impl Value {
    to_integer!(to_i8, i8);
    to_integer!(to_u8, u8);
    to_integer!(to_i16, i16);
    to_integer!(to_u16, u16);
    to_integer!(to_i32, i32);
    to_integer!(to_u32, u32);

    pub fn to_f32(&self) -> Result<f32> {
        match self {
            Self::F32(v) => Ok(*v),
            Self::F64(v) => Ok(*v as f32),
            Self::Text(text) => dotnet::parse_f32(text),
            _ => self.integer().map(|v| v as f32).ok_or_else(|| self.not_convertible()),
        }
    }

    pub fn to_f64(&self) -> Result<f64> {
        match self {
            Self::F32(v) => Ok((*v).into()),
            Self::F64(v) => Ok(*v),
            Self::Text(text) => dotnet::parse_f64(text),
            _ => self.integer().map(|v| v as f64).ok_or_else(|| self.not_convertible()),
        }
    }

    /// Converts to the type a cell of a field holds. A dummy8 that isn't a bit field holds bytes, which nothing else
    /// converts to.
    pub fn convert(&self, display_type: DefType, is_bit_field: bool) -> Result<Self> {
        Ok(match display_type {
            DefType::S8 => Self::I8(self.to_i8()?),
            DefType::U8 => Self::U8(self.to_u8()?),
            DefType::S16 => Self::I16(self.to_i16()?),
            DefType::U16 => Self::U16(self.to_u16()?),
            DefType::S32 | DefType::B32 => Self::I32(self.to_i32()?),
            DefType::U32 => Self::U32(self.to_u32()?),
            DefType::F32 | DefType::Angle32 => Self::F32(self.to_f32()?),
            DefType::F64 => Self::F64(self.to_f64()?),
            DefType::FixStr | DefType::FixStrW => match self {
                Self::Bytes(_) => return Err(self.not_convertible()),
                _ => Self::Text(self.to_string()),
            },
            DefType::Dummy8 if is_bit_field => Self::U8(self.to_u8()?),
            DefType::Dummy8 => match self {
                Self::Bytes(_) => self.clone(),
                _ => return Err(self.not_convertible()),
            },
        })
    }

    /// Reads the `[1|2|3]` text of a byte array. Fails if there aren't as many bytes as expected.
    pub fn parse_bytes(text: &str, length: usize) -> Result<Self> {
        let bytes = text
            .strip_prefix('[')
            .and_then(|t| t.strip_suffix(']'))
            .ok_or_else(|| Error::invalid_data(format!("\"{text}\" is not a byte array like [0|0].")))?
            .split('|')
            .map(dotnet::parse_integer)
            .collect::<Result<Vec<u8>>>()?;
        if bytes.len() != length {
            return Err(Error::invalid_data(format!("Expected {length} bytes, got {}.", bytes.len())));
        }
        Ok(Self::Bytes(bytes))
    }

    fn integer(&self) -> Option<i64> {
        Some(match self {
            Self::I8(v) => (*v).into(),
            Self::U8(v) => (*v).into(),
            Self::I16(v) => (*v).into(),
            Self::U16(v) => (*v).into(),
            Self::I32(v) => (*v).into(),
            Self::U32(v) => (*v).into(),
            _ => return None,
        })
    }

    fn not_convertible(&self) -> Error {
        Error::invalid_data(format!("{self} can't be converted to the type of the field."))
    }
}

/// None for NaN and values far outside every type's range.
fn round_to_integer(value: f64) -> Option<i64> {
    let rounded = value.round_ties_even();
    (rounded.abs() < 1e18).then_some(rounded as i64)
}
