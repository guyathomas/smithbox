//! The edits, and the views with what each has selected.
//!
//! [`TextureViews`] is a part of the project, there as long as the editor is loaded. Every edit is an [`EditTextures`] and goes
//! into the history of the view it was made in, [`history`]. An edit names its texture or TPF by id, because the selection can
//! have moved since the user began it.

mod action;
mod commands;
mod names;
mod textures;
mod tpfs;
mod views;

use sb_contract::HistoryId;

pub(crate) use action::check_editable;
pub use action::{EditTextures, TextureChange, TextureField};
pub use commands::*;
pub use names::split_name;
pub(crate) use names::{platform_name, same_name, stem_problem, type_name, TextureNames};
pub(crate) use textures::changes_of;
pub use textures::{change_texture, copy_texture, delete_texture, duplicate_texture, paste_textures};
pub use tpfs::{add_copied_tpfs, add_empty_tpf, delete_tpf, duplicate_tpf, rename_tpf, tpf_problem};
pub(crate) use views::emit;
pub use views::{navigate, read, reveal, TextureView, TextureViews};

use crate::bank::EDITOR;

/// Each view has its own, as in C#: an undo takes back the last edit made in that view.
pub fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}
