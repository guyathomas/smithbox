//! The File Browser: every file of the game and the project, what is in the binders among them, and tools to get them out.
//!
//! - [`container`]: binders and TPFs of all games, also those inside of others.
//! - [`tree`]: the files by folder, and which of them the project has.
//! - [`views`]: what each view shows and has selected, and links to it.
//! - [`contents`]: what is in the file that a view shows.
//! - [`lists`]: the lists of the page.
//! - [`actions`]: bookmarks, copying a game's file to the project, and showing one in the file manager.
//! - [`preview`]: a texture as a picture, a text as text, and anything else in hexadecimal digits.
//! - [`export`]: files, entries of binders and textures as files in a folder of the user.
//! - [`search`]: which binders have an entry or a texture with a name.
//! - [`unpack`]: all files of the game's archives as loose files, and removing them again.
//!
//! `docs/packages/core-file-browser.md` has the commands and what differs from the C# program.

pub mod actions;
pub mod container;
pub mod contents;
pub mod editor;
pub mod export;
pub mod lists;
pub mod preview;
pub mod search;
pub mod tree;
pub mod unpack;
pub mod views;

use sb_contract::Registry;

/// The id of the editor.
pub const EDITOR: &str = "file";

pub fn register(r: &mut Registry) {
    r.module("ed-files/views", views::register);
    r.module("ed-files/actions", actions::register);
    r.module("ed-files/preview", preview::register);
    r.module("ed-files/export", export::register);
    r.module("ed-files/search", search::register);
    r.module("ed-files/unpack", unpack::register);
}
