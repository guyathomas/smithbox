//! Materials without an editor around them: what is in one, its keys, checks, JSON, searches and kinds.

mod checks;
mod field;
mod json;
mod keys;
mod kinds;
mod names;
mod query;
mod shader;
mod templates;
mod value;

use sb_assets::{matbin, mtd, Matbin, Mtd};
use sb_io::{Result, SoulsFile, Vector2};
use sb_params::format_f32;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub(crate) use checks::is_blank;
pub use checks::{check, Finding, Severity};
pub use field::{indexed, Change, EntryField, Field, FieldValue};
pub use json::{EntryJson, MaterialJson, SetEntryJson, SetJson};
pub use keys::key_of;
pub use kinds::MaterialKinds;
pub use names::{find_name, name_key, same_name, short_name, with_short_name};
pub use query::{replace_in_path, Comparison, MaterialQuery, ValueOperation};
pub use shader::{tiling_param, ShaderInfo, ShaderSlot, ShaderUse};
pub use templates::{TemplateEntry, Templates};
pub use value::{Value, ValueType};

use value::same_floats;

/// Which of the two formats a material has. The games up to Sekiro have MTDs, the later ones MATBINs, some both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum MaterialSource {
    Mtd,
    Matbin,
}

impl MaterialSource {
    pub fn name(self) -> &'static str {
        match self {
            Self::Mtd => "MTD",
            Self::Matbin => "MATBIN",
        }
    }

    /// What the names of its files have in them.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mtd => ".mtd",
            Self::Matbin => ".matbin",
        }
    }

    /// The list that names textures: that of samplers or of MTD textures.
    pub fn texture_list(self) -> EntryList {
        match self {
            Self::Mtd => EntryList::Textures,
            Self::Matbin => EntryList::Samplers,
        }
    }
}

/// One material file.
#[derive(Debug, Clone, PartialEq)]
pub enum Material {
    Mtd(Mtd),
    Matbin(Matbin),
}

/// The lists that a material has: params, and the samplers of a MATBIN or the textures of an MTD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum EntryList {
    Params,
    Samplers,
    Textures,
}

impl EntryList {
    pub fn name(self) -> &'static str {
        match self {
            Self::Params => "Params",
            Self::Samplers => "Samplers",
            Self::Textures => "Textures",
        }
    }
}

/// One entry of these lists.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    MtdParam(mtd::Param),
    Texture(mtd::Texture),
    MatbinParam(matbin::Param),
    Sampler(matbin::Sampler),
}

/// An [`Entry`] in its list.
#[derive(Debug, Clone, Copy)]
pub enum EntryRef<'a> {
    MtdParam(&'a mtd::Param),
    Texture(&'a mtd::Texture),
    MatbinParam(&'a matbin::Param),
    Sampler(&'a matbin::Sampler),
}

impl Material {
    pub fn read(source: MaterialSource, bytes: &[u8]) -> Result<Self> {
        Ok(match source {
            MaterialSource::Mtd => Self::Mtd(Mtd::from_bytes(bytes)?),
            MaterialSource::Matbin => Self::Matbin(Matbin::from_bytes(bytes)?),
        })
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        match self {
            Self::Mtd(mtd) => mtd.to_bytes(),
            Self::Matbin(matbin) => matbin.to_bytes(),
        }
    }

    pub fn source(&self) -> MaterialSource {
        match self {
            Self::Mtd(_) => MaterialSource::Mtd,
            Self::Matbin(_) => MaterialSource::Matbin,
        }
    }

    pub fn shader_path(&self) -> &str {
        match self {
            Self::Mtd(mtd) => &mtd.shader_path,
            Self::Matbin(matbin) => &matbin.shader_path,
        }
    }

    /// The list that names textures.
    pub fn texture_list(&self) -> EntryList {
        self.source().texture_list()
    }

    /// How many entries a list has. None for a list that this kind of material doesn't have.
    pub fn len(&self, list: EntryList) -> Option<usize> {
        match (self, list) {
            (Self::Mtd(mtd), EntryList::Params) => Some(mtd.params.len()),
            (Self::Mtd(mtd), EntryList::Textures) => Some(mtd.textures.len()),
            (Self::Matbin(matbin), EntryList::Params) => Some(matbin.params.len()),
            (Self::Matbin(matbin), EntryList::Samplers) => Some(matbin.samplers.len()),
            _ => None,
        }
    }

    pub fn entry(&self, list: EntryList, index: usize) -> Option<EntryRef<'_>> {
        match (self, list) {
            (Self::Mtd(mtd), EntryList::Params) => mtd.params.get(index).map(EntryRef::MtdParam),
            (Self::Mtd(mtd), EntryList::Textures) => mtd.textures.get(index).map(EntryRef::Texture),
            (Self::Matbin(matbin), EntryList::Params) => matbin.params.get(index).map(EntryRef::MatbinParam),
            (Self::Matbin(matbin), EntryList::Samplers) => matbin.samplers.get(index).map(EntryRef::Sampler),
            _ => None,
        }
    }

    pub fn list(&self, list: EntryList) -> impl Iterator<Item = EntryRef<'_>> {
        (0..self.len(list).unwrap_or(0)).filter_map(move |index| self.entry(list, index))
    }

    /// The params, then the samplers or textures, each with its list and index there.
    pub fn entries(&self) -> impl Iterator<Item = (EntryList, usize, EntryRef<'_>)> {
        let lists = [EntryList::Params, self.texture_list()];
        lists.into_iter().flat_map(|list| self.list(list).enumerate().map(move |(index, entry)| (list, index, entry)))
    }

    /// Whether every field is the same (`MaterialEntries.Signature`). Not a comparison of files: writing one drops what
    /// nothing in it refers to.
    pub fn is_same(&self, other: &Self) -> bool {
        let same_head = match (self, other) {
            (Self::Mtd(a), Self::Mtd(b)) => a.shader_path == b.shader_path && a.description == b.description,
            (Self::Matbin(a), Self::Matbin(b)) => {
                a.shader_path == b.shader_path && a.source_path == b.source_path && a.key == b.key
            }
            _ => false,
        };
        let lists = [EntryList::Params, self.texture_list()];
        same_head
            && lists.into_iter().all(|list| {
                self.len(list) == other.len(list) && self.list(list).zip(other.list(list)).all(|(a, b)| a.is_same(b))
            })
    }
}

impl Entry {
    pub fn as_ref(&self) -> EntryRef<'_> {
        match self {
            Self::MtdParam(param) => EntryRef::MtdParam(param),
            Self::Texture(texture) => EntryRef::Texture(texture),
            Self::MatbinParam(param) => EntryRef::MatbinParam(param),
            Self::Sampler(sampler) => EntryRef::Sampler(sampler),
        }
    }

    /// What Add puts into a list. `None` when such a material doesn't have the list.
    pub fn new(source: MaterialSource, list: EntryList) -> Option<Self> {
        Some(match (source, list) {
            // Not without a type, as `new MTD.Param()` would be
            (MaterialSource::Mtd, EntryList::Params) => {
                Self::MtdParam(mtd::Param { name: "Untitled".into(), value: mtd::ParamValue::Float(0.0) })
            }
            (MaterialSource::Mtd, EntryList::Textures) => Self::Texture(mtd::Texture::default()),
            // A new one has the key 0, which no text has
            (MaterialSource::Matbin, EntryList::Params) => {
                Self::MatbinParam(matbin::Param { key: key_of(""), ..matbin::Param::default() })
            }
            (MaterialSource::Matbin, EntryList::Samplers) => {
                Self::Sampler(matbin::Sampler { key: key_of(""), ..matbin::Sampler::default() })
            }
            _ => return None,
        })
    }
}

impl<'a> EntryRef<'a> {
    pub fn to_owned(self) -> Entry {
        match self {
            Self::MtdParam(param) => Entry::MtdParam(param.clone()),
            Self::Texture(texture) => Entry::Texture(texture.clone()),
            Self::MatbinParam(param) => Entry::MatbinParam(param.clone()),
            Self::Sampler(sampler) => Entry::Sampler(sampler.clone()),
        }
    }

    /// The kind of material that has such entries, and the list they are in.
    pub fn place(self) -> (MaterialSource, EntryList) {
        match self {
            Self::MtdParam(_) => (MaterialSource::Mtd, EntryList::Params),
            Self::Texture(_) => (MaterialSource::Mtd, EntryList::Textures),
            Self::MatbinParam(_) => (MaterialSource::Matbin, EntryList::Params),
            Self::Sampler(_) => (MaterialSource::Matbin, EntryList::Samplers),
        }
    }

    /// What it is found by in another material: the name of a param, the type of a sampler or texture.
    pub fn name(self) -> &'a str {
        match self {
            Self::MtdParam(param) => &param.name,
            Self::Texture(texture) => &texture.r#type,
            Self::MatbinParam(param) => &param.name,
            Self::Sampler(sampler) => &sampler.r#type,
        }
    }

    /// Of a param.
    pub fn value(self) -> Option<Value> {
        match self {
            Self::MtdParam(param) => Some((&param.value).into()),
            Self::MatbinParam(param) => Some((&param.value).into()),
            Self::Texture(_) | Self::Sampler(_) => None,
        }
    }

    /// Of a sampler or texture.
    pub fn path(self) -> Option<&'a str> {
        match self {
            Self::Texture(texture) => Some(&texture.path),
            Self::Sampler(sampler) => Some(&sampler.path),
            Self::MtdParam(_) | Self::MatbinParam(_) => None,
        }
    }

    /// The key it has and the one its name asks for. An MTD has none.
    pub fn keys(self) -> Option<(u32, u32)> {
        match self {
            Self::MatbinParam(param) => Some((param.key, key_of(&param.name))),
            Self::Sampler(sampler) => Some((sampler.key, key_of(&sampler.r#type))),
            Self::MtdParam(_) | Self::Texture(_) => None,
        }
    }

    /// Whether every field is the same.
    pub fn is_same(self, other: EntryRef) -> bool {
        match (self, other) {
            (Self::MtdParam(a), EntryRef::MtdParam(b)) => {
                a.name == b.name && Value::from(&a.value).is_same(&(&b.value).into())
            }
            (Self::MatbinParam(a), EntryRef::MatbinParam(b)) => {
                a.name == b.name && a.key == b.key && Value::from(&a.value).is_same(&(&b.value).into())
            }
            (Self::Sampler(a), EntryRef::Sampler(b)) => {
                a.r#type == b.r#type
                    && a.path == b.path
                    && a.key == b.key
                    && same_floats(&[a.unk14.x, a.unk14.y], &[b.unk14.x, b.unk14.y])
            }
            (Self::Texture(a), EntryRef::Texture(b)) => {
                a.r#type == b.r#type
                    && a.extended == b.extended
                    && a.uv_number == b.uv_number
                    && a.shader_data_index == b.shader_data_index
                    && a.path == b.path
                    && same_floats(&a.unk_floats, &b.unk_floats)
            }
            _ => false,
        }
    }

    /// What it holds in one line: the type and value of a param, the path of a sampler or texture.
    pub fn text(self) -> String {
        match self {
            Self::Sampler(sampler) => {
                let Vector2 { x, y } = sampler.unk14;
                format!("{} ({}, {})", sampler.path, format_f32(x), format_f32(y))
            }
            Self::Texture(texture) => {
                format!("{} (UV {}, data {})", texture.path, texture.uv_number, texture.shader_data_index)
            }
            Self::MtdParam(_) | Self::MatbinParam(_) => {
                let value = self.value().unwrap_or(Value::None);
                format!("{} {}", value.value_type().unwrap_or(ValueType::None).name(), value.signature())
            }
        }
    }
}
