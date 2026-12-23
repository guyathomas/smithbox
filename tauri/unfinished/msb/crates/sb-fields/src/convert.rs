use crate::{EnumValue, FieldError, FieldType, ObjectValue, Result, Value};
use sb_io::{Color, Quaternion, Vector2, Vector3, Vector4};

/// Conversion of a value to a plain Rust type, refusing whatever wouldn't fit. Text isn't parsed: use
/// [`FieldType::parse`] for what a person typed.
pub(crate) trait Convert: Sized {
    const TYPE: FieldType;

    fn convert(value: Value) -> Result<Self>;
}

/// The whole number a value stands for, if it is one.
fn whole(value: &Value) -> Option<i128> {
    // Every whole number up to here is exact in an f64; beyond it, the text the number came from isn't known
    const EXACT: f64 = 9_007_199_254_740_992.0;
    let float = match *value {
        Value::Bool(v) => return Some(v.into()),
        Value::F32(v) => v.into(),
        Value::F64(v) => v,
        _ => return value.as_integer(),
    };
    (float.fract() == 0.0 && float.abs() <= EXACT).then_some(float as i128)
}

macro_rules! convert_integer {
    ($($type:ty => $variant:ident),*) => {
        $(impl Convert for $type {
            const TYPE: FieldType = FieldType::$variant;

            fn convert(value: Value) -> Result<Self> {
                whole(&value)
                    .and_then(|whole| <$type>::try_from(whole).ok())
                    .ok_or_else(|| FieldError::mismatch(Self::TYPE, value))
            }
        })*
    };
}

convert_integer!(i8 => I8, u8 => U8, i16 => I16, u16 => U16, i32 => I32, u32 => U32, i64 => I64, u64 => U64);

macro_rules! convert_float {
    ($($type:ty => $variant:ident),*) => {
        $(impl Convert for $type {
            const TYPE: FieldType = FieldType::$variant;

            /// Rounds to the nearest value there is, but doesn't make a finite number infinite.
            fn convert(value: Value) -> Result<Self> {
                let converted = match &value {
                    Value::F32(v) => *v as $type,
                    Value::F64(v) if v.is_finite() && !(*v as $type).is_finite() => {
                        return Err(FieldError::mismatch(Self::TYPE, value));
                    }
                    Value::F64(v) => *v as $type,
                    _ => match value.as_integer() {
                        Some(v) => v as $type,
                        None => return Err(FieldError::mismatch(Self::TYPE, value)),
                    },
                };
                Ok(converted)
            }
        })*
    };
}

convert_float!(f32 => F32, f64 => F64);

macro_rules! convert_same {
    ($($type:ty => $variant:ident),*) => {
        $(impl Convert for $type {
            const TYPE: FieldType = FieldType::$variant;

            fn convert(value: Value) -> Result<Self> {
                match value {
                    Value::$variant(value) => Ok(value),
                    value => Err(FieldError::mismatch(Self::TYPE, value)),
                }
            }
        })*
    };
}

convert_same!(
    String => String, Vector2 => Vector2, Vector3 => Vector3, Vector4 => Vector4, Quaternion => Quaternion,
    Color => Color
);

impl Convert for bool {
    const TYPE: FieldType = FieldType::Bool;

    fn convert(value: Value) -> Result<Self> {
        match whole(&value) {
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(FieldError::mismatch(Self::TYPE, value)),
        }
    }
}

impl FieldType {
    /// The value as this type, if it can hold it without losing anything but a float's precision.
    pub fn convert(&self, value: Value) -> Result<Value> {
        Ok(match self {
            Self::Bool => bool::convert(value)?.into(),
            Self::I8 => i8::convert(value)?.into(),
            Self::U8 => u8::convert(value)?.into(),
            Self::I16 => i16::convert(value)?.into(),
            Self::U16 => u16::convert(value)?.into(),
            Self::I32 => i32::convert(value)?.into(),
            Self::U32 => u32::convert(value)?.into(),
            Self::I64 => i64::convert(value)?.into(),
            Self::U64 => u64::convert(value)?.into(),
            Self::F32 => f32::convert(value)?.into(),
            Self::F64 => f64::convert(value)?.into(),
            Self::String => String::convert(value)?.into(),
            Self::Vector2 => Vector2::convert(value)?.into(),
            Self::Vector3 => Vector3::convert(value)?.into(),
            Self::Vector4 => Vector4::convert(value)?.into(),
            Self::Quaternion => Quaternion::convert(value)?.into(),
            Self::Color => Color::convert(value)?.into(),
            Self::Enum(ty) => match whole(&value).and_then(|whole| i64::try_from(whole).ok()) {
                Some(number) if ty.repr.contains(number) => EnumValue { ty: ty.clone(), value: number }.into(),
                _ => return Err(FieldError::mismatch(self, value)),
            },
            Self::Array(element, len) => {
                if value.len() != Some(*len) {
                    return Err(FieldError::mismatch(self, value));
                }
                element.convert_items(value)?
            }
            Self::List(element) => {
                if value.len().is_none() {
                    return Err(FieldError::mismatch(self, value));
                }
                element.convert_items(value)?
            }
            Self::Object(ty) => match value {
                Value::Object(object) if object.ty == *ty => object.checked()?.into(),
                value => return Err(FieldError::mismatch(self, value)),
            },
            Self::AnyOf(_, types) => match value {
                Value::Object(object) if types.contains(&object.ty) => object.checked()?.into(),
                value => return Err(FieldError::mismatch(self, value)),
            },
            Self::Optional(inner) => match value {
                Value::Null => Value::Null,
                value => inner.convert(value)?,
            },
        })
    }

    fn convert_items(&self, value: Value) -> Result<Value> {
        let items = match value {
            Value::Bytes(bytes) if matches!(self, Self::U8) => return Ok(Value::Bytes(bytes)),
            Value::Bytes(bytes) => bytes.into_iter().map(Value::U8).collect(),
            Value::Array(items) => items,
            value => return Err(FieldError::mismatch(self, value)),
        };
        if matches!(self, Self::U8) {
            return Ok(Value::Bytes(items.into_iter().map(u8::convert).collect::<Result<_>>()?));
        }
        Ok(Value::Array(items.into_iter().map(|item| self.convert(item)).collect::<Result<_>>()?))
    }
}

impl ObjectValue {
    fn checked(self) -> Result<Self> {
        if self.fields.len() != self.ty.fields.len() {
            return Err(FieldError::mismatch(&self.ty.name, "an object with other fields"));
        }
        let fields = self.fields.into_iter().zip(&self.ty.fields).map(|(value, field)| field.ty.convert(value));
        Ok(Self { fields: fields.collect::<Result<_>>()?, ty: self.ty.clone() })
    }
}
