//! The edits of map objects. Package `map-actions` (tauri/docs/map-map.md).
//!
//! Every edit of an open map is a [`MapStep`]. The functions here make one from what the maps hold now: `None` when
//! there is nothing to change, an error when it can't be done. [`MapStep::run`] does it, as a step in the history of
//! the view that has the objects, or as a part of the group that runs. Before you make one, take a live value back
//! ([`take_back`](sb_edit::Edit::take_back)), or the step keeps it as the old one.
//!
//! An edit names its objects by id. The selection can have moved since the user began it.
//!
//! The parts, regions and events of a map refer to each other by name. A step that adds, removes, renames or sorts some
//! also corrects the references that would mean something else afterwards. They are among the objects that it names as
//! changed.

mod add;
mod change_kind;
mod commands;
mod delete;
mod duplicate;
mod entries;
mod fields;
mod lists;
mod loose;
mod names;
mod order;
mod places;
mod references;
mod relocate;
mod rename;
mod step;
mod texts;

pub use add::{add, classes, create, new_object, Added};
pub use change_kind::change_class;
pub use commands::*;
pub use delete::{broken_by_deleting, clear_references, delete, describe_references};
pub use duplicate::{copy_objects, duplicate, paste, CopiedObjects, Copies, DuplicateOptions};
pub use entries::{make_entries_unique, prefix_entries, rename_entry, strip_references};
pub use fields::{add_item, copy_array, edit_property, remove_item, set_field, set_fields, set_groups, NewGroups};
pub use lists::{ChangedLists, UnsavedLists};
pub use names::{name_clashes, PartNumber, PartNumbers, UsedNames};
pub use order::{reorder, Direction};
pub use references::{references_from, references_to, Reference};
pub use relocate::{broken_by_moving, move_objects, MoveOptions};
pub use rename::{rename, rename_after_models, rename_all};
pub use step::MapStep;
