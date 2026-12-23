//! What the paramdef formats leave out because it follows from a field's type: its defaults, limits and sizes.

use crate::paramdef::{DefType, EditFlags, Field};
use crate::Value;
use sb_io::{Error, Result};

pub fn default_format(display_type: DefType) -> &'static str {
    match display_type {
        DefType::F32 | DefType::Angle32 | DefType::F64 => "%f",
        DefType::Dummy8 => "",
        _ => "%d",
    }
}

/// `variable` is `ParamDef::variable_editor_value_types`; without it every type uses floats.
pub fn default_default(variable: bool, display_type: DefType) -> Option<Value> {
    if !variable {
        return Some(Value::F32(0.0));
    }
    match display_type {
        DefType::F32 | DefType::Angle32 => Some(Value::F32(0.0)),
        DefType::F64 => Some(Value::F64(0.0)),
        DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => None,
        _ => Some(Value::I32(0)),
    }
}

pub fn default_minimum(variable: bool, display_type: DefType) -> Option<Value> {
    if variable {
        return match display_type {
            DefType::S8 => Some(Value::I32(i8::MIN.into())),
            DefType::S16 => Some(Value::I32(i16::MIN.into())),
            DefType::S32 => Some(Value::I32(i32::MIN)),
            DefType::U8 | DefType::U16 | DefType::U32 | DefType::B32 => Some(Value::I32(0)),
            DefType::F32 | DefType::Angle32 => Some(Value::F32(f32::MIN)),
            DefType::F64 => Some(Value::F64(f64::MIN)),
            DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => None,
        };
    }
    Some(Value::F32(match display_type {
        DefType::S8 => i8::MIN.into(),
        DefType::S16 => i16::MIN.into(),
        DefType::S32 => -2147483520.0, // Smallest representable float greater than i32::MIN
        DefType::U8 | DefType::U16 | DefType::U32 | DefType::B32 | DefType::Dummy8 => 0.0,
        DefType::F32 | DefType::Angle32 | DefType::F64 => f32::MIN,
        DefType::FixStr | DefType::FixStrW => -1.0,
    }))
}

pub fn default_maximum(variable: bool, display_type: DefType) -> Option<Value> {
    if variable {
        return match display_type {
            DefType::S8 => Some(Value::I32(i8::MAX.into())),
            DefType::U8 => Some(Value::I32(u8::MAX.into())),
            DefType::S16 => Some(Value::I32(i16::MAX.into())),
            DefType::U16 => Some(Value::I32(u16::MAX.into())),
            DefType::S32 | DefType::U32 => Some(Value::I32(i32::MAX)), // Yes, u32 uses signed int too (usually)
            DefType::B32 => Some(Value::I32(1)),
            DefType::F32 | DefType::Angle32 => Some(Value::F32(f32::MAX)),
            DefType::F64 => Some(Value::F64(f64::MAX)),
            DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => None,
        };
    }
    Some(Value::F32(match display_type {
        DefType::S8 => i8::MAX.into(),
        DefType::U8 => u8::MAX.into(),
        DefType::S16 => i16::MAX.into(),
        DefType::U16 => u16::MAX.into(),
        DefType::S32 => 2147483520.0, // Largest representable float less than i32::MAX
        DefType::U32 => 4294967040.0, // Largest representable float less than u32::MAX
        DefType::B32 => 1.0,
        DefType::F32 | DefType::Angle32 | DefType::F64 => f32::MAX,
        DefType::Dummy8 => 0.0,
        DefType::FixStr | DefType::FixStrW => 1000000000.0,
    }))
}

pub fn default_increment(variable: bool, display_type: DefType) -> Option<Value> {
    if variable {
        return match display_type {
            DefType::F32 | DefType::Angle32 => Some(Value::F32(0.01)),
            DefType::F64 => Some(Value::F64(0.01)),
            DefType::Dummy8 | DefType::FixStr | DefType::FixStrW => None,
            _ => Some(Value::I32(1)),
        };
    }
    Some(Value::F32(match display_type {
        DefType::F32 | DefType::Angle32 | DefType::F64 => 0.01,
        DefType::Dummy8 => 0.0,
        _ => 1.0,
    }))
}

pub fn default_edit_flags(display_type: DefType) -> EditFlags {
    if display_type == DefType::Dummy8 {
        EditFlags::NONE
    } else {
        EditFlags::WRAP
    }
}

/// Whether fields of the type have a length: dummy8, fixstr and fixstrW.
pub fn is_array_type(display_type: DefType) -> bool {
    matches!(display_type, DefType::Dummy8 | DefType::FixStr | DefType::FixStrW)
}

/// Whether fields of the type may be bit fields.
pub fn is_bit_type(display_type: DefType) -> bool {
    bit_limit(display_type).is_some()
}

pub fn is_signed_bit_type(display_type: DefType) -> bool {
    matches!(display_type, DefType::S8 | DefType::S16 | DefType::S32)
}

/// The size of one element in bytes.
pub fn value_size(display_type: DefType) -> u32 {
    match display_type {
        DefType::S8 | DefType::U8 | DefType::Dummy8 | DefType::FixStr => 1,
        DefType::S16 | DefType::U16 | DefType::FixStrW => 2,
        DefType::S32 | DefType::U32 | DefType::B32 | DefType::F32 | DefType::Angle32 => 4,
        DefType::F64 => 8,
    }
}

/// How many bits the bit fields of a type share, or None if the type can't be a bit field.
pub fn bit_limit(display_type: DefType) -> Option<i32> {
    match display_type {
        DefType::S8 | DefType::U8 | DefType::Dummy8 => Some(8),
        DefType::S16 | DefType::U16 => Some(16),
        DefType::S32 | DefType::U32 => Some(32),
        _ => None,
    }
}

/// A field's default as a cell value. Fails if it is out of range for the type.
pub fn convert_default_value(field: &Field) -> Result<Value> {
    match field.display_type {
        DefType::FixStr | DefType::FixStrW => Ok(Value::Text(String::new())),
        DefType::Dummy8 if field.bit_size == -1 => {
            let length = usize::try_from(field.array_length)
                .map_err(|_| Error::invalid_data(format!("Field {field} has a negative length.")))?;
            Ok(Value::Bytes(vec![0; length]))
        }
        DefType::Dummy8 => Ok(Value::U8(0)),
        display_type => match &field.default {
            Some(default) => default.convert(display_type, field.bit_size != -1),
            None => Value::I32(0).convert(display_type, field.bit_size != -1),
        },
    }
}
