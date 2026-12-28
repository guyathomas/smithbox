//! Patches: the changes of some params as a file, to give to others and to put into other projects. Package
//! `param-delta-patcher` (tauri/docs/map-param-2.md §6).
//!
//! [`DeltaPatch`] is what a file holds. [`export_param`] and [`import_param`] make the changes of a param and apply them, and
//! [`ImportPatch`] makes an import one step in the history. [`PatchTree`] is a patch of which some parts are switched off.
//! None of them knows of the interface, since the merge of params uses them too; [`DeltaPatches`] is what the tool shows.
//!
//! On purpose this isn't as in C#:
//! - An import can be undone, and one that changes nothing leaves the params unmarked.
//! - Everything is computed before the first change. In C# a byte array that can't be read ends an import halfway. Here it is
//!   skipped. The same goes for a row that is added twice with overwriting on, and what a patch does to a row after an added
//!   one took its place is lost there. Here the later change counts.
//! - "Insert and Overwrite" deletes the rows that a patch deletes, if that is allowed. C# does it with groups, but adds the
//!   single rows.
//! - What is modified is known exactly (see `bank/diff.rs`), so "Restrict Row Modification" can protect other rows than in
//!   C#.
//! - An import that gives a param more rows than its file can have is refused.
//! - The list has only `.json` files, and those that can't be read with the reason. C# shows them as empty patches. A patch
//!   without a tag, such as the result of a merge, is under "General"; with one C# can't show the list.
//! - A patch doesn't get the name of another one, which C# would overwrite.
//! - An export asks about an existing file and refuses a bad name before the preview. When the file can't be written the
//!   preview stays open and says so, where C# reports a success.
//! - An export without any changes says so instead of showing an empty preview.

mod action;
mod commands;
mod convert;
mod export;
mod files;
mod import;
mod patch;
mod tree;

pub use action::ImportPatch;
pub use commands::*;
pub use convert::convert_position_rows;
pub(crate) use export::changed_rows;
pub use export::{diff_groups, export_param, position_map, ExportRows, RowWriter};
pub use files::{PatchFile, PatchFolder, PatchHeader};
pub(crate) use import::import_merged;
pub use import::{import_param, ImportMode, ImportOptions, ImportTarget, ParamChange};
pub use patch::{DeltaPatch, DeltaState, FieldDelta, GroupDelta, ParamDelta, RowDelta};
pub use tree::{Line, PatchTree, Switch};
