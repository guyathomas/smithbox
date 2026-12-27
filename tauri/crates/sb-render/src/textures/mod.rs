//! Textures of the games, from the bytes of a TPF to an index that shaders read them by.
//!
//! Loading works on any thread: [`TextureData`] is the pixels as a graphics card takes them, [`upload`] makes a texture of
//! them, and a [`TextureSlot`] puts it in the [`TextureTables`], which every material shader reads with `TexturePools.wgsl`.
//! [`TextureResource::load`] does all of it.

#[cfg(test)]
mod card_tests;
mod data;
mod defaults;
mod formats;
mod ps4;
mod resource;
mod slot;
mod table;
mod tables;
mod upload;
mod watched;

use crate::gpu_core::ShaderFile;

pub use data::{NotShown, Sizes, TextureData, TextureError, TextureKind};
pub use resource::{LoadError, TextureResource};
pub use slot::{FillError, TextureSlot};
pub use tables::{TableSizes, TableStats, TablesError, TextureTables};
pub use upload::{upload, UploadError};
pub(crate) use watched::{number_of, WatchedTextures};

/// The shader files of this package, for [`Shaders::new`](crate::gpu_core::Shaders::new)
pub const SHADERS: &[ShaderFile] = &[("TexturePools.wgsl", include_str!("shaders/TexturePools.wgsl"))];
