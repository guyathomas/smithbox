//! Values of Havok files as those that the property grid knows.

use std::sync::Arc;

use sb_fields::{EnumDesc, EnumOption, EnumRef, EnumRepr, EnumValue, FieldType, Value as Plain};
use sb_havok::reflection::{ArrayShape, IntStorage, TemplateValue, Type, TypeKind};
use sb_havok::Value;
use sb_io::Vector4;

/// How a value that has a field of its own is edited: a single one, or a vector, whose parts are floats.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kind {
    /// Of each part.
    pub ty: FieldType,
    /// 0 for a single value.
    pub parts: usize,
    /// What a drag adds for each step.
    pub step: Option<f64>,
    /// An enum whose values are bits.
    pub is_flags: bool,
}

impl Kind {
    fn vector(parts: usize, step: f64) -> Self {
        Self { ty: FieldType::F32, parts, step: Some(step), is_flags: false }
    }

    /// `None` for what has rows of its own, and for what can't be edited.
    pub fn of(ty: Type) -> Option<Self> {
        let single = |ty: FieldType| Self { step: sb_core::props::step_size(&ty), ty, parts: 0, is_flags: false };
        Some(match ty.kind() {
            TypeKind::Bool => single(FieldType::Bool),
            TypeKind::String => single(FieldType::String),
            TypeKind::Float if ty.is_double() => single(FieldType::F64),
            TypeKind::Float => single(FieldType::F32),
            TypeKind::Int => Self { is_flags: is_flags(ty), ..single(integer(ty)) },
            TypeKind::Array => match ty.array_shape() {
                ArrayShape::Vector4 => Self::vector(4, 0.1),
                ArrayShape::Quaternion => Self::vector(4, 0.01),
                _ => return None,
            },
            _ => return None,
        })
    }

    /// Of a row of a matrix.
    pub fn of_row(size: usize) -> Self {
        Self::vector(size, 0.01)
    }

    /// The value as the grid knows it, in parts. `None` when it is of another kind.
    pub fn read(&self, value: &Value, row: Option<usize>) -> Option<Vec<Plain>> {
        let floats = |parts: [f32; 4]| Some(parts[..self.parts].iter().map(|part| Plain::F32(*part)).collect());
        let vector = |v: &Vector4| floats([v.x, v.y, v.z, v.w]);
        match (value, row) {
            (Value::Vector4(v), None) => vector(v),
            (Value::Quaternion(v), None) => floats([v.x, v.y, v.z, v.w]),
            (Value::Matrix3(rows), Some(row)) => vector(rows.get(row)?),
            (Value::Matrix4(rows), Some(row)) => vector(rows.get(row)?),
            (Value::Bool(value), None) => Some(vec![Plain::Bool(*value)]),
            (Value::Int(value), None) => Some(vec![self.integer((*value).into())?]),
            (Value::UInt(value), None) => Some(vec![self.integer((*value).into())?]),
            (Value::Float(value), None) => Some(vec![Plain::F32(*value)]),
            (Value::Double(value), None) => Some(vec![Plain::F64(*value)]),
            // As C# shows null
            (Value::String(value), None) => Some(vec![Plain::String(value.as_deref().unwrap_or_default().to_owned())]),
            _ => None,
        }
    }

    /// An integer as the type has it. `None` when it doesn't fit.
    pub fn integer(&self, value: i128) -> Option<Plain> {
        if let FieldType::Enum(ty) = &self.ty {
            return Some(Plain::Enum(EnumValue { ty: ty.clone(), value: value.try_into().ok()? }));
        }
        self.ty.parse(&value.to_string()).ok()
    }

    /// Puts parts into a copy of the value that they were read from. What isn't among the parts stays, such as the fourth column
    /// of a matrix with three.
    pub fn write(&self, old: &Value, row: Option<usize>, parts: &[Plain]) -> Option<Value> {
        let mut new = old.clone();
        let put = |slots: [&mut f32; 4]| {
            for (slot, part) in slots.into_iter().zip(parts) {
                if let Plain::F32(part) = part {
                    *slot = *part;
                }
            }
        };
        match (&mut new, row) {
            (Value::Vector4(v), None) => put([&mut v.x, &mut v.y, &mut v.z, &mut v.w]),
            (Value::Quaternion(v), None) => put([&mut v.x, &mut v.y, &mut v.z, &mut v.w]),
            (Value::Matrix3(rows), Some(row)) => {
                let v = rows.get_mut(row)?;
                put([&mut v.x, &mut v.y, &mut v.z, &mut v.w]);
            }
            (Value::Matrix4(rows), Some(row)) => {
                let v = rows.get_mut(row)?;
                put([&mut v.x, &mut v.y, &mut v.z, &mut v.w]);
            }
            (new, None) => {
                *new = match parts.first()? {
                    Plain::Bool(value) => (*value).into(),
                    Plain::F32(value) => (*value).into(),
                    Plain::F64(value) => (*value).into(),
                    Plain::String(value) => value.as_str().into(),
                    value => {
                        let value = value.as_integer()?;
                        i64::try_from(value).map(Value::Int).or_else(|_| value.try_into().map(Value::UInt)).ok()?
                    }
                }
            }
            _ => return None,
        }
        Some(new)
    }
}

fn is_flags(ty: Type) -> bool {
    let mut current = Some(ty);
    while let Some(ty) = current {
        let is_bits = |value: &TemplateValue| matches!(value, TemplateValue::Type(_));
        if ty.data().template_parameters.iter().any(|p| &*p.name == "BITS" && is_bits(&p.value)) {
            return ty.enum_type().is_some();
        }
        current = ty.parent();
    }
    false
}

fn integer(ty: Type) -> FieldType {
    let (plain, repr) = match ty.int_storage() {
        IntStorage::I8 => (FieldType::I8, EnumRepr::I8),
        IntStorage::U8 => (FieldType::U8, EnumRepr::U8),
        IntStorage::I16 => (FieldType::I16, EnumRepr::I16),
        IntStorage::U16 => (FieldType::U16, EnumRepr::U16),
        IntStorage::I32 => (FieldType::I32, EnumRepr::I32),
        IntStorage::U32 => (FieldType::U32, EnumRepr::U32),
        IntStorage::I64 => (FieldType::I64, EnumRepr::I64),
        // The grid has no enums of such numbers
        IntStorage::U64 => return FieldType::U64,
    };
    let Some(of) = ty.enum_type() else { return plain };
    let option = |preset: &sb_havok::reflection::Preset| EnumOption {
        name: preset.name.to_string().into(),
        value: preset.value,
    };
    FieldType::Enum(EnumRef::Shared(Arc::new(EnumDesc {
        name: of.identity.to_string().into(),
        repr,
        options: of.data().presets.iter().map(option).collect::<Vec<_>>().into(),
        closed: false,
    })))
}
