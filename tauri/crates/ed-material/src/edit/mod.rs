//! The edits, and the views with what each has selected.
//!
//! [`MaterialViews`] is a part of the project, there as long as its materials are loaded. Every edit is an
//! [`EditMaterials`] and goes into the history of the view it was made in, [`history`]. An edit names its material by id,
//! because the selection can have moved since the user began it.

mod action;
mod commands;
mod entries;
mod files;
mod views;

use sb_contract::HistoryId;

pub use action::{EditMaterials, FileChange};
pub use commands::*;
pub use entries::{add_missing, fix_key, paste_entry, removed_entries, restore_entries, revert_entry, set_texture};
pub use files::{
    delete, duplicate, duplicate_with_textures, import, name_problem, paste_over, rename, revert, unique_name,
    NameCheck, NameUse,
};
pub(crate) use files::{follow_name, is_file_name};
pub use views::{navigate, reveal, MaterialView, MaterialViews, PropertySearch, SearchedList, Selection};

use crate::bank::EDITOR;

/// Each view has its own, as in C#: an undo takes back the last edit made in that view.
pub fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}
