//! The Texture Editor: the containers with textures of the games, and the menus and HUDs in Scaleform movies.
//!
//! - [`bank`]: the containers of the project and the game: opening, saving, copying, and comparing with the game's.
//! - [`edit`]: the views and every edit, each of which is one step to undo.
//! - [`lists`]: the lists of the page.
//! - [`props`]: the properties of a texture for a property grid.
//! - [`pictures`]: what the viewer shows, and small pictures for everyone else.
//! - [`transfer`]: importing images and exporting textures.
//! - [`layouts`]: the named cells of icon sheets.
//! - [`icons`]: the icons that the fields of params have the numbers of.
//! - [`movies`]: the movies, their preview and the icons of items in them.
//!
//! `docs/packages/visual-texture-core.md` has all commands and what a page needs to know, and
//! `docs/packages/visual-texture-layout.md` those of the layouts, `docs/packages/visual-texture-gfx-ui.md` those of the movies, and
//! `docs/packages/renderer-icons.md` those of the icons.

pub mod bank;
pub mod edit;
pub mod icons;
pub mod layouts;
pub mod lists;
pub mod movies;
pub mod pictures;
pub mod props;
pub mod transfer;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-texture/bank", bank::register);
    r.module("ed-texture/edit", edit::register);
    r.module("ed-texture/lists", lists::register);
    r.module("ed-texture/props", props::register);
    r.module("ed-texture/pictures", pictures::register);
    r.module("ed-texture/transfer", transfer::register);
    r.module("ed-texture/layouts", layouts::register);
    r.module("ed-texture/movies", movies::register);
    r.module("ed-texture/icons", icons::register);
}
