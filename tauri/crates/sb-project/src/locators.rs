//! Which file each model, texture and collision is in, and the names the renderer finds them by. Package
//! `renderer-locators` (tauri/docs/formats/renderer-locators.md).
//!
//! What is in a container has a virtual path, the same for every game: `chr/c1000/model/c1000.flver`. The functions of
//! [`models`] and [`textures`] make them, and [`relative_path`] turns one into the file a game has it in.
//!
//! Some of this looks for files, so call it in a task.

mod descriptor;
mod ignore_case;
pub mod models;
mod path_builder;
pub mod resource_name;
mod shipped;
#[cfg(test)]
mod tests;
mod text;
mod texture_index;
mod texture_upgrades;
pub mod textures;

pub use descriptor::ResourceDescriptor;
pub use path_builder::{asset_map_id, is_map_id, relative_path};
pub use texture_index::{choose_container, Container, TextureIndex};
pub use texture_upgrades::upgraded_texture;
