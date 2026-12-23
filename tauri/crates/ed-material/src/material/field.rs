use std::fmt;
use std::str::FromStr;

use sb_assets::{matbin, mtd};
use sb_io::Vector2;

use super::{key_of, Entry, EntryList, EntryRef, Material, Value};

/// Where a value is in a material, written with the names of C#: `ShaderPath`, `Params[3].Value`,
/// `Textures[0].UnkFloats[2]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    ShaderPath,
    /// Only an MTD has it.
    Description,
    /// Only a MATBIN has it.
    SourcePath,
    /// Only a MATBIN has it.
    Key,
    Entry(EntryList, usize, EntryField),
}

/// A field of a param, sampler or texture. None of them has all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryField {
    /// Of a param.
    Name,
    /// Of a param. It has the type too, so that both change together.
    Value,
    /// Of a sampler or texture, which are found by it.
    Type,
    Key,
    Path,
    Extended,
    UvNumber,
    ShaderDataIndex,
    Unk14,
    UnkFloat(usize),
}

/// What is in a field.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Text(String),
    Key(u32),
    /// Everything else. `Unk14` is two floats.
    Value(Value),
}

/// A change of a material.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Set(Field, FieldValue),
    /// An entry that comes to be at this index.
    Insert(EntryList, usize, Entry),
    Remove(EntryList, usize),
    Replace(EntryList, usize, Entry),
    /// A number in the `UnkFloats` of a texture, which come to be at the second index.
    InsertFloat(usize, usize, f32),
    RemoveFloat(usize, usize),
    /// Everything at once.
    Content(Box<Material>),
}

impl EntryField {
    pub fn name(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Value => "Value",
            Self::Type => "Type",
            Self::Key => "Key",
            Self::Path => "Path",
            Self::Extended => "Extended",
            Self::UvNumber => "UVNumber",
            Self::ShaderDataIndex => "ShaderDataIndex",
            Self::Unk14 => "Unk14",
            Self::UnkFloat(_) => "UnkFloats",
        }
    }
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::ShaderPath => f.write_str("ShaderPath"),
            Self::Description => f.write_str("Description"),
            Self::SourcePath => f.write_str("SourcePath"),
            Self::Key => f.write_str("Key"),
            Self::Entry(list, index, field) => {
                write!(f, "{}[{index}].{}", list.name(), field.name())?;
                match field {
                    EntryField::UnkFloat(index) => write!(f, "[{index}]"),
                    _ => Ok(()),
                }
            }
        }
    }
}

/// `Params[3]` as the name and the index.
pub fn indexed(text: &str) -> Option<(&str, usize)> {
    let (name, index) = text.strip_suffix(']')?.split_once('[')?;
    Some((name, index.parse().ok()?))
}

/// A list by its name, `Params`.
impl FromStr for EntryList {
    type Err = ();

    fn from_str(name: &str) -> Result<Self, ()> {
        [Self::Params, Self::Samplers, Self::Textures].into_iter().find(|list| list.name() == name).ok_or(())
    }
}

impl FromStr for Field {
    type Err = ();

    fn from_str(path: &str) -> Result<Self, ()> {
        const FIELDS: [EntryField; 9] = [
            EntryField::Name,
            EntryField::Value,
            EntryField::Type,
            EntryField::Key,
            EntryField::Path,
            EntryField::Extended,
            EntryField::UvNumber,
            EntryField::ShaderDataIndex,
            EntryField::Unk14,
        ];
        let Some((entry, field)) = path.split_once('.') else {
            let fields = [Self::ShaderPath, Self::Description, Self::SourcePath, Self::Key];
            return fields.into_iter().find(|field| field.to_string() == path).ok_or(());
        };
        let (list, index) = indexed(entry).ok_or(())?;
        let field = match indexed(field) {
            Some(("UnkFloats", index)) => EntryField::UnkFloat(index),
            Some(_) => return Err(()),
            None => FIELDS.into_iter().find(|it| it.name() == field).ok_or(())?,
        };
        Ok(Self::Entry(list.parse()?, index, field))
    }
}

/// A place that holds a value of a [`FieldValue`].
enum Slot<'a> {
    Text(&'a mut String),
    Key(&'a mut u32),
    Bool(&'a mut bool),
    Int(&'a mut i32),
    Float(&'a mut f32),
    Vector(&'a mut Vector2),
    MtdValue(&'a mut mtd::ParamValue),
    MatbinValue(&'a mut matbin::ParamValue),
}

impl Slot<'_> {
    /// Puts a value in and gives the old one. `None` for one of another type, and then nothing changes.
    fn swap(self, new: &FieldValue) -> Option<FieldValue> {
        let old = |value: Value| Some(FieldValue::Value(value));
        match (self, new) {
            (Self::Text(slot), FieldValue::Text(text)) => Some(FieldValue::Text(std::mem::replace(slot, text.clone()))),
            (Self::Key(slot), FieldValue::Key(key)) => Some(FieldValue::Key(std::mem::replace(slot, *key))),
            (slot, FieldValue::Value(value)) => match (slot, value) {
                (Self::Bool(slot), Value::Bool(value)) => old(Value::Bool(std::mem::replace(slot, *value))),
                (Self::Int(slot), Value::Ints(values)) => {
                    let [value] = values[..] else { return None };
                    old(Value::Ints(vec![std::mem::replace(slot, value)]))
                }
                (Self::Float(slot), Value::Floats(values)) => {
                    let [value] = values[..] else { return None };
                    old(Value::Floats(vec![std::mem::replace(slot, value)]))
                }
                (Self::Vector(slot), Value::Floats(values)) => {
                    let [x, y] = values[..] else { return None };
                    let Vector2 { x, y } = std::mem::replace(slot, Vector2 { x, y });
                    old(Value::Floats(vec![x, y]))
                }
                (Self::MtdValue(slot), value) => {
                    let new = value.try_into().ok()?;
                    old((&std::mem::replace(slot, new)).into())
                }
                (Self::MatbinValue(slot), value) => {
                    let new = value.try_into().ok()?;
                    old((&std::mem::replace(slot, new)).into())
                }
                _ => None,
            },
            _ => None,
        }
    }
}

impl EntryRef<'_> {
    fn get(self, field: EntryField) -> Option<FieldValue> {
        let ints = |value: i32| FieldValue::Value(Value::Ints(vec![value]));
        Some(match (self, field) {
            (Self::MtdParam(_) | Self::MatbinParam(_), EntryField::Name)
            | (Self::Sampler(_) | Self::Texture(_), EntryField::Type) => FieldValue::Text(self.name().to_owned()),
            (_, EntryField::Value) => FieldValue::Value(self.value()?),
            (_, EntryField::Key) => FieldValue::Key(self.keys()?.0),
            (_, EntryField::Path) => FieldValue::Text(self.path()?.to_owned()),
            (Self::Texture(texture), EntryField::Extended) => FieldValue::Value(Value::Bool(texture.extended)),
            (Self::Texture(texture), EntryField::UvNumber) => ints(texture.uv_number),
            (Self::Texture(texture), EntryField::ShaderDataIndex) => ints(texture.shader_data_index),
            (Self::Texture(texture), EntryField::UnkFloat(index)) => {
                FieldValue::Value(Value::Floats(vec![*texture.unk_floats.get(index)?]))
            }
            (Self::Sampler(sampler), EntryField::Unk14) => {
                FieldValue::Value(Value::Floats(vec![sampler.unk14.x, sampler.unk14.y]))
            }
            _ => return None,
        })
    }
}

impl Material {
    /// `None` when there is no such field.
    pub fn get(&self, field: Field) -> Option<FieldValue> {
        Some(match (self, field) {
            (_, Field::ShaderPath) => FieldValue::Text(self.shader_path().to_owned()),
            (Self::Mtd(mtd), Field::Description) => FieldValue::Text(mtd.description.clone()),
            (Self::Matbin(matbin), Field::SourcePath) => FieldValue::Text(matbin.source_path.clone()),
            (Self::Matbin(matbin), Field::Key) => FieldValue::Key(matbin.key),
            (_, Field::Entry(list, index, field)) => return self.entry(list, index)?.get(field),
            _ => return None,
        })
    }

    fn slot(&mut self, field: Field) -> Option<Slot<'_>> {
        use EntryField as F;
        Some(match (self, field) {
            (Self::Mtd(mtd), Field::ShaderPath) => Slot::Text(&mut mtd.shader_path),
            (Self::Mtd(mtd), Field::Description) => Slot::Text(&mut mtd.description),
            (Self::Matbin(matbin), Field::ShaderPath) => Slot::Text(&mut matbin.shader_path),
            (Self::Matbin(matbin), Field::SourcePath) => Slot::Text(&mut matbin.source_path),
            (Self::Matbin(matbin), Field::Key) => Slot::Key(&mut matbin.key),
            (Self::Mtd(mtd), Field::Entry(EntryList::Params, index, field)) => {
                let param = mtd.params.get_mut(index)?;
                match field {
                    F::Name => Slot::Text(&mut param.name),
                    F::Value => Slot::MtdValue(&mut param.value),
                    _ => return None,
                }
            }
            (Self::Mtd(mtd), Field::Entry(EntryList::Textures, index, field)) => {
                let texture = mtd.textures.get_mut(index)?;
                match field {
                    F::Type => Slot::Text(&mut texture.r#type),
                    F::Extended => Slot::Bool(&mut texture.extended),
                    F::UvNumber => Slot::Int(&mut texture.uv_number),
                    F::ShaderDataIndex => Slot::Int(&mut texture.shader_data_index),
                    F::Path => Slot::Text(&mut texture.path),
                    F::UnkFloat(index) => Slot::Float(texture.unk_floats.get_mut(index)?),
                    _ => return None,
                }
            }
            (Self::Matbin(matbin), Field::Entry(EntryList::Params, index, field)) => {
                let param = matbin.params.get_mut(index)?;
                match field {
                    F::Name => Slot::Text(&mut param.name),
                    F::Key => Slot::Key(&mut param.key),
                    F::Value => Slot::MatbinValue(&mut param.value),
                    _ => return None,
                }
            }
            (Self::Matbin(matbin), Field::Entry(EntryList::Samplers, index, field)) => {
                let sampler = matbin.samplers.get_mut(index)?;
                match field {
                    F::Type => Slot::Text(&mut sampler.r#type),
                    F::Path => Slot::Text(&mut sampler.path),
                    F::Key => Slot::Key(&mut sampler.key),
                    F::Unk14 => Slot::Vector(&mut sampler.unk14),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// Makes a change and gives the one that takes it back. `None` when it doesn't fit this material, and then nothing
    /// changes.
    pub fn change(&mut self, change: &Change) -> Option<Change> {
        Some(match change {
            Change::Set(field, value) => Change::Set(*field, self.slot(*field)?.swap(value)?),
            Change::Insert(list, index, entry) => {
                match (&mut *self, list, entry.clone()) {
                    (Self::Mtd(mtd), EntryList::Params, Entry::MtdParam(entry)) => {
                        insert(&mut mtd.params, *index, entry)?;
                    }
                    (Self::Mtd(mtd), EntryList::Textures, Entry::Texture(entry)) => {
                        insert(&mut mtd.textures, *index, entry)?;
                    }
                    (Self::Matbin(matbin), EntryList::Params, Entry::MatbinParam(entry)) => {
                        insert(&mut matbin.params, *index, entry)?;
                    }
                    (Self::Matbin(matbin), EntryList::Samplers, Entry::Sampler(entry)) => {
                        insert(&mut matbin.samplers, *index, entry)?;
                    }
                    _ => return None,
                }
                Change::Remove(*list, *index)
            }
            Change::Remove(list, index) => {
                let entry = self.entry(*list, *index)?.to_owned();
                match (&mut *self, list) {
                    (Self::Mtd(mtd), EntryList::Params) => drop(mtd.params.remove(*index)),
                    (Self::Mtd(mtd), _) => drop(mtd.textures.remove(*index)),
                    (Self::Matbin(matbin), EntryList::Params) => drop(matbin.params.remove(*index)),
                    (Self::Matbin(matbin), _) => drop(matbin.samplers.remove(*index)),
                }
                Change::Insert(*list, *index, entry)
            }
            Change::Replace(list, index, entry) => {
                let old = self.entry(*list, *index)?.to_owned();
                if old.as_ref().place() != entry.as_ref().place() {
                    return None;
                }
                self.change(&Change::Remove(*list, *index))?;
                self.change(&Change::Insert(*list, *index, entry.clone()))?;
                Change::Replace(*list, *index, old)
            }
            Change::InsertFloat(texture, index, value) => {
                insert(self.unk_floats(*texture)?, *index, *value)?;
                Change::RemoveFloat(*texture, *index)
            }
            Change::RemoveFloat(texture, index) => {
                let floats = self.unk_floats(*texture)?;
                let old = *floats.get(*index)?;
                floats.remove(*index);
                Change::InsertFloat(*texture, *index, old)
            }
            Change::Content(material) => {
                if material.source() != self.source() {
                    return None;
                }
                Change::Content(Box::new(std::mem::replace(self, (**material).clone())))
            }
        })
    }

    fn unk_floats(&mut self, texture: usize) -> Option<&mut Vec<f32>> {
        match self {
            Self::Mtd(mtd) => mtd.textures.get_mut(texture).map(|texture| &mut texture.unk_floats),
            Self::Matbin(_) => None,
        }
    }

    /// The changes that put a text in a field. The key that a MATBIN makes from it follows (`MatKeyedTextChange.cs`).
    pub fn text_changes(&self, field: Field, text: &str) -> Vec<Change> {
        let mut changes = vec![Change::Set(field, FieldValue::Text(text.to_owned()))];
        let key = match field {
            Field::SourcePath => Field::Key,
            Field::Entry(list, index, EntryField::Name | EntryField::Type) => {
                Field::Entry(list, index, EntryField::Key)
            }
            _ => return changes,
        };
        if self.get(key).is_some() {
            changes.push(Change::Set(key, FieldValue::Key(key_of(text))));
        }
        changes
    }
}

fn insert<T>(list: &mut Vec<T>, index: usize, item: T) -> Option<()> {
    (index <= list.len()).then(|| list.insert(index, item))
}
