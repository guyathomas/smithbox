//! The GPARAM files of a project: opening, editing with undo, comparing and saving. Package `script-gparam-core`.
//!
//! [`GparamFiles`] is a part of the project with the files that are open. Reading it needs only a shared lock. Whoever changes a
//! file makes a [`GparamEdit`] and runs it with `Edit::execute`. [`GparamAnnotations`] has the names for groups and fields.
//!
//! Each group, field and row has an id of the project (tauri/docs/architecture/backend.md §4.6). It stays the same when others
//! are added, and comes back when a deletion is undone. In C# they are values, `IFieldValue`; here those are rows, each with a
//! value.

mod annotations;
mod changes;
mod copying;
mod doc;
mod editor;
mod edits;
mod extras;
pub(crate) mod files;
mod saving;
mod value;

use std::sync::Arc;

use sb_contract::Registry;

pub use annotations::{
    EnumOption, FieldAnnotation, GparamAnnotations, GparamEnum, GroupAnnotation, Language, LanguageText,
};
pub use changes::GparamEdit;
pub use copying::{copy_as, delete_copy, is_in_project};
pub use doc::{Field, GparamDoc, Group};
pub use editor::GparamEditor;
pub use edits::{CopyTo, RowPlace, Slots};
pub use files::{close, list, open, reload, GparamFiles, Reader};
pub use saving::{pending_files, Which};
pub(crate) use value::float_key;
pub use value::{Change, Value, ValueRow, ValueType};

const EDITOR: &str = "gparam";

/// The commands of the lists and the fields are in [`ui`](crate::ui).
pub fn register(r: &mut Registry) {
    r.editor(Arc::new(GparamEditor));
}
