//! The Lua Editor.

pub mod battle;
pub mod editor;
pub mod sim;
pub use battle::viewport;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-lua/editor", editor::register);
    r.module("ed-lua/battle", battle::register);
}
