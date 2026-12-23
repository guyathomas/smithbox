use sb_contract::Result;
use sb_settings::json;
use serde::{Deserialize, Serialize};

use super::meta::or_default;

/// The names that users gave to the objects of a Havok file (`HavokAliasFileEntry`), as a file of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct FileAliases {
    /// The name that the Havok file has in its binder: `N:\GR\data\...\c0000.hkx`.
    #[serde(deserialize_with = "or_default")]
    pub path: String,
    #[serde(deserialize_with = "or_default")]
    pub aliases: Vec<Alias>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Alias {
    /// The name of the object in the Havok file.
    #[serde(rename = "ID", deserialize_with = "or_default")]
    pub id: String,
    #[serde(deserialize_with = "or_default")]
    pub name: String,
}

impl FileAliases {
    pub fn read(data: &[u8]) -> Result<Self> {
        json::from_str(&json::decode(data))
    }

    /// The text of the file, as the C# app writes it.
    pub fn write(&self) -> Result<String> {
        json::to_string(self, json::Encoder::Relaxed)
    }

    /// The name of an object. Of several the last one counts.
    pub fn name(&self, id: &str) -> Option<&str> {
        self.aliases.iter().rev().find(|alias| alias.id == id).map(|alias| &*alias.name)
    }
}
