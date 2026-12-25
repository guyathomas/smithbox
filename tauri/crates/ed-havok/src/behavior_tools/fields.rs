//! The fields of behavior objects as the conditions and steps of the tools see them: the types and values that the maps' mass
//! edit knows, whose steps these are too (`MsbMassEditStep`).

use std::sync::Arc;

use sb_fields::{EnumDesc, EnumOption, EnumRef, EnumRepr, FieldType, Value as Plain};
use sb_havok::reflection::{ArrayShape, IntStorage, Type, TypeKind};
use sb_havok::Value;
use sb_io::Vector4;
use sb_maps::query_core::{enum_name, parse_number, value_text};

use crate::behavior_core::{enum_names, Behavior};
use crate::doc_model::Place;
use crate::properties_ui::values::Kind;

/// The type of a field that has a value of its own, and `None` for those that lead to other objects. A quaternion can't be
/// changed by a step, as in C#.
pub(super) fn type_of(ty: Type<'static>) -> Option<FieldType> {
    if ty.kind() == TypeKind::Array {
        return match ty.array_shape() {
            ArrayShape::Vector4 => Some(FieldType::Vector4),
            ArrayShape::Quaternion => Some(FieldType::Quaternion),
            _ => None,
        };
    }
    let plain = Kind::of(ty)?.ty;
    let Some(repr) = repr(ty) else { return Some(plain) };
    let Some((names, _)) = enum_names(ty) else { return Some(plain) };
    let option = |preset: &sb_havok::reflection::Preset| EnumOption {
        name: preset.name.to_string().into(),
        value: preset.value,
    };
    Some(FieldType::Enum(EnumRef::Shared(Arc::new(EnumDesc {
        // `hkbClipGenerator::PlaybackMode`, which messages call `PlaybackMode`
        name: names.identity.rsplit("::").next().unwrap_or_default().to_owned().into(),
        repr,
        options: names.data().presets.iter().map(option).collect::<Vec<_>>().into(),
        closed: false,
    }))))
}

fn repr(ty: Type) -> Option<EnumRepr> {
    if ty.kind() != TypeKind::Int {
        return None;
    }
    Some(match ty.int_storage() {
        IntStorage::I8 => EnumRepr::I8,
        IntStorage::U8 => EnumRepr::U8,
        IntStorage::I16 => EnumRepr::I16,
        IntStorage::U16 => EnumRepr::U16,
        IntStorage::I32 => EnumRepr::I32,
        IntStorage::U32 => EnumRepr::U32,
        IntStorage::I64 => EnumRepr::I64,
        IntStorage::U64 => return None,
    })
}

pub(super) fn read(havok: Type<'static>, ty: &FieldType, value: &Value) -> Option<Plain> {
    match value {
        Value::Vector4(v) => return Some(Plain::Vector4(*v)),
        Value::Quaternion(v) => return Some(Plain::Quaternion(*v)),
        _ => {}
    }
    let kind = Kind { ty: ty.clone(), ..Kind::of(havok)? };
    kind.read(value, None)?.pop()
}

pub(super) fn write(havok: Type<'static>, old: &Value, new: &Plain) -> Option<Value> {
    match new {
        Plain::Vector4(Vector4 { x, y, z, w }) => Some(Vector4 { x: *x, y: *y, z: *z, w: *w }.into()),
        new => Kind::of(havok)?.write(old, None, std::slice::from_ref(new)),
    }
}

/// A value as a condition compares it.
pub(super) struct Compared {
    pub text: String,
    pub number: Option<f64>,
}

/// The value of a field of an object, by its name with or without `m_`. `None` when the object has no such field.
pub(super) fn compared(behavior: &Behavior, object: &Place, name: &str) -> Option<Compared> {
    let place = object.field(behavior.document, name.strip_prefix("m_").unwrap_or(name))?;
    let (havok, value) = (place.ty(behavior.document)?, place.value(behavior.document)?);
    let plain = type_of(havok).and_then(|ty| read(havok, &ty, &value));
    let Some(plain) = plain else {
        // Of what it leads to only the class can be compared
        let class = place.target(behavior.document).map(|target| behavior.class_name(&target).to_owned());
        return Some(Compared { text: class.unwrap_or_default(), number: None });
    };
    Some(match &plain {
        Plain::Bool(value) => Compared { text: value_text(&plain), number: Some(f64::from(u8::from(*value))) },
        Plain::Enum(value) => Compared { text: enum_name(value).into_owned(), number: Some(value.value as f64) },
        Plain::String(text) => Compared { text: text.clone(), number: None },
        Plain::Vector4(_) | Plain::Quaternion(_) => Compared { text: value_text(&plain), number: None },
        _ => {
            // The number that is shown: 0.1 and not 0.10000000149, which C# compares with
            let text = value_text(&plain);
            Compared { number: parse_number(&text), text }
        }
    })
}
