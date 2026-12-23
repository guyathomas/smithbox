use std::collections::HashMap;

use sb_assets::{matbin, mtd, Matbin, Mtd};
use sb_io::Vector2;
use sb_settings::json::{to_string, Encoder};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::value::RawValue;

use super::{key_of, Entry, EntryList, EntryRef, Material, MaterialSource, Value, ValueType};

/// A material as text for the clipboard and for files, which people can read and edit (`MaterialJson.cs`). The keys of a
/// MATBIN aren't in it, as they follow from its texts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct MaterialJson {
    format: String,
    version: i32,
    /// `MTD` or `MATBIN`.
    pub kind: String,
    /// The short name it had.
    pub name: String,
    pub shader_path: String,
    /// Of a MATBIN.
    pub source_path: Option<String>,
    /// Of an MTD.
    pub description: Option<String>,
    pub params: Vec<ParamJson>,
    /// Of a MATBIN.
    pub samplers: Option<Vec<SamplerJson>>,
    /// Of an MTD.
    pub textures: Option<Vec<TextureJson>>,
}

/// A param. Of the three values it has the one that its type asks for.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ParamJson {
    pub name: String,
    pub r#type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bool: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ints: Option<Vec<i32>>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "finite")]
    pub floats: Option<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SamplerJson {
    pub r#type: String,
    pub path: String,
    #[serde(serialize_with = "finite")]
    pub unk14: Vec<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct TextureJson {
    pub r#type: String,
    pub extended: bool,
    #[serde(rename = "UVNumber")]
    pub uv_number: i32,
    pub shader_data_index: i32,
    pub path: String,
    #[serde(serialize_with = "finite")]
    pub unk_floats: Vec<f32>,
}

/// Several materials, each with the place it came from, to be merged into another project.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SetJson {
    format: String,
    version: i32,
    pub materials: Vec<SetEntryJson>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SetEntryJson {
    /// The path of the binder in the game's folders.
    pub binder: String,
    /// The name of the file in it.
    pub key: String,
    pub material: Option<MaterialJson>,
}

/// One param, sampler or texture.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct EntryJson {
    format: String,
    version: i32,
    /// `MTD` or `MATBIN`.
    pub kind: String,
    /// The list it came from, the only one it can be pasted into.
    pub list: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub param: Option<ParamJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sampler: Option<SamplerJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<TextureJson>,
}

const MATERIAL: &str = "Smithbox Material";
const SET: &str = "Smithbox Material Set";
const ENTRY: &str = "Smithbox Material Entry";

impl Default for MaterialJson {
    fn default() -> Self {
        Self {
            format: MATERIAL.to_owned(),
            version: 1,
            kind: String::new(),
            name: String::new(),
            shader_path: String::new(),
            source_path: None,
            description: None,
            params: Vec::new(),
            samplers: None,
            textures: None,
        }
    }
}

impl Default for SamplerJson {
    fn default() -> Self {
        Self { r#type: String::new(), path: String::new(), unk14: vec![0.0; 2] }
    }
}

impl MaterialJson {
    pub fn new(name: &str, material: &Material) -> Self {
        let json = Self {
            kind: material.source().name().to_owned(),
            name: name.to_owned(),
            shader_path: material.shader_path().to_owned(),
            params: material.list(EntryList::Params).map(ParamJson::new).collect(),
            ..Self::default()
        };
        match material {
            Material::Mtd(mtd) => Self {
                description: Some(mtd.description.clone()),
                textures: Some(mtd.textures.iter().map(TextureJson::new).collect()),
                ..json
            },
            Material::Matbin(matbin) => Self {
                source_path: Some(matbin.source_path.clone()),
                samplers: Some(matbin.samplers.iter().map(SamplerJson::new).collect()),
                ..json
            },
        }
    }

    /// As a file has it. `None` when one of its values isn't finite: JSON has no such numbers, and C# fails too.
    pub fn to_text(&self) -> Option<String> {
        to_string(self, Encoder::Default).ok()
    }

    /// `None` when the text isn't a material.
    pub fn from_text(text: &str) -> Option<Self> {
        let json: Self = from_text(text)?;
        (json.format == MATERIAL && json.source().is_some()).then_some(json)
    }

    pub fn source(&self) -> Option<MaterialSource> {
        [MaterialSource::Mtd, MaterialSource::Matbin].into_iter().find(|source| source.name() == self.kind)
    }

    /// The material, with its keys worked out. When the type or value of a param doesn't fit, or it is of no known kind,
    /// the error is the name of the param or kind.
    pub fn to_material(&self) -> Result<Material, String> {
        let source = self.source().ok_or_else(|| self.kind.clone())?;
        let values = self.params.iter().map(|param| param.value(source).ok_or_else(|| param.name.clone()));
        let params = self.params.iter().zip(values).map(|(param, value)| Ok((param.name.clone(), value?)));
        match source {
            MaterialSource::Mtd => {
                let param = |(name, value): (String, Value)| match mtd::ParamValue::try_from(&value) {
                    Ok(value) => Ok(mtd::Param { name, value }),
                    Err(()) => Err(name),
                };
                Ok(Material::Mtd(Mtd {
                    shader_path: self.shader_path.clone(),
                    description: self.description.clone().unwrap_or_default(),
                    params: params.map(|it| it.and_then(param)).collect::<Result<_, String>>()?,
                    textures: self.textures.iter().flatten().map(TextureJson::texture).collect(),
                }))
            }
            MaterialSource::Matbin => {
                let param = |(name, value): (String, Value)| match matbin::ParamValue::try_from(&value) {
                    Ok(value) => Ok(matbin::Param { key: key_of(&name), name, value }),
                    Err(()) => Err(name),
                };
                let source_path = self.source_path.clone().unwrap_or_default();
                Ok(Material::Matbin(Matbin {
                    shader_path: self.shader_path.clone(),
                    key: key_of(&source_path),
                    source_path,
                    params: params.map(|it| it.and_then(param)).collect::<Result<_, String>>()?,
                    samplers: self.samplers.iter().flatten().map(SamplerJson::sampler).collect(),
                }))
            }
        }
    }
}

impl SetJson {
    pub fn new(materials: Vec<SetEntryJson>) -> Self {
        Self { format: SET.to_owned(), version: 1, materials }
    }

    /// As a file has it. `None` as for [`MaterialJson::to_text`].
    pub fn to_text(&self) -> Option<String> {
        to_string(self, Encoder::Default).ok()
    }

    /// `None` when the text isn't a set.
    pub fn from_text(text: &str) -> Option<Self> {
        from_text(text).filter(|json: &Self| json.format == SET)
    }
}

impl EntryJson {
    pub fn new(entry: EntryRef) -> Self {
        let (source, list) = entry.place();
        let json = Self {
            format: ENTRY.to_owned(),
            version: 1,
            kind: source.name().to_owned(),
            list: list.name().to_owned(),
            param: None,
            sampler: None,
            texture: None,
        };
        match entry {
            EntryRef::MtdParam(_) | EntryRef::MatbinParam(_) => Self { param: Some(ParamJson::new(entry)), ..json },
            EntryRef::Sampler(sampler) => Self { sampler: Some(SamplerJson::new(sampler)), ..json },
            EntryRef::Texture(texture) => Self { texture: Some(TextureJson::new(texture)), ..json },
        }
    }

    /// As the clipboard has it. `None` as for [`MaterialJson::to_text`].
    pub fn to_text(&self) -> Option<String> {
        to_string(self, Encoder::Default).ok()
    }

    /// `None` when the text isn't an entry.
    pub fn from_text(text: &str) -> Option<Self> {
        from_text(text).filter(|json: &Self| json.format == ENTRY)
    }

    /// The entry, with its keys worked out. `None` when its type or value doesn't fit.
    pub fn to_entry(&self) -> Option<Entry> {
        // Through a material of this entry, so that both are read alike
        let material = MaterialJson {
            kind: self.kind.clone(),
            params: self.param.iter().cloned().collect(),
            samplers: Some(self.sampler.iter().cloned().collect()),
            textures: Some(self.texture.iter().cloned().collect()),
            ..MaterialJson::default()
        };
        let material = material.to_material().ok()?;
        let first = material.entries().next().map(|(.., entry)| entry.to_owned());
        first
    }
}

impl ParamJson {
    fn new(param: EntryRef) -> Self {
        let value = param.value().unwrap_or(Value::None);
        let json = Self {
            name: param.name().to_owned(),
            r#type: value.value_type().unwrap_or(ValueType::None).name().to_owned(),
            ..Self::default()
        };
        match value {
            Value::None => json,
            Value::Bool(value) => Self { bool: Some(value), ..json },
            Value::Ints(values) => Self { ints: Some(values), ..json },
            Value::Floats(values) => Self { floats: Some(values), ..json },
        }
    }

    /// `None` when the value isn't one of the type.
    fn value(&self, source: MaterialSource) -> Option<Value> {
        let ty = ValueType::parse(&self.r#type, source)?;
        let value = match ty.default_value() {
            Value::None => return None,
            Value::Bool(_) => Value::Bool(self.bool?),
            Value::Ints(_) => Value::Ints(self.ints.clone()?),
            Value::Floats(_) => Value::Floats(self.floats.clone()?),
        };
        (value.value_type() == Some(ty)).then_some(value)
    }
}

impl SamplerJson {
    fn new(sampler: &matbin::Sampler) -> Self {
        let unk14 = vec![sampler.unk14.x, sampler.unk14.y];
        Self { r#type: sampler.r#type.clone(), path: sampler.path.clone(), unk14 }
    }

    fn sampler(&self) -> matbin::Sampler {
        let unk14 = match self.unk14[..] {
            [x, y, ..] => Vector2 { x, y },
            _ => Vector2::default(),
        };
        matbin::Sampler { r#type: self.r#type.clone(), path: self.path.clone(), key: key_of(&self.r#type), unk14 }
    }
}

impl TextureJson {
    fn new(texture: &mtd::Texture) -> Self {
        Self {
            r#type: texture.r#type.clone(),
            extended: texture.extended,
            uv_number: texture.uv_number,
            shader_data_index: texture.shader_data_index,
            path: texture.path.clone(),
            unk_floats: texture.unk_floats.clone(),
        }
    }

    fn texture(&self) -> mtd::Texture {
        mtd::Texture {
            r#type: self.r#type.clone(),
            extended: self.extended,
            uv_number: self.uv_number,
            shader_data_index: self.shader_data_index,
            path: self.path.clone(),
            unk_floats: self.unk_floats.clone(),
        }
    }
}

fn finite<S: Serializer>(values: &(impl Serialize + Floats), to: S) -> Result<S::Ok, S::Error> {
    if values.floats().iter().all(|value| value.is_finite()) {
        values.serialize(to)
    } else {
        Err(serde::ser::Error::custom("JSON has no infinite numbers and no NaN"))
    }
}

trait Floats {
    fn floats(&self) -> &[f32];
}

impl Floats for Vec<f32> {
    fn floats(&self) -> &[f32] {
        self
    }
}

impl Floats for Option<Vec<f32>> {
    fn floats(&self) -> &[f32] {
        self.as_deref().unwrap_or_default()
    }
}

/// Reads a value as `System.Text.Json` does: a member that isn't there keeps its default, of two equal ones the last
/// counts, unknown ones don't matter, and a number has to be one that the type can hold as it is written. `None` is what
/// is an exception there.
trait FromJson: Sized {
    fn read(raw: &RawValue) -> Option<Self>;
}

fn from_text<T: FromJson>(text: &str) -> Option<T> {
    T::read(serde_json::from_str(text).ok()?)
}

trait JsonObject: Sized {
    fn of(members: &Members) -> Option<Self>;
}

#[derive(Deserialize)]
struct Members<'a>(#[serde(borrow)] HashMap<String, &'a RawValue>);

impl Members<'_> {
    fn or<T: FromJson>(&self, name: &str, default: T) -> Option<T> {
        self.0.get(name).map_or(Some(default), |raw| T::read(raw))
    }

    fn get<T: FromJson + Default>(&self, name: &str) -> Option<T> {
        self.or(name, T::default())
    }
}

/// A null text is an empty one here: C# has none of its own that are null, and can't write a material with one.
impl FromJson for String {
    fn read(raw: &RawValue) -> Option<Self> {
        Option::<Self>::read(raw).map(Option::unwrap_or_default)
    }
}

impl FromJson for i32 {
    fn read(raw: &RawValue) -> Option<Self> {
        raw.get().parse().ok()
    }
}

impl FromJson for f32 {
    fn read(raw: &RawValue) -> Option<Self> {
        // Not through serde_json, which has no number for 1e999. The texts of Rust that aren't JSON begin with a letter
        raw.get().parse().ok().filter(|_| raw.get().starts_with(|c: char| c == '-' || c.is_ascii_digit()))
    }
}

impl FromJson for bool {
    fn read(raw: &RawValue) -> Option<Self> {
        raw.get().parse().ok()
    }
}

impl FromJson for Option<bool> {
    fn read(raw: &RawValue) -> Option<Self> {
        nullable(raw, bool::read)
    }
}

impl FromJson for Option<String> {
    fn read(raw: &RawValue) -> Option<Self> {
        serde_json::from_str(raw.get()).ok()
    }
}

impl<T: FromJson> FromJson for Option<Vec<T>> {
    fn read(raw: &RawValue) -> Option<Self> {
        nullable(raw, |raw| {
            let items: Vec<&RawValue> = serde_json::from_str(raw.get()).ok()?;
            items.into_iter().map(T::read).collect()
        })
    }
}

/// A null list is an empty one. C# takes some of them for that too and falls over the others.
impl<T: FromJson> FromJson for Vec<T> {
    fn read(raw: &RawValue) -> Option<Self> {
        Option::<Self>::read(raw).map(Option::unwrap_or_default)
    }
}

impl<T: JsonObject> FromJson for T {
    fn read(raw: &RawValue) -> Option<Self> {
        T::of(&serde_json::from_str(raw.get()).ok()?)
    }
}

impl<T: JsonObject> FromJson for Option<T> {
    fn read(raw: &RawValue) -> Option<Self> {
        nullable(raw, T::read)
    }
}

fn nullable<T>(raw: &RawValue, read: impl FnOnce(&RawValue) -> Option<T>) -> Option<Option<T>> {
    if raw.get() == "null" {
        Some(None)
    } else {
        read(raw).map(Some)
    }
}

impl JsonObject for MaterialJson {
    fn of(members: &Members) -> Option<Self> {
        Some(Self {
            format: members.or("Format", MATERIAL.to_owned())?,
            version: members.or("Version", 1)?,
            kind: members.get("Kind")?,
            name: members.get("Name")?,
            shader_path: members.get("ShaderPath")?,
            source_path: members.get("SourcePath")?,
            description: members.get("Description")?,
            params: members.get("Params")?,
            samplers: members.get("Samplers")?,
            textures: members.get("Textures")?,
        })
    }
}

impl JsonObject for ParamJson {
    fn of(members: &Members) -> Option<Self> {
        Some(Self {
            name: members.get("Name")?,
            r#type: members.get("Type")?,
            bool: members.get("Bool")?,
            ints: members.get("Ints")?,
            floats: members.get("Floats")?,
        })
    }
}

impl JsonObject for SamplerJson {
    fn of(members: &Members) -> Option<Self> {
        let unk14 = members.or("Unk14", Self::default().unk14)?;
        Some(Self { r#type: members.get("Type")?, path: members.get("Path")?, unk14 })
    }
}

impl JsonObject for TextureJson {
    fn of(members: &Members) -> Option<Self> {
        Some(Self {
            r#type: members.get("Type")?,
            extended: members.get("Extended")?,
            uv_number: members.get("UVNumber")?,
            shader_data_index: members.get("ShaderDataIndex")?,
            path: members.get("Path")?,
            unk_floats: members.get("UnkFloats")?,
        })
    }
}

impl JsonObject for SetJson {
    fn of(members: &Members) -> Option<Self> {
        Some(Self {
            format: members.or("Format", SET.to_owned())?,
            version: members.or("Version", 1)?,
            // Null is no set
            materials: members.or("Materials", Some(Vec::new()))??,
        })
    }
}

impl JsonObject for SetEntryJson {
    fn of(members: &Members) -> Option<Self> {
        Some(Self { binder: members.get("Binder")?, key: members.get("Key")?, material: members.get("Material")? })
    }
}

impl JsonObject for EntryJson {
    fn of(members: &Members) -> Option<Self> {
        Some(Self {
            format: members.or("Format", ENTRY.to_owned())?,
            version: members.or("Version", 1)?,
            kind: members.get("Kind")?,
            list: members.get("List")?,
            param: members.get("Param")?,
            sampler: members.get("Sampler")?,
            texture: members.get("Texture")?,
        })
    }
}
