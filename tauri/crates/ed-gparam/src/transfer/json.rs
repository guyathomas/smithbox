//! Files, groups, fields and values as the JSON that the C# program writes and reads (`GparamJSON.cs`). What it leaves out may be
//! missing here too, and what it doesn't know is skipped.

use base64::prelude::{Engine, BASE64_STANDARD};
use sb_containers::DcxType;
use sb_io::{Color, Vector2, Vector3, Vector4};
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Gparam, GparamVersion, Param, UnkParamExtra};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;

use crate::gparam_core::{Value, ValueRow, ValueType};

pub type JsonResult<T> = Result<T, serde_json::Error>;

/// Null is what is missing: an empty list or text.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(json: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(json)?.unwrap_or_default())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct FileJson {
    version: i32,
    #[serde(rename = "Unk0D")]
    unk0d: bool,
    count14: i32,
    #[serde(deserialize_with = "or_default")]
    params: Vec<Option<GroupJson>>,
    #[serde(serialize_with = "to_base64", deserialize_with = "from_base64")]
    data30: Vec<u8>,
    #[serde(deserialize_with = "or_default")]
    unk_param_extras: Vec<Option<ExtraJson>>,
    unk40: f32,
    unk50: f32,
    wide_strings: bool,
    /// Only files of Dark Souls II have it.
    #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "to_base64", deserialize_with = "from_base64")]
    padding: Vec<u8>,
    /// Written for the C# program. A file keeps its own.
    compression: i32,
}

impl Default for FileJson {
    fn default() -> Self {
        Self {
            version: 0,
            unk0d: true,
            count14: 0,
            params: Vec::new(),
            data30: Vec::new(),
            unk_param_extras: Vec::new(),
            unk40: 0.0,
            unk50: 0.0,
            wide_strings: false,
            padding: Vec::new(),
            compression: 0,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ExtraJson {
    group_index: i32,
    #[serde(deserialize_with = "or_default")]
    ids: Vec<i32>,
    unk0c: i32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct GroupJson {
    #[serde(deserialize_with = "or_default")]
    fields: Vec<Option<FieldJson>>,
    key: Text,
    #[serde(deserialize_with = "or_default")]
    name: String,
    #[serde(deserialize_with = "or_default")]
    comments: Vec<String>,
}

/// A key. Null isn't one, but a missing one is empty.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Text(Option<String>);

impl Default for Text {
    fn default() -> Self {
        Self(Some(String::new()))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", bound(deserialize = "T: JsonValue"))]
struct FieldOf<T: JsonValue> {
    #[serde(default)]
    key: Text,
    #[serde(default, deserialize_with = "or_default")]
    name: String,
    #[serde(default = "Vec::new", deserialize_with = "rows")]
    values: Vec<RowOf<T>>,
    #[serde(default)]
    capacity: i16,
    #[serde(default)]
    unk: i16,
}

fn rows<'de, D: Deserializer<'de>, T: JsonValue>(json: D) -> Result<Vec<RowOf<T>>, D::Error> {
    Ok(Option::deserialize(json)?.unwrap_or_default())
}

#[derive(Serialize, Deserialize)]
#[serde(bound(deserialize = "T: JsonValue"))]
struct RowOf<T: JsonValue> {
    #[serde(rename = "ID", default)]
    id: i32,
    #[serde(rename = "TimeOfDay", default)]
    time_of_day: f32,
    #[serde(rename = "Value", default, with = "as_json")]
    value: T,
}

mod as_json {
    use super::*;

    pub fn serialize<S: Serializer, T: JsonValue>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
        value.to_json().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: JsonValue>(deserializer: D) -> Result<T, D::Error> {
        T::Json::deserialize(deserializer).map(T::from_json)
    }
}

/// A value of a field, and what stands for it in the JSON.
trait JsonValue: Default + Clone {
    type Json: Serialize + DeserializeOwned;
    fn to_json(&self) -> Self::Json;
    fn from_json(json: Self::Json) -> Self;
}

macro_rules! plain {
    ($($type:ty)*) => {
        $(impl JsonValue for $type {
            type Json = Self;
            fn to_json(&self) -> Self {
                self.clone()
            }
            fn from_json(json: Self) -> Self {
                json
            }
        })*
    };
}

plain!(i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 bool);

impl JsonValue for String {
    type Json = Option<Self>;
    fn to_json(&self) -> Self::Json {
        Some(self.clone())
    }
    fn from_json(json: Self::Json) -> Self {
        json.unwrap_or_default()
    }
}

macro_rules! vectors {
    ($($json:ident($type:ident): $($part:ident)*;)*) => {
        $(
            #[derive(Default, Serialize, Deserialize)]
            #[serde(rename_all = "PascalCase", default)]
            struct $json { $($part: f32,)* }

            impl JsonValue for $type {
                type Json = $json;
                fn to_json(&self) -> $json {
                    $json { $($part: self.$part,)* }
                }
                fn from_json(json: $json) -> Self {
                    Self { $($part: json.$part,)* }
                }
            }
        )*
    };
}

vectors! {
    Vector2Json(Vector2): x y;
    Vector3Json(Vector3): x y z;
    Vector4Json(Vector4): x y z w;
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ColorJson {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

impl Default for ColorJson {
    fn default() -> Self {
        Self { r: 0, g: 0, b: 0, a: 255 }
    }
}

impl JsonValue for Color {
    type Json = ColorJson;
    fn to_json(&self) -> ColorJson {
        ColorJson { r: self.r, g: self.g, b: self.b, a: self.a }
    }
    fn from_json(ColorJson { r, g, b, a }: ColorJson) -> Self {
        Self { r, g, b, a }
    }
}

macro_rules! field_types {
    ($($name:ident $type:ty, $tag:literal;)*) => {
        #[derive(Serialize)]
        #[serde(tag = "$type")]
        enum FieldJson {
            $(#[serde(rename = $tag)] $name(FieldOf<$type>),)*
        }

        impl From<Field> for FieldJson {
            fn from(Field { key, name, capacity, unk, values }: Field) -> Self {
                match values {
                    $(FieldValues::$name(values) => {
                        let values = values.into_iter().map(|FieldValue { id, time_of_day, value }| RowOf { id, time_of_day, value });
                        Self::$name(FieldOf { key: Text(Some(key)), name, values: values.collect(), capacity, unk })
                    })*
                }
            }
        }

        impl FieldJson {
            fn key(&self) -> Option<&str> {
                match self {
                    $(Self::$name(field) => field.key.0.as_deref(),)*
                }
            }

            fn into_field(self) -> Field {
                match self {
                    $(Self::$name(field) => {
                        let values = field.values.into_iter().map(|RowOf { id, time_of_day, value }| FieldValue { id, time_of_day, value });
                        let values = FieldValues::$name(values.collect());
                        Field { key: field.key.0.unwrap_or_default(), name: field.name, capacity: field.capacity, unk: field.unk, values }
                    })*
                }
            }
        }

        /// What a payload of values has as its `FieldType`.
        pub fn tag(value_type: ValueType) -> &'static str {
            match value_type {
                $(ValueType::$name => $tag,)*
            }
        }

        pub fn from_tag(tag: &str) -> Option<ValueType> {
            $(if tag.eq_ignore_ascii_case($tag) {
                return Some(ValueType::$name);
            })*
            None
        }

        impl Serialize for RowJson<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let ValueRow { id, time_of_day, ref value } = *self.0;
                match value {
                    $(Value::$name(value) => RowOf { id, time_of_day, value: value.clone() }.serialize(serializer),)*
                }
            }
        }

        /// None for null.
        pub fn row_from_json(value_type: ValueType, json: &RawValue) -> JsonResult<Option<ValueRow>> {
            Ok(match value_type {
                $(ValueType::$name => {
                    let row: Option<RowOf<$type>> = serde_json::from_str(json.get())?;
                    row.map(|RowOf { id, time_of_day, value }| ValueRow { id, time_of_day, value: Value::$name(value) })
                })*
            })
        }

        // Not derived: serde would keep the numbers of a tagged field as f64 for a while, which can make another f32 of them
        impl<'de> Deserialize<'de> for FieldJson {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                #[derive(Deserialize)]
                struct Tagged {
                    #[serde(rename = "$type")]
                    tag: String,
                }

                let json = Box::<RawValue>::deserialize(deserializer)?;
                let Tagged { tag } = serde_json::from_str(json.get()).map_err(D::Error::custom)?;
                match tag.as_str() {
                    $($tag => serde_json::from_str(json.get()).map(Self::$name).map_err(D::Error::custom),)*
                    _ => Err(D::Error::custom(format_args!("unknown $type `{tag}`"))),
                }
            }
        }
    };
}

field_types! {
    Sbyte i8, "sbyte";
    Short i16, "short";
    Int i32, "int";
    Long i64, "long";
    Byte u8, "byte";
    Ushort u16, "ushort";
    Uint u32, "uint";
    Ulong u64, "ulong";
    Float f32, "float";
    Double f64, "double";
    Bool bool, "bool";
    Vec2 Vector2, "vec2";
    Vec3 Vector3, "vec3";
    Vec4 Vector4, "vec4";
    Color Color, "color";
    String String, "string";
}

/// As an item of a payload.
pub struct RowJson<'a>(pub &'a ValueRow);

#[derive(Serialize)]
#[serde(transparent)]
pub struct GroupItem(GroupJson);

#[derive(Serialize)]
#[serde(transparent)]
pub struct FieldItem(FieldJson);

#[derive(Serialize)]
#[serde(transparent)]
pub struct FileItem(FileJson);

impl From<Param> for GroupJson {
    fn from(Param { fields, key, name, comments }: Param) -> Self {
        let fields = fields.into_iter().map(|field| Some(field.into())).collect();
        Self { fields, key: Text(Some(key)), name, comments }
    }
}

impl GroupJson {
    fn into_group(self) -> Param {
        let fields = self.fields.into_iter().flatten().map(FieldJson::into_field).collect();
        Param { fields, key: self.key.0.unwrap_or_default(), name: self.name, comments: self.comments }
    }
}

impl GroupItem {
    pub fn new(group: Param) -> Self {
        Self(group.into())
    }
}

impl FieldItem {
    pub fn new(field: Field) -> Self {
        Self(field.into())
    }
}

impl FileItem {
    pub fn new(file: Gparam, compression: DcxType) -> Self {
        let extras = file
            .unk_param_extras
            .into_iter()
            .map(|UnkParamExtra { group_index, ids, unk0c }| Some(ExtraJson { group_index, ids, unk0c }));
        Self(FileJson {
            version: file.version as i32,
            unk0d: file.unk0d,
            count14: file.count14,
            params: file.params.into_iter().map(|group| Some(group.into())).collect(),
            data30: file.data30,
            unk_param_extras: extras.collect(),
            unk40: file.unk40,
            unk50: file.unk50,
            wide_strings: file.wide_strings,
            padding: file.padding,
            compression: compression as i32,
        })
    }
}

/// None for null, or without a key.
pub fn group_from_json(json: &RawValue) -> JsonResult<Option<Param>> {
    let group: Option<GroupJson> = serde_json::from_str(json.get())?;
    Ok(group.filter(|group| group.key.0.is_some()).map(GroupJson::into_group))
}

pub fn field_from_json(json: &RawValue) -> JsonResult<Option<Field>> {
    let field: Option<FieldJson> = serde_json::from_str(json.get())?;
    Ok(field.filter(|field| field.key().is_some()).map(FieldJson::into_field))
}

/// With its version, which needn't be one that a game has. Then it is `other`.
pub fn file_from_json(json: &RawValue, other: GparamVersion) -> JsonResult<Option<Gparam>> {
    let Some(file) = serde_json::from_str::<Option<FileJson>>(json.get())? else { return Ok(None) };
    let versions = [GparamVersion::V2, GparamVersion::V3, GparamVersion::V5, GparamVersion::V6];
    let extras = file.unk_param_extras.into_iter().flatten();
    let gparam = Gparam {
        version: versions.into_iter().find(|version| *version as i32 == file.version).unwrap_or(other),
        unk0d: file.unk0d,
        count14: file.count14,
        params: file.params.into_iter().flatten().map(GroupJson::into_group).collect(),
        data30: file.data30,
        unk_param_extras: extras
            .map(|ExtraJson { group_index, ids, unk0c }| UnkParamExtra { group_index, ids, unk0c })
            .collect(),
        unk40: file.unk40,
        unk50: file.unk50,
        wide_strings: file.wide_strings,
        padding: file.padding,
    };
    Ok(Some(gparam))
}

fn to_base64<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(&BASE64_STANDARD.encode(bytes))
}

fn from_base64<'de, D: Deserializer<'de>>(json: D) -> Result<Vec<u8>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Bytes {
        Text(String),
        List(Vec<u8>),
    }

    match Option::deserialize(json)? {
        Some(Bytes::Text(text)) => BASE64_STANDARD.decode(text).map_err(D::Error::custom),
        Some(Bytes::List(bytes)) => Ok(bytes),
        None => Ok(Vec::new()),
    }
}
