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
mod atlas_commands;
mod change_kind;
mod clipboard;
mod commands;
mod copier;
mod delete;
mod duplicate;
mod entries;
mod fields;
mod ids;
mod light_atlas;
mod lists;
mod loose;
mod meanings;
mod names;
mod new_atlas_entry;
mod order;
mod paste;
mod places;
mod random;
mod relocate;
mod rename;
mod replicate;
pub(crate) mod rows;
mod step;
mod texts;
mod transforms;

pub(crate) use add::add_rows;
pub use add::{add, classes, create, new_object, Added};
pub use atlas_commands::{AddAtlasEntry, AtlasFile, AtlasRegion, OfAtlas, OfPart};
pub use change_kind::change_class;
pub use clipboard::{Clipboard, Paste, PasteBack, PastedMaps};
pub use commands::*;
pub use delete::{broken_by_deleting, clear_references, delete, describe_references};
pub use duplicate::{duplicate, Copies, DuplicateOptions};
pub use entries::{combine_entries, make_entries_unique, prefix_entries, rename_entry, strip_references};
pub use fields::{
    add_item, can_set, copy_array, edit_property, remove_item, set_field, set_fields, set_groups, NewGroups,
};
pub(crate) use fields::{fields_of as object_fields, Fields};
pub use ids::{IdOptions, UsedIds};
pub use light_atlas::{atlas_entries, atlas_files};
pub use lists::{change_groups, replace_selection_groups, ChangedLists, UnsavedLists};
pub(crate) use names::model_of;
pub use names::{name_clashes, PartNumber, PartNumbers, UsedNames};
pub use new_atlas_entry::{add_atlas_entry, atlas_regions, bake_of, can_add_atlas_entry, NewAtlasEntry};
pub use order::{reorder, Direction};
pub use paste::{copy_objects, paste, paste_back, CopiedObjects, PasteOptions, PastedBack};
pub use random::{RandomTurn, Scramble, Spread};
pub use relocate::{broken_by_moving, move_objects, MoveOptions};
pub use rename::{rename, rename_after_models, rename_all};
pub use replicate::{replicate, Pattern, ReplicateOptions};
pub use step::MapStep;
pub use transforms::{apply_saved, keep_world, move_to_point, set_transforms, Saved};
