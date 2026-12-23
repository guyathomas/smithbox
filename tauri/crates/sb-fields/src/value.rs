use crate::{EnumRef, FieldError, Object, Result, TypeRef};
use sb_io::{Color, Quaternion, Vector2, Vector3, Vector4};

/// The value of a field, detached from its object.
///
/// Equality is C#'s `Equals`: NaN equals NaN, and 0 equals -0.
#[derive(Debug, Clone, Default)]
pub enum Value {
    /// An absent string, array or object.
    #[default]
    Null,
    Bool(bool),
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F32(f32),
    F64(f64),
    String(String),
    Vector2(Vector2),
    Vector3(Vector3),
    Vector4(Vector4),
    Quaternion(Quaternion),
    Color(Color),
    Enum(EnumValue),
    /// An array or list of bytes.
    Bytes(Vec<u8>),
    /// Any other array or list.
    Array(Vec<Value>),
    Object(Box<ObjectValue>),
}

/// A value of an enum, which may have no name.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumValue {
    pub ty: EnumRef,
    pub value: i64,
}

/// A copy of an object, with a value for each field of its type, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectValue {
    pub ty: TypeRef,
    pub fields: Vec<Value>,
}

impl EnumValue {
    pub fn name(&self) -> Option<&str> {
        self.ty.name_of(self.value)
    }
}

impl ObjectValue {
    /// A new object of the type.
    pub fn new(ty: TypeRef) -> Self {
        let fields = ty.fields.iter().map(|field| field.default.clone()).collect();
        Self { ty, fields }
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.fields.get(self.ty.position(name)?)
    }
}

/// Objects made at run time can keep their fields in one of these.
impl Object for ObjectValue {
    fn object_type(&self) -> TypeRef {
        self.ty.clone()
    }

    fn get_at(&self, index: usize) -> Option<Value> {
        self.fields.get(index).cloned()
    }

    fn set_at(&mut self, index: usize, value: Value) -> Result<()> {
        let len = self.fields.len();
        let (Some(field), Some(slot)) = (self.ty.fields.get(index), self.fields.get_mut(index)) else {
            return Err(FieldError::OutOfRange { index, len });
        };
        *slot = field.ty.convert(value)?;
        Ok(())
    }
}

impl Value {
    /// The value of an integer or enum.
    pub fn as_integer(&self) -> Option<i128> {
        Some(match *self {
            Self::I8(v) => v.into(),
            Self::U8(v) => v.into(),
            Self::I16(v) => v.into(),
            Self::U16(v) => v.into(),
            Self::I32(v) => v.into(),
            Self::U32(v) => v.into(),
            Self::I64(v) => v.into(),
            Self::U64(v) => v.into(),
            Self::Enum(ref v) => v.value.into(),
            _ => return None,
        })
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// How many items an array or list has.
    pub fn len(&self) -> Option<usize> {
        match self {
            Self::Bytes(bytes) => Some(bytes.len()),
            Self::Array(items) => Some(items.len()),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == Some(0)
    }

    pub fn item(&self, index: usize) -> Option<Value> {
        match self {
            Self::Bytes(bytes) => bytes.get(index).map(|&byte| Self::U8(byte)),
            Self::Array(items) => items.get(index).cloned(),
            _ => None,
        }
    }

    /// The named part of a vector or colour (`X`, `R`).
    pub(crate) fn component(&self, name: &str) -> Option<Value> {
        Some(match (self, name) {
            (Self::Vector2(v), "X") => Self::F32(v.x),
            (Self::Vector2(v), "Y") => Self::F32(v.y),
            (Self::Vector3(v), "X") => Self::F32(v.x),
            (Self::Vector3(v), "Y") => Self::F32(v.y),
            (Self::Vector3(v), "Z") => Self::F32(v.z),
            (Self::Vector4(v), "X") => Self::F32(v.x),
            (Self::Vector4(v), "Y") => Self::F32(v.y),
            (Self::Vector4(v), "Z") => Self::F32(v.z),
            (Self::Vector4(v), "W") => Self::F32(v.w),
            (Self::Quaternion(v), "X") => Self::F32(v.x),
            (Self::Quaternion(v), "Y") => Self::F32(v.y),
            (Self::Quaternion(v), "Z") => Self::F32(v.z),
            (Self::Quaternion(v), "W") => Self::F32(v.w),
            (Self::Color(c), "R") => Self::U8(c.r),
            (Self::Color(c), "G") => Self::U8(c.g),
            (Self::Color(c), "B") => Self::U8(c.b),
            (Self::Color(c), "A") => Self::U8(c.a),
            _ => return None,
        })
    }

    pub(crate) fn set_component(&mut self, name: &str, value: Value) -> Result<()> {
        use crate::convert::Convert;
        let float = |slot: &mut f32| {
            *slot = f32::convert(value.clone())?;
            Ok(())
        };
        let byte = |slot: &mut u8| {
            *slot = u8::convert(value.clone())?;
            Ok(())
        };
        match (self, name) {
            (Self::Vector2(v), "X") => float(&mut v.x),
            (Self::Vector2(v), "Y") => float(&mut v.y),
            (Self::Vector3(v), "X") => float(&mut v.x),
            (Self::Vector3(v), "Y") => float(&mut v.y),
            (Self::Vector3(v), "Z") => float(&mut v.z),
            (Self::Vector4(v), "X") => float(&mut v.x),
            (Self::Vector4(v), "Y") => float(&mut v.y),
            (Self::Vector4(v), "Z") => float(&mut v.z),
            (Self::Vector4(v), "W") => float(&mut v.w),
            (Self::Quaternion(v), "X") => float(&mut v.x),
            (Self::Quaternion(v), "Y") => float(&mut v.y),
            (Self::Quaternion(v), "Z") => float(&mut v.z),
            (Self::Quaternion(v), "W") => float(&mut v.w),
            (Self::Color(c), "R") => byte(&mut c.r),
            (Self::Color(c), "G") => byte(&mut c.g),
            (Self::Color(c), "B") => byte(&mut c.b),
            (Self::Color(c), "A") => byte(&mut c.a),
            _ => Err(FieldError::Absent(name.to_string())),
        }
    }
}

fn same(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(a, b)| a == b || (a.is_nan() && b.is_nan()))
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::I8(a), Self::I8(b)) => a == b,
            (Self::U8(a), Self::U8(b)) => a == b,
            (Self::I16(a), Self::I16(b)) => a == b,
            (Self::U16(a), Self::U16(b)) => a == b,
            (Self::I32(a), Self::I32(b)) => a == b,
            (Self::U32(a), Self::U32(b)) => a == b,
            (Self::I64(a), Self::I64(b)) => a == b,
            (Self::U64(a), Self::U64(b)) => a == b,
            (Self::F32(a), Self::F32(b)) => same(&[*a], &[*b]),
            (Self::F64(a), Self::F64(b)) => a == b || (a.is_nan() && b.is_nan()),
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Vector2(a), Self::Vector2(b)) => same(&[a.x, a.y], &[b.x, b.y]),
            (Self::Vector3(a), Self::Vector3(b)) => same(&[a.x, a.y, a.z], &[b.x, b.y, b.z]),
            (Self::Vector4(a), Self::Vector4(b)) => same(&[a.x, a.y, a.z, a.w], &[b.x, b.y, b.z, b.w]),
            (Self::Quaternion(a), Self::Quaternion(b)) => same(&[a.x, a.y, a.z, a.w], &[b.x, b.y, b.z, b.w]),
            (Self::Color(a), Self::Color(b)) => a == b,
            (Self::Enum(a), Self::Enum(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            (Self::Array(a), Self::Array(b)) => a == b,
            (Self::Object(a), Self::Object(b)) => a == b,
            _ => false,
        }
    }
}

macro_rules! from {
    ($($type:ty => $variant:ident),* $(,)?) => {
        $(impl From<$type> for Value {
            fn from(value: $type) -> Self {
                Self::$variant(value)
            }
        })*
    };
}

from! {
    bool => Bool, i8 => I8, u8 => U8, i16 => I16, u16 => U16, i32 => I32, u32 => U32, i64 => I64, u64 => U64,
    f32 => F32, f64 => F64, String => String, Vector2 => Vector2, Vector3 => Vector3, Vector4 => Vector4,
    Quaternion => Quaternion, Color => Color, EnumValue => Enum,
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<ObjectValue> for Value {
    fn from(value: ObjectValue) -> Self {
        Self::Object(Box::new(value))
    }
}
