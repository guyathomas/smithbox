//! The JSON form, which the interface, the clipboard and saved files share. It must stay as it is:
//!
//! - fields under their C# name, in declaration order, hidden ones left out;
//! - 64-bit integers as strings, since JavaScript would round them;
//! - NaN and infinities as `"NaN"`, `"Infinity"` and `"-Infinity"`; a NaN with other bits than usual as
//!   `"NaN(7FC00001)"`;
//! - enums as their number, vectors as `{"x", "y", "z"}`, colours as `{"r", "g", "b", "a"}`;
//! - objects that are one of several types with their full C# type name under `"$type"`, first.

use crate::{
    Access, Attribute, EnumDesc, EnumValue, FieldDesc, FieldError, FieldType, ObjectValue, Result, TypeDesc, Value,
};
use sb_io::{Color, Quaternion, Vector2, Vector3, Vector4};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::Value as Json;

const TYPE: &str = "$type";

struct Float32(f32);
struct Float64(f64);

impl Serialize for Float32 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = self.0;
        if value.is_nan() && value.to_bits() != f32::NAN.to_bits() {
            return serializer.collect_str(&format_args!("NaN({:08X})", value.to_bits()));
        }
        if let Some(name) = special_name(value.into()) {
            return serializer.serialize_str(name);
        }
        // 0.1 rather than 0.10000000149011612, except for the few numbers (7.038531e-26) whose short form becomes another
        // one when read as an f64 first
        let short = value.to_string().parse().unwrap_or(f64::from(value));
        serializer.serialize_f64(if short as f32 == value { short } else { value.into() })
    }
}

impl Serialize for Float64 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = self.0;
        if value.is_nan() && value.to_bits() != f64::NAN.to_bits() {
            return serializer.collect_str(&format_args!("NaN({:016X})", value.to_bits()));
        }
        match special_name(value) {
            Some(name) => serializer.serialize_str(name),
            None => serializer.serialize_f64(value),
        }
    }
}

fn special_name(value: f64) -> Option<&'static str> {
    match value {
        v if v.is_nan() => Some("NaN"),
        f64::INFINITY => Some("Infinity"),
        f64::NEG_INFINITY => Some("-Infinity"),
        _ => None,
    }
}

fn parts<S: Serializer>(serializer: S, parts: &[(&str, f32)]) -> Result<S::Ok, S::Error> {
    serializer.collect_map(parts.iter().map(|(name, value)| (name, Float32(*value))))
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_none(),
            Self::Bool(v) => serializer.serialize_bool(*v),
            Self::I8(v) => serializer.serialize_i8(*v),
            Self::U8(v) => serializer.serialize_u8(*v),
            Self::I16(v) => serializer.serialize_i16(*v),
            Self::U16(v) => serializer.serialize_u16(*v),
            Self::I32(v) => serializer.serialize_i32(*v),
            Self::U32(v) => serializer.serialize_u32(*v),
            Self::I64(v) => serializer.collect_str(v),
            Self::U64(v) => serializer.collect_str(v),
            Self::F32(v) => Float32(*v).serialize(serializer),
            Self::F64(v) => Float64(*v).serialize(serializer),
            Self::String(v) => serializer.serialize_str(v),
            Self::Vector2(v) => parts(serializer, &[("x", v.x), ("y", v.y)]),
            Self::Vector3(v) => parts(serializer, &[("x", v.x), ("y", v.y), ("z", v.z)]),
            Self::Vector4(v) => parts(serializer, &[("x", v.x), ("y", v.y), ("z", v.z), ("w", v.w)]),
            Self::Quaternion(v) => parts(serializer, &[("x", v.x), ("y", v.y), ("z", v.z), ("w", v.w)]),
            Self::Color(c) => c.serialize(serializer),
            Self::Enum(v) => serializer.serialize_i64(v.value),
            Self::Bytes(bytes) => {
                let mut seq = serializer.serialize_seq(Some(bytes.len()))?;
                for byte in bytes {
                    seq.serialize_element(byte)?;
                }
                seq.end()
            }
            Self::Array(items) => serializer.collect_seq(items),
            Self::Object(object) => object.serialize(serializer),
        }
    }
}

impl Serialize for ObjectValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        if self.ty.variant_of.is_some() {
            map.serialize_entry(TYPE, &self.ty.name)?;
        }
        for (field, value) in self.ty.fields.iter().zip(&self.fields) {
            if field.access != Access::Hidden {
                map.serialize_entry(&field.name, value)?;
            }
        }
        map.end()
    }
}

impl FieldType {
    /// Takes a value from its JSON form. Fields missing from an object get their default, unknown ones are ignored.
    pub fn from_json(&self, json: &Json) -> Result<Value> {
        let invalid = || FieldError::mismatch(self, json);
        let member = |name: &str| json.get(name).and_then(float32).ok_or_else(invalid);
        macro_rules! integer {
            ($type:ty) => {
                Value::from(integer(json).and_then(|v| <$type>::try_from(v).ok()).ok_or_else(invalid)?)
            };
        }
        Ok(match self {
            Self::Bool => Value::Bool(json.as_bool().ok_or_else(invalid)?),
            Self::I8 => integer!(i8),
            Self::U8 => integer!(u8),
            Self::I16 => integer!(i16),
            Self::U16 => integer!(u16),
            Self::I32 => integer!(i32),
            Self::U32 => integer!(u32),
            Self::I64 => integer!(i64),
            Self::U64 => integer!(u64),
            Self::F32 => Value::F32(float32(json).ok_or_else(invalid)?),
            Self::F64 => Value::F64(float64(json).ok_or_else(invalid)?),
            Self::String => Value::String(json.as_str().ok_or_else(invalid)?.to_string()),
            Self::Vector2 => Vector2::new(member("x")?, member("y")?).into(),
            Self::Vector3 => Vector3::new(member("x")?, member("y")?, member("z")?).into(),
            Self::Vector4 => Vector4::new(member("x")?, member("y")?, member("z")?, member("w")?).into(),
            Self::Quaternion => Quaternion::new(member("x")?, member("y")?, member("z")?, member("w")?).into(),
            Self::Color => {
                let part = |name: &str| {
                    json.get(name).and_then(Json::as_u64).and_then(|v| u8::try_from(v).ok()).ok_or_else(invalid)
                };
                Color { r: part("r")?, g: part("g")?, b: part("b")?, a: part("a")? }.into()
            }
            Self::Enum(ty) => {
                let value = json.as_str().and_then(|name| ty.value_of(name)).or_else(|| json.as_i64());
                match value {
                    Some(value) if ty.repr.contains(value) => EnumValue { ty: ty.clone(), value }.into(),
                    _ => return Err(invalid()),
                }
            }
            Self::Array(element, len) => match json {
                Json::Array(items) if items.len() == *len => element.items_from_json(items)?,
                _ => return Err(invalid()),
            },
            Self::List(element) => element.items_from_json(json.as_array().ok_or_else(invalid)?)?,
            Self::Object(ty) => ObjectValue::fields_from_json(ty, json).ok_or_else(invalid)??.into(),
            Self::AnyOf(_, types) => {
                let name = json.get(TYPE).and_then(Json::as_str).ok_or_else(invalid)?;
                let ty = types.iter().find(|ty| ty.name == name).ok_or_else(invalid)?;
                ObjectValue::fields_from_json(ty, json).ok_or_else(invalid)??.into()
            }
            Self::Optional(inner) => match json {
                Json::Null => Value::Null,
                json => inner.from_json(json)?,
            },
        })
    }

    fn items_from_json(&self, items: &[Json]) -> Result<Value> {
        let items = items.iter().map(|item| self.from_json(item)).collect::<Result<Vec<_>>>()?;
        Self::List(Box::new(self.clone())).convert(Value::Array(items))
    }
}

impl ObjectValue {
    /// Takes an object of a known type from its JSON form.
    pub fn from_json(ty: &crate::TypeRef, json: &Json) -> Result<Self> {
        Self::fields_from_json(ty, json).ok_or_else(|| FieldError::mismatch(&ty.name, json))?
    }

    fn fields_from_json(ty: &crate::TypeRef, json: &Json) -> Option<Result<Self>> {
        let map = json.as_object()?;
        let field = |field: &FieldDesc| match map.get(field.name.as_ref()) {
            Some(json) if field.access != Access::Hidden => field.ty.from_json(json),
            _ => Ok(field.default.clone()),
        };
        let fields = ty.fields.iter().map(field).collect::<Result<Vec<_>>>();
        Some(fields.map(|fields| Self { ty: ty.clone(), fields }))
    }
}

fn integer(json: &Json) -> Option<i128> {
    match json {
        Json::Number(number) => number.as_i64().map(i128::from).or_else(|| number.as_u64().map(i128::from)),
        Json::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn nan_bits(json: &Json, digits: usize) -> Option<u64> {
    let text = json.as_str()?.strip_prefix("NaN(")?.strip_suffix(')')?;
    (text.len() == digits).then(|| u64::from_str_radix(text, 16).ok())?
}

fn float32(json: &Json) -> Option<f32> {
    match nan_bits(json, 8) {
        Some(bits) => Some(f32::from_bits(bits as u32)).filter(|value| value.is_nan()),
        None => {
            let value = float(json)?;
            let single = value as f32;
            // A number that is too large isn't infinity
            (value.is_infinite() || !single.is_infinite()).then_some(single)
        }
    }
}

fn float64(json: &Json) -> Option<f64> {
    match nan_bits(json, 16) {
        Some(bits) => Some(f64::from_bits(bits)).filter(|value| value.is_nan()),
        None => float(json),
    }
}

fn float(json: &Json) -> Option<f64> {
    match json {
        Json::Number(number) => number.as_f64(),
        Json::String(text) => match text.as_str() {
            "NaN" => Some(f64::NAN),
            "Infinity" => Some(f64::INFINITY),
            "-Infinity" => Some(f64::NEG_INFINITY),
            _ => None,
        },
        _ => None,
    }
}

// ---- Descriptors, for the interface ----

/// `{"name", "variantOf", "fields"}`, without the hidden fields.
impl Serialize for TypeDesc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &self.name)?;
        if let Some(name) = &self.variant_of {
            map.serialize_entry("variantOf", name)?;
        }
        map.serialize_entry("fields", &self.visible().map(|(_, field)| field).collect::<Vec<_>>())?;
        map.end()
    }
}

/// `{"name", "type", "default", "access", "attributes"}`, each attribute being `{"name", "args": {name: value}}`.
impl Serialize for FieldDesc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &self.name)?;
        map.serialize_entry("type", &self.ty)?;
        map.serialize_entry("default", &self.default)?;
        let access = match self.access {
            Access::ReadWrite => "readWrite",
            Access::PrivateSet => "privateSet",
            Access::ReadOnly => "readOnly",
            Access::Hidden => "hidden",
        };
        map.serialize_entry("access", access)?;
        let attribute = |attribute: &Attribute| {
            let args = attribute.args.iter().map(|(name, value)| (name.to_string(), Json::from(value.as_ref())));
            serde_json::json!({ "name": attribute.name, "args": args.collect::<serde_json::Map<_, _>>() })
        };
        map.serialize_entry("attributes", &self.attributes.iter().map(attribute).collect::<Vec<_>>())?;
        map.end()
    }
}

/// `{"kind"}`, with `"name"`, `"length"`, `"element"` or `"types"` where the kind has one, and `"optional": true` if it
/// can be null. Objects are given by name only.
impl Serialize for FieldType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        let ty = self.required();
        match ty {
            Self::Enum(desc) => {
                map.serialize_entry("kind", "enum")?;
                map.serialize_entry("enum", &**desc)?;
            }
            Self::Array(element, len) => {
                map.serialize_entry("kind", "array")?;
                map.serialize_entry("length", len)?;
                map.serialize_entry("element", element)?;
            }
            Self::List(element) => {
                map.serialize_entry("kind", "list")?;
                map.serialize_entry("element", element)?;
            }
            Self::Object(desc) => {
                map.serialize_entry("kind", "object")?;
                map.serialize_entry("name", &desc.name)?;
            }
            Self::AnyOf(name, types) => {
                map.serialize_entry("kind", "anyOf")?;
                map.serialize_entry("name", name)?;
                map.serialize_entry("types", &types.iter().map(|ty| ty.name.clone()).collect::<Vec<_>>())?;
            }
            plain => map.serialize_entry("kind", &plain.to_string())?,
        }
        if !std::ptr::eq(ty, self) {
            map.serialize_entry("optional", &true)?;
        }
        map.end()
    }
}

/// `{"name", "options": [{"name", "value"}]}`.
impl Serialize for EnumDesc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &self.name)?;
        let options: Vec<_> = self
            .options
            .iter()
            .map(|option| serde_json::json!({ "name": option.name, "value": option.value }))
            .collect();
        map.serialize_entry("options", &options)?;
        map.end()
    }
}
