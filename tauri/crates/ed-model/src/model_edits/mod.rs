//! The edits of the Model Editor. Package `visual-model-edits`.
//!
//! Every edit is one of the actions here, in the history of the view that shows the model. An edit names its objects by id,
//! because the selection can have moved since the user began it.

mod add;
mod commands;
mod describe;
mod fields;
pub mod mesh_transform;
mod meshes;
mod objects;
mod picker;
pub mod remapper;
mod transform;

pub use add::{new_bone, new_dummy, new_material};
pub use commands::*;
pub(crate) use describe::{name_dummy, name_mesh};
pub use describe::{name_object, name_objects};
pub(crate) use fields::gone;
pub use fields::{EditFields, FieldEdit};
pub use meshes::{MoveMeshes, ReplaceGeometry};
pub use objects::{AddObject, DeleteObjects, DuplicateObjects, Move, ReorderObject};
pub use picker::*;
pub use transform::{attach, gizmo_pose, movable, pull_to, reparent, transform};
pub(crate) use transform::{gizmo_pose_in, pull_to_in, transform_in};
