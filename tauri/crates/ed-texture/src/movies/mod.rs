//! The menus and HUDs of the games: Scaleform movies, `.gfx` files in `/menu`.
//!
//! - [`movie`]: a movie whose tags have numbers. [`scene`]: what it shows at a frame.
//! - [`bank`]: the open movies, a part of the project, and how they are saved.
//! - [`edit`]: every edit. [`details`]: what the page shows of a movie and an instance.
//! - [`images`]: where the images of the movies are. [`config`]: images that the user wants to see in place of others.
//! - [`icons`]: the pages with icons of items. [`injector`]: adding one to the sheets and the movies.

pub mod bank;
mod commands;
pub mod config;
pub mod details;
pub mod edit;
mod file_checks;
pub mod icons;
pub mod images;
pub mod injector;
pub mod movie;
pub mod scene;

use std::sync::Arc;

use sb_contract::Registry;

use crate::bank::SavedWithTextures;

pub use commands::*;

pub fn register(r: &mut Registry) {
    r.service::<dyn SavedWithTextures>(Arc::new(bank::Movies));
    commands::register(r);
    file_checks::register(r);
}
