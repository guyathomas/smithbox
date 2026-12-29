//! The Havok files of a map: its collision, its nav meshes, and the NVA files that place the nav meshes.
//!
//! [`HavokFiles`] is the part of the project with the collision and nav mesh files of the open maps. They are listed when a
//! map loads and read when somebody asks for them, with [`read_files`]. A document never changes: a tool makes another one
//! and puts it in its place with [`replace_files`], which is a step to undo.

mod archive;
mod bank;
mod commands;
mod files;
mod nav_data;
mod removal;
mod review;
mod steps;
mod store;

pub use bank::{read_files, read_template};
pub use commands::{HavokFileItem, HavokFileState};
pub use files::{HavokFile, Layer};
pub use nav_data::nav_mesh_files;
pub use removal::{prepare_removal, remove_collisions, PreparedRemoval, Removal};
pub use review::CollisionReview;
pub use steps::{describe_collision, describe_fall_protection, replace_files, HavokStep, NewContent};
pub use store::{visible_layers, HavokFiles};

pub use commands::register;
