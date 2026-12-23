//! The edits, the views with their selection, and the clipboard. Package `param-edit-core` (tauri/docs/wave-1.md).
//!
//! [`ParamViews`] is a part of the project, there as long as its params are loaded. Every edit is one of the actions here
//! and goes into the one history of the editor, [`HISTORY`]. An edit names its rows by id, because the selection can have
//! moved since the user began it.

mod add;
mod clipboard;
mod commands;
mod duplicate;
mod fields;
mod groups;
mod navigate;
mod order;
mod remove;
mod reset;
mod values;
mod views;

use sb_contract::{HistoryId, Project};
use sb_settings::Localization;

pub use add::{IfTaken, InsertRows, NewNames, Place};
pub use clipboard::{Clipboard, ClipboardInfo, Copied, PastePlace};
pub use commands::*;
pub use duplicate::{duplicate, duplicate_targets, duplicate_to, reference_fields, ReferenceField};
pub use fields::{FieldEdit, SetFields};
pub use groups::{group_equals, group_index, is_table_param, position_of, row_at_position, row_groups, sorted_index};
pub use navigate::navigate;
pub(crate) use navigate::reveal;
pub use order::ReorderRows;
pub use remove::DeleteRows;
pub use reset::{reset_rows, ResetCounts, ResetToVanilla};
pub use values::{field_value, format_field, integer_range, parse_field, step_field, InputRules, ParamField};
pub use views::{ParamView, ParamViews};

/// All views of the Param Editor share one history, as in C#: an undo takes back the last edit, whichever view made it.
pub const HISTORY: HistoryId = HistoryId { editor: "param", view: 0 };

/// A text in the user's language.
fn text(project: &Project, key: &str) -> String {
    project.shared.get::<Localization>().get(key).to_owned()
}
