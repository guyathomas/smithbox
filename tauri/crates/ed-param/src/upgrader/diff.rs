//! What a version of the game changed, in a file. It is read backwards: with it the older version can be made from the
//! newer one (`RegulationDiff.cs`).

use std::io;

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_settings::json;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::ser::{CharEscape, Formatter};

use crate::assets::read_json;

const FORMAT: i32 = 1;

/// Reads the texts in the order they were written, and so do `Fields` and the others below.
type Texts = IndexMap<String, String>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RegulationDiff {
    #[serde(skip_serializing_if = "is_default")]
    pub format: i32,
    #[serde(skip_serializing_if = "is_default")]
    pub game: String,
    #[serde(skip_serializing_if = "is_default")]
    pub from_version: u64,
    #[serde(skip_serializing_if = "is_default")]
    pub to_version: u64,
    /// `Smithbox` for those that come with the program, `User` for those that were made in it.
    #[serde(skip_serializing_if = "is_default")]
    pub generator: String,
    /// Those that both versions have.
    #[serde(skip_serializing_if = "is_default")]
    pub params: Vec<ParamDiff>,
    /// Those that only the newer version has.
    #[serde(skip_serializing_if = "is_default")]
    pub added_params: Vec<String>,
    /// Those that only the older version has, or that can't be read in the newer one, with their whole file.
    #[serde(skip_serializing_if = "is_default")]
    pub removed_params: Vec<RemovedParam>,
    /// Those that can't be read in the older version. An upgrade leaves them out.
    #[serde(skip_serializing_if = "is_default")]
    pub unloaded_params: Vec<String>,
}

impl Default for RegulationDiff {
    fn default() -> Self {
        Self {
            format: FORMAT,
            game: String::new(),
            from_version: 0,
            to_version: 0,
            generator: String::new(),
            params: Vec::new(),
            added_params: Vec::new(),
            removed_params: Vec::new(),
            unloaded_params: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ParamDiff {
    #[serde(skip_serializing_if = "is_default")]
    pub name: String,
    #[serde(skip_serializing_if = "is_default")]
    pub param_type: String,
    #[serde(skip_serializing_if = "is_default")]
    pub from_row_size: u32,
    #[serde(skip_serializing_if = "is_default")]
    pub to_row_size: u32,
    /// Of the newer param (`fields::hash`), so that nothing is made from another one than the diff is for.
    #[serde(skip_serializing_if = "is_default")]
    pub to_hash: String,
    /// Rows that only the newer version has.
    #[serde(skip_serializing_if = "is_default")]
    pub added_rows: Vec<RowKey>,
    /// Rows that only the older version has, with their place in it.
    #[serde(skip_serializing_if = "is_default")]
    pub removed_rows: Vec<RowChange>,
    /// Rows of both versions that differ.
    #[serde(skip_serializing_if = "is_default")]
    pub changed_rows: Vec<RowChange>,
    /// All rows in the older order. Only when that doesn't follow from the newer one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<RowKey>>,
    #[serde(skip_serializing_if = "is_default")]
    pub field_moves: Vec<FieldMove>,
    /// What rows that the mod added get in fields that are new.
    #[serde(skip_serializing_if = "is_default")]
    pub field_defaults: Texts,
    /// Values that changed in nearly all rows: field, older value, newer value. Rows that the mod added follow.
    #[serde(skip_serializing_if = "is_default")]
    pub value_remaps: IndexMap<String, Texts>,
}

impl ParamDiff {
    pub fn has_row_changes(&self) -> bool {
        !self.added_rows.is_empty()
            || !self.removed_rows.is_empty()
            || !self.changed_rows.is_empty()
            || self.order.is_some()
    }
}

/// A row by its ID, and which of the rows with that ID it is, from 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RowKey {
    #[serde(rename = "ID", skip_serializing_if = "is_default")]
    pub id: i32,
    #[serde(skip_serializing_if = "is_default")]
    pub index: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RowChange {
    #[serde(rename = "ID", skip_serializing_if = "is_default")]
    pub id: i32,
    #[serde(skip_serializing_if = "is_default")]
    pub index: i32,
    /// Of a removed row: its index in the older param.
    #[serde(skip_serializing_if = "is_default")]
    pub position: i32,
    /// Whether `name` is the older name, which can be none.
    #[serde(skip_serializing_if = "is_default")]
    pub name_changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The older values of the fields that differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Texts>,
    /// The bytes of the older row, when the fields don't cover all that differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

impl RowChange {
    pub fn key(&self) -> RowKey {
        RowKey { id: self.id, index: self.index }
    }
}

/// The value of the older field `from` is in the newer field `to`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FieldMove {
    #[serde(skip_serializing_if = "is_default")]
    pub from: String,
    #[serde(skip_serializing_if = "is_default")]
    pub to: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RemovedParam {
    #[serde(skip_serializing_if = "is_default")]
    pub name: String,
    /// The file, as base64.
    #[serde(skip_serializing_if = "is_default")]
    pub data: String,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl RegulationDiff {
    pub fn from_json(data: &[u8], words: &Localization) -> Result<Self> {
        let text = json::decode(data);
        if text.trim() == "null" {
            return Err(AppError::invalid(words.get("PARAM_Upgrader_Error_Empty_Diff")));
        }
        let diff: Self = read_json(text.as_bytes())?;
        match diff.format > FORMAT {
            true => Err(AppError::invalid(words.format("PARAM_Upgrader_Error_Newer_Diff", &[&diff.format, &FORMAT]))),
            false => Ok(diff),
        }
    }

    /// In one line: a diff has tens of thousands of values, and line breaks would double it.
    pub fn to_json(&self) -> Result<String> {
        let mut out = Vec::new();
        self.serialize(&mut serde_json::Serializer::with_formatter(&mut out, OneLine))?;
        String::from_utf8(out).map_err(|error| AppError::internal(error.to_string()))
    }
}

/// `System.Text.Json` without `WriteIndented`. `sb_settings::json` only writes the other.
struct OneLine;

impl Formatter for OneLine {
    fn write_string_fragment<W: ?Sized + io::Write>(&mut self, out: &mut W, text: &str) -> io::Result<()> {
        let mut plain = 0;
        let is_escaped = |c: char| !matches!(c, ' '..='~') || matches!(c, '&' | '\'' | '+' | '<' | '>' | '`');
        for (at, c) in text.char_indices().filter(|(_, c)| is_escaped(*c)) {
            out.write_all(&text.as_bytes()[plain..at])?;
            for unit in c.encode_utf16(&mut [0; 2]) {
                write!(out, "\\u{unit:04X}")?;
            }
            plain = at + c.len_utf8();
        }
        out.write_all(&text.as_bytes()[plain..])
    }

    fn write_char_escape<W: ?Sized + io::Write>(&mut self, out: &mut W, escape: CharEscape) -> io::Result<()> {
        let text = match escape {
            CharEscape::Quote => "\\u0022",
            CharEscape::ReverseSolidus => "\\\\",
            CharEscape::Solidus => "/",
            CharEscape::Backspace => "\\b",
            CharEscape::FormFeed => "\\f",
            CharEscape::LineFeed => "\\n",
            CharEscape::CarriageReturn => "\\r",
            CharEscape::Tab => "\\t",
            CharEscape::AsciiControl(byte) => return write!(out, "\\u{byte:04X}"),
        };
        out.write_all(text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_escaped_as_in_net() {
        let diff = RegulationDiff { game: "\"\\/\u{1}\t'+é😀\u{7f}~".to_owned(), ..RegulationDiff::default() };
        assert_eq!(
            diff.to_json().unwrap(),
            r#"{"Format":1,"Game":"\u0022\\/\u0001\t\u0027\u002B\u00E9\uD83D\uDE00\u007F~"}"#
        );
    }

    #[test]
    fn an_old_diff_says_no_more_than_it_has_to() {
        let words = Localization::default();
        let read = |text: &str| RegulationDiff::from_json(text.as_bytes(), &words);
        assert_eq!(read("{}").unwrap(), RegulationDiff::default());
        let diff =
            read(r#"{"Params":null,"RemovedParams":[{"Name":null}],"FromVersion":18446744073709551615}"#).unwrap();
        assert_eq!((diff.params.len(), diff.from_version), (0, u64::MAX));
        assert_eq!(diff.removed_params, [RemovedParam::default()]);
        let row = r#"{"Params":[{"ChangedRows":[{"NameChanged":true,"Fields":{},"Name":""}],"Order":[]}]}"#;
        assert_eq!(
            read(row).unwrap().to_json().unwrap(),
            format!("{{\"Format\":1,{}", &row[1..])
                .replace(r#""NameChanged":true,"Fields":{},"Name":"""#, r#""NameChanged":true,"Name":"","Fields":{}"#)
        );
        for wrong in
            ["", "null", r#"{"Format":2}"#, r#"{"FromVersion":-1}"#, r#"{"Params":[{"FromRowSize":1.5}]}"#, "[1"]
        {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }
}
