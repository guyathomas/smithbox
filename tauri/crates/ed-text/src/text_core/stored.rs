//! Exported texts, as the C# program has them (`StoredFmgContainer.cs`, `TextExport.cs`), so that both read each other's.

use sb_contract::{AppError, Result};
use sb_scripts::fmg::{Entry, Fmg, FmgVersion};
use sb_settings::json::{self, Encoder};
use serde::{Deserialize, Serialize};

use super::assets::from_object;

macro_rules! json {
    ($($(#[$outer:meta])* $name:ident { $($(#[$inner:meta])* $field:ident: $type:ty,)* })*) => {$(
        $(#[$outer])*
        #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        pub struct $name { $($(#[$inner])* pub $field: $type,)* }
    )*};
}

json! {
    /// The texts of a container. Everything can be missing, as other programs write these files too.
    StoredFmgContainer {
        /// The name the user gave the export.
        name: Option<String>,
        /// The file that they are from, such as `item_dlc02`. Older exports don't have it.
        source_container: Option<String>,
        /// Its language, as [`language_name`](super::language_name) has it.
        source_category: Option<String>,
        fmg_wrappers: Option<Vec<StoredFmgWrapper>>,
    }
    StoredFmgWrapper {
        name: Option<String>,
        /// In the container.
        #[serde(rename = "ID")]
        id: i32,
        fmg: Option<StoredFmg>,
    }
    StoredEntry {
        #[serde(rename = "ID")]
        id: i32,
        text: Option<String>,
    }
    /// The list of entries that a user picked.
    TextExportList {
        entries: Option<Vec<TextExportEntry>>,
    }
    TextExportEntry {
        container_name: Option<String>,
        fmg_name: Option<String>,
        #[serde(rename = "EntryID")]
        entry_id: i32,
        entry_text: Option<String>,
    }
}

/// An FMG with what its file says beside the texts, which an import doesn't look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct StoredFmg {
    pub name: Option<String>,
    pub entries: Option<Vec<StoredEntry>>,
    version: i32,
    big_endian: bool,
    unicode: bool,
    compression: i32,
}

/// Of C#'s `DCX.Type`. An FMG in a binder isn't compressed by itself.
const NOT_COMPRESSED: i32 = 1;

impl Default for StoredFmg {
    fn default() -> Self {
        let fmg = Fmg::default();
        Self::new(None, &fmg, fmg.entries.iter())
    }
}

impl StoredFmg {
    /// With all entries of an FMG, or some.
    pub fn new<'a>(name: Option<String>, of: &Fmg, entries: impl IntoIterator<Item = &'a Entry>) -> Self {
        let entry = |entry: &Entry| StoredEntry { id: entry.id, text: entry.text.clone() };
        Self {
            name,
            entries: Some(entries.into_iter().map(entry).collect()),
            version: match of.version {
                FmgVersion::DemonsSouls => 0,
                FmgVersion::DarkSouls1 => 1,
                FmgVersion::DarkSouls3 => 2,
            },
            big_endian: of.big_endian,
            unicode: of.unicode,
            compression: NOT_COMPRESSED,
        }
    }
}

/// The text of a file with an export, as `StoredFmgJson.Serialize` gives it.
pub fn write_stored(container: &StoredFmgContainer) -> Result<String> {
    json::to_string(container, Encoder::Relaxed)
}

/// Reads the bytes of such a file. Comments are skipped.
pub fn read_stored(file: &[u8]) -> Result<StoredFmgContainer> {
    let text = json::decode(file);
    let read: Result<Option<StoredFmgContainer>> = from_object(&without_comments(&text));
    read?.ok_or_else(|| AppError::invalid("The file has only \"null\""))
}

/// Blanks out `//` and `/* */` outside of strings. Everything else keeps its place, for the messages about errors.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['"', '/']) {
        let (before, from) = rest.split_at(start);
        out.push_str(before);
        let length = if from.starts_with('"') {
            string_length(from)
        } else if from.starts_with("//") {
            from.find('\n').unwrap_or(from.len())
        } else if let Some(comment) = from.strip_prefix("/*") {
            comment.find("*/").map_or(from.len(), |end| end + 4)
        } else {
            1
        };
        let (part, after) = from.split_at(length);
        match length > 1 && part.starts_with('/') {
            true => out.extend(part.chars().map(|c| if c == '\n' { '\n' } else { ' ' })),
            false => out.push_str(part),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Of a string that begins here, with its quotation marks.
fn string_length(text: &str) -> usize {
    let mut is_escaped = false;
    for (index, byte) in text.bytes().enumerate().skip(1) {
        match byte {
            b'"' if !is_escaped => return index + 1,
            _ => is_escaped = byte == b'\\' && !is_escaped,
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_are_skipped_but_not_in_a_text() {
        let file = r#"// é
        { "Name": "a // \" /* b */", /* c
        "Name": "d", */ "SourceContainer": "\\", "FmgWrappers": [] }//"#;
        let read = read_stored(file.as_bytes()).unwrap();
        assert_eq!(read.name.as_deref(), Some("a // \" /* b */"));
        assert_eq!(read.source_container.as_deref(), Some("\\"));
        for broken in ["", "null", "\"", "/", "/*", "/*/", "{\"Name\": \"\\", "{/}"] {
            assert!(read_stored(broken.as_bytes()).is_err(), "{broken}");
        }
    }
}
