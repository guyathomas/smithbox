//! What the FaceGen Editor does with the faces of a project's params: how their fields are shown, who has which face, what is wrong
//! with them, random faces, and faces in files of their own that can go from one game to another. Package `visual-facegen-core`
//! (tauri/docs/packages/visual-facegen-core.md).
//!
//! The maths of FaceGen is in `sb_facegen`, and what the fields of a face mean in `ed_preview::composition`.

mod captions;
mod check;
mod commands;
mod editor;
mod edits;
mod file;
mod import;
mod layout;
mod params;
mod randomise;
mod view;

use std::sync::Arc;

use sb_contract::Registry;

pub use captions::Captions;
pub use check::{FaceCheck, Issue, IssueKind};
pub(crate) use commands::{docs_of_users, edit_name, group_infos, row_of, FaceFieldInfo, FaceGroup, FaceRow, SetKind};
pub use editor::FaceGenEditor;
pub(crate) use edits::set_fields;
pub use file::{new_path, with_extension, FaceFile, Library, LibraryFile, EXTENSION};
pub use import::{is_facegen_field, ImportOptions, ImportPlan};
pub use layout::{field_groups, FieldGroup, FieldKind, LayoutField};
pub use params::{differs, row_label, FaceParams, FaceUser, FaceUsers, FACE_FIELD};
pub use randomise::{randomise, RandomiseOptions};
pub use view::{CopiedGroup, FaceView, FieldSearch, ShownFace};

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(FaceGenEditor));
    r.service::<dyn ed_param::ui_shell_lists::RowLink>(Arc::new(FaceGenEditor));
    commands::register(r);
}
