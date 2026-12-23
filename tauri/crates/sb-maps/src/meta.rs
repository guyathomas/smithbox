//! What the fields of map entries mean, and the other lists about maps that come with the program or a project.

use std::collections::HashMap;

use sb_contract::ProjectType;
use sb_project::vfs::{Text, Warning};

/// What is known about the fields of a game's map entries (`MsbMeta`).
#[derive(Debug, Default)]
pub struct MapMeta {
    /// By the name of the class and that of the field.
    fields: HashMap<(String, String), FieldMeta>,
}

/// What is known about a field (`MapEntityPropertyFieldMeta`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldMeta {
    /// The name to show instead of the field's own.
    pub alt_name: Option<String>,
    /// The field is written by the file itself, and isn't shown.
    pub is_index: bool,
}

impl MapMeta {
    /// Reads the files that come with the program. Those that can't be read are warnings.
    pub fn load(_game: ProjectType, _text: &Text) -> (Self, Vec<Warning>) {
        // map-meta
        (Self::default(), Vec::new())
    }

    /// `owner` is the C# name of the class that has the field, such as `SoulsFormats.MSBE+Part+Enemy`.
    pub fn field(&self, owner: &str, field: &str) -> Option<&FieldMeta> {
        self.fields.get(&(owner.to_owned(), field.to_owned()))
    }
}
