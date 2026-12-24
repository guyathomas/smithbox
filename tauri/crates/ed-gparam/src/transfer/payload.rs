//! What Copy, Paste, Export and Import move: groups, fields or values, or a whole file (`GparamTransferPayload.cs`). The
//! clipboard and files have the same JSON.

use sb_containers::DcxType;
use sb_scripts::gparam::{Field, Gparam, GparamVersion, Param};
use sb_settings::json::{self, Encoder};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use ts_rs::TS;

use super::json::{
    field_from_json, file_from_json, from_tag, group_from_json, row_from_json, tag, FieldItem, FileItem, GroupItem,
    RowJson,
};
use crate::gparam_core::{ValueRow, ValueType};

const FORMAT: &str = "Smithbox.Gparam";
const VERSION: i32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GparamTransferKind")]
pub enum Kind {
    #[default]
    Gparam,
    Group,
    Field,
    Values,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Gparam, Self::Group, Self::Field, Self::Values];

    /// As the user reads it, such as "group".
    pub fn name(self, words: &Localization) -> &str {
        words.get(match self {
            Self::Gparam => "GPARAM_Transfer_Kind_Gparam",
            Self::Group => "GPARAM_Transfer_Kind_Group",
            Self::Field => "GPARAM_Transfer_Kind_Field",
            Self::Values => "GPARAM_Transfer_Kind_Values",
        })
    }

    /// As C# reads an enum: its name in any case, or its number.
    fn from_json(json: &RawValue) -> Result<Self, serde_json::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Named {
            Name(String),
            Number(usize),
        }

        let found = match serde_json::from_str(json.get())? {
            Named::Name(name) => Self::ALL.into_iter().find(|kind| format!("{kind:?}").eq_ignore_ascii_case(&name)),
            Named::Number(number) => Self::ALL.get(number).copied(),
        };
        found.ok_or_else(|| serde::de::Error::custom(format_args!("unknown Kind {json}")))
    }
}

/// Where the data was taken from, for the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Source {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Items {
    File(Box<Gparam>, DcxType),
    Groups(Vec<Param>),
    Fields(Vec<Field>),
    Values(ValueType, Vec<ValueRow>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Payload {
    /// The game of the project that it was taken from, such as "ER".
    pub game: Option<String>,
    pub source: Source,
    /// From an export of a version that wrote the bare object.
    pub is_legacy: bool,
    pub items: Items,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Envelope<'a, T> {
    format: &'a str,
    version: i32,
    kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    game: Option<&'a str>,
    source: &'a Source,
    #[serde(skip_serializing_if = "Option::is_none")]
    field_type: Option<&'a str>,
    items: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Found {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    version: Option<i32>,
    #[serde(default)]
    kind: Option<Box<RawValue>>,
    #[serde(default)]
    game: Option<String>,
    #[serde(default)]
    source: Option<Source>,
    #[serde(default)]
    field_type: Option<String>,
    #[serde(default)]
    items: Option<Vec<Box<RawValue>>>,
}

impl Payload {
    pub fn kind(&self) -> Kind {
        match self.items {
            Items::File(..) => Kind::Gparam,
            Items::Groups(_) => Kind::Group,
            Items::Fields(_) => Kind::Field,
            Items::Values(..) => Kind::Values,
        }
    }

    pub fn count(&self) -> usize {
        match &self.items {
            Items::File(..) => 1,
            Items::Groups(groups) => groups.len(),
            Items::Fields(fields) => fields.len(),
            Items::Values(_, rows) => rows.len(),
        }
    }

    /// None when a number in it is infinite or none at all: JSON has no such numbers.
    pub fn to_json(&self) -> sb_contract::Result<Option<String>> {
        let text = match &self.items {
            Items::File(file, compression) => self.write([FileItem::new((**file).clone(), *compression)]),
            Items::Groups(groups) => self.write(groups.iter().cloned().map(GroupItem::new)),
            Items::Fields(fields) => self.write(fields.iter().cloned().map(FieldItem::new)),
            Items::Values(_, rows) => self.write(rows.iter().map(RowJson)),
        }?;
        // Nothing else is written as null, and the quotation marks in texts are escaped
        Ok((!text.contains("\": null")).then_some(text))
    }

    fn write<T: Serialize>(&self, items: impl IntoIterator<Item = T>) -> sb_contract::Result<String> {
        let envelope = Envelope {
            format: FORMAT,
            version: VERSION,
            kind: self.kind(),
            game: self.game.as_deref(),
            source: &self.source,
            field_type: match &self.items {
                Items::Values(value_type, _) => Some(tag(*value_type)),
                _ => None,
            },
            items: items.into_iter().collect(),
        };
        json::to_string(&envelope, Encoder::Default)
    }

    /// Reads what [`to_json`](Self::to_json) or an older version wrote. Otherwise it says why it can't.
    pub fn parse(text: &str, words: &Localization) -> Result<Self, String> {
        let text = text.trim_start_matches('\u{feff}');
        if text.trim().is_empty() {
            return Err(words.get("GPARAM_Transfer_Parse_Empty").to_owned());
        }
        let Ok(root) = serde_json::from_str::<&RawValue>(text) else {
            return Err(words.get("GPARAM_Transfer_Parse_Not_Json").to_owned());
        };
        let unknown = || words.get("GPARAM_Transfer_Parse_Unknown").to_owned();
        if !root.get().starts_with('{') {
            return Err(unknown());
        }
        let invalid = |error: serde_json::Error| words.format("GPARAM_Transfer_Parse_Invalid", &[&error.to_string()]);
        let members: indexmap::IndexMap<String, Box<RawValue>> = serde_json::from_str(root.get()).map_err(invalid)?;
        let has = |name: &str| members.contains_key(name);

        let mut is_legacy = false;
        let (kind, found) = if has("Format") {
            let found: Found = serde_json::from_str(root.get()).map_err(invalid)?;
            if found.format.as_deref() != Some(FORMAT) {
                return Err(unknown());
            }
            if let Some(version) = found.version.filter(|version| *version > VERSION) {
                return Err(words.format("GPARAM_Transfer_Parse_Newer_Version", &[&version, &VERSION]));
            }
            let kind = found.kind.as_deref().map(Kind::from_json).transpose().map_err(invalid)?;
            (kind.unwrap_or_default(), found)
        } else {
            is_legacy = true;
            let bare = |kind| Some((kind, None, root.to_owned()));
            // Each has something that the others don't
            let found = if has("FieldType") && has("Value") {
                let field_type = serde_json::from_str(members["FieldType"].get()).map_err(invalid)?;
                Some((Kind::Values, field_type, members["Value"].clone()))
            } else if has("$type") {
                bare(Kind::Field)
            } else if has("Params") {
                bare(Kind::Gparam)
            } else if has("Fields") {
                bare(Kind::Group)
            } else {
                None
            };
            let (kind, field_type, item) = found.ok_or_else(unknown)?;
            let items = Some(vec![item]);
            (kind, Found { format: None, version: None, kind: None, game: None, source: None, field_type, items })
        };

        let items = found.items.unwrap_or_default();
        let nothing = || words.get("GPARAM_Transfer_Parse_No_Items").to_owned();
        let first = items.first().ok_or_else(nothing)?;
        let unreadable = || words.format("GPARAM_Transfer_Parse_Item_Invalid", &[&kind.name(words)]);
        let items = match kind {
            Kind::Gparam => {
                let file = file_from_json(first, GparamVersion::V3).map_err(invalid)?.ok_or_else(nothing)?;
                Items::File(Box::new(file), DcxType::None)
            }
            Kind::Group => Items::Groups(all(&items, group_from_json).map_err(invalid)?.ok_or_else(unreadable)?),
            Kind::Field => Items::Fields(all(&items, field_from_json).map_err(invalid)?.ok_or_else(unreadable)?),
            Kind::Values => {
                let name = found.field_type.filter(|name| !name.is_empty()).ok_or_else(unreadable)?;
                let of_type = from_tag(&name)
                    .ok_or_else(|| invalid(serde::de::Error::custom(format_args!("unknown FieldType `{name}`"))))?;
                let rows = all(&items, |row| row_from_json(of_type, row)).map_err(invalid)?;
                Items::Values(of_type, rows.ok_or_else(unreadable)?)
            }
        };
        Ok(Self { game: found.game, source: found.source.unwrap_or_default(), is_legacy, items })
    }

    /// What it is and where it is from, in several lines.
    pub fn describe(&self, words: &Localization, origin: &str) -> String {
        let Source { file, group, field } = &self.source;
        let from: Vec<_> =
            [file, group, field].into_iter().flatten().filter(|part| !part.is_empty()).cloned().collect();
        let from = match from.is_empty() {
            true => words.get("GPARAM_Transfer_Source_Unknown").to_owned(),
            false => from.join(" / "),
        };
        let game = self.game.as_deref().unwrap_or("?");
        let kind = self.kind().name(words);
        let text = words.format("GPARAM_Transfer_Describe_Payload", &[&kind, &self.count(), &from, &game, &origin]);
        match self.is_legacy {
            true => format!("{text}\n{}", words.get("GPARAM_Transfer_Describe_Payload_Legacy")),
            false => text,
        }
    }
}

type Read<T> = Result<Option<T>, serde_json::Error>;

/// None when one of them is null.
fn all<T>(items: &[Box<RawValue>], read: impl Fn(&RawValue) -> Read<T>) -> Read<Vec<T>> {
    items.iter().map(|item| read(item)).collect()
}
