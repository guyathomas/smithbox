//! What a patch file holds (`ParamDeltaPatch.cs`). Texts are the C#'s: numbers and byte arrays as `Value` shows them.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, ProjectType, Result};
use sb_settings::settings::json::{self, Encoder};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The changes of some params, apart from the project they came from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DeltaPatch {
    /// The number of a [`ProjectType`]. A file can have one that this program doesn't know.
    #[serde(deserialize_with = "or_default")]
    pub project_type: i32,
    /// Of the project's regulation, such as 11601000.
    #[serde(deserialize_with = "or_default")]
    pub param_version: u64,
    /// The heading in the list of patches. The results of a merge have none.
    pub tag: Option<String>,
    #[serde(deserialize_with = "or_default")]
    pub params: Vec<ParamDelta>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ParamDelta {
    #[serde(deserialize_with = "or_default")]
    pub name: String,
    #[serde(deserialize_with = "or_default")]
    pub rows: Vec<RowDelta>,
    /// The rows of table params, whole. Older patches have those in `rows` too.
    #[serde(deserialize_with = "or_default")]
    pub groups: Vec<GroupDelta>,
}

/// All rows with one ID in their order, each with all fields. A deleted group has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct GroupDelta {
    #[serde(rename = "ID", deserialize_with = "or_default")]
    pub id: i32,
    #[serde(deserialize_with = "or_default")]
    pub state: DeltaState,
    #[serde(deserialize_with = "or_default")]
    pub rows: Vec<RowDelta>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct RowDelta {
    #[serde(rename = "ID", deserialize_with = "or_default")]
    pub id: i32,
    /// With the ID it names the row, see [`position_map`](super::position_map).
    #[serde(deserialize_with = "or_default")]
    pub index: i32,
    pub name: Option<String>,
    /// All of them for an added row, those that differ for a modified one, none for a deleted one.
    #[serde(deserialize_with = "or_default")]
    pub fields: Vec<FieldDelta>,
    #[serde(deserialize_with = "or_default")]
    pub state: DeltaState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct FieldDelta {
    /// The internal name. Shared, because a patch can have thousands of rows of one param.
    #[serde(serialize_with = "write_shared", deserialize_with = "read_shared")]
    pub field: Arc<str>,
    #[serde(deserialize_with = "or_default")]
    pub value: String,
}

impl Default for FieldDelta {
    fn default() -> Self {
        Self { field: Arc::from(""), value: String::new() }
    }
}

/// A number in the file. One that isn't there means modified.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i32", into = "i32")]
pub enum DeltaState {
    Added,
    #[default]
    Modified,
    Deleted,
    /// Kept, so that a file stays what it is when only its name or tag changes.
    Unknown(i32),
}

impl From<i32> for DeltaState {
    fn from(number: i32) -> Self {
        match number {
            0 => Self::Added,
            1 => Self::Modified,
            2 => Self::Deleted,
            number => Self::Unknown(number),
        }
    }
}

impl From<DeltaState> for i32 {
    fn from(state: DeltaState) -> Self {
        match state {
            DeltaState::Added => 0,
            DeltaState::Modified => 1,
            DeltaState::Deleted => 2,
            DeltaState::Unknown(number) => number,
        }
    }
}

fn or_default<'de, T: Deserialize<'de> + Default, D: Deserializer<'de>>(reader: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(reader)?.unwrap_or_default())
}

fn write_shared<S: Serializer>(text: &Arc<str>, writer: S) -> Result<S::Ok, S::Error> {
    writer.serialize_str(text)
}

fn read_shared<'de, D: Deserializer<'de>>(reader: D) -> Result<Arc<str>, D::Error> {
    or_default::<String, D>(reader).map(Arc::from)
}

impl DeltaPatch {
    pub fn read(data: &[u8]) -> Result<Self> {
        let text = json::decode(data);
        // Serde would take a list for the fields in their order
        if !text.trim_start_matches('\u{feff}').trim_start().starts_with('{') {
            return Err(AppError::invalid("The file doesn't hold a JSON object"));
        }
        json::from_str(&text)
    }

    /// Byte for byte as the C# program writes it.
    pub fn write(&self) -> Result<Vec<u8>> {
        Ok(json::to_string(self, Encoder::Default)?.into_bytes())
    }

    /// `None` for a game this program doesn't know.
    pub fn game(&self) -> Option<ProjectType> {
        ProjectType::from_number(self.project_type)
    }
}

impl RowDelta {
    /// The same fields with the same values, in any order. Names don't count (`RowFieldsEqual`).
    pub fn has_same_fields(&self, other: &Self) -> bool {
        let values: HashMap<_, _> = self.fields.iter().map(|field| (&field.field, &field.value)).collect();
        self.fields.len() == other.fields.len()
            && other.fields.iter().all(|field| values.get(&field.field) == Some(&&field.value))
    }

    /// Takes the name of another, if it has one, and its values (`MergeFields`).
    pub(super) fn merge(&mut self, other: &Self) {
        if other.has_name() {
            self.name.clone_from(&other.name);
        }
        for field in &other.fields {
            match self.fields.iter_mut().find(|own| own.field == field.field) {
                Some(own) => own.value.clone_from(&field.value),
                None => self.fields.push(field.clone()),
            }
        }
    }

    pub(super) fn has_name(&self) -> bool {
        self.name.as_ref().is_some_and(|name| !name.trim().is_empty())
    }
}

impl GroupDelta {
    /// Whether nothing is left of the group.
    pub fn deletes(&self) -> bool {
        self.state == DeltaState::Deleted || self.rows.is_empty()
    }

    /// Both delete the group, or both hold the same rows in the same order (`GroupContentEquals`).
    pub fn has_same_content(&self, other: &Self) -> bool {
        if self.deletes() || other.deletes() {
            return self.deletes() == other.deletes();
        }
        self.rows.len() == other.rows.len()
            && self.rows.iter().zip(&other.rows).all(|(own, other)| own.has_same_fields(other))
    }
}
