//! The layouts of icon sheets: the named cells that the menus of the games cut their icons from, in a `.sblytbnd` beside the
//! TPF, or for DS3 and BB in files that come with Smithbox.
//!
//! - [`document`]: a `.layout` file that keeps every byte.
//! - [`layout`]: its atlases and cells. [`geometry`]: free places, names, checks.
//! - [`bank`]: the containers with layouts, a part of the project, and how they are saved.
//! - [`edit`]: which cells a view has selected, and every edit.
//! - [`cells`]: images into cells, new cells for images, and the low sheet.
//! - [`icons`]: which cell is the icon of a param's field, and which rows show a cell.

pub mod bank;
pub mod cells;
mod commands;
pub mod document;
pub mod edit;
pub mod geometry;
pub mod icons;
pub mod layout;
pub(crate) mod loading;
mod saving;
pub mod twin;

use std::sync::Arc;

use sb_contract::Registry;

use crate::bank::SavedWithTextures;

pub use commands::*;

/// The elements of a layout: a sheet, and a cell on it.
pub const ATLAS: &str = "TextureAtlas";
pub const CELL: &str = "SubTexture";
/// Starts the key of a layout that is a file of the project, over those of Smithbox.
pub const PROJECT_KEY: &str = "project:";

pub fn register(r: &mut Registry) {
    r.service::<dyn SavedWithTextures>(Arc::new(saving::Layouts));
    commands::register(r);
}
