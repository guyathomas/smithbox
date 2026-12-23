//! Everything about maps that needs no editor: which maps a project has, reading and writing one, what the fields of its
//! entries mean, and the search and mass edit over them.
//!
//! It reads the saved files. What the Map Editor has open and unsaved comes through `sb_contract::OpenMaps`.

pub mod meta;
pub mod query_core;
pub mod read;
