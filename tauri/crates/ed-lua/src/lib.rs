//! The Lua Editor.

pub mod editor;
pub mod sim;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-lua/editor", editor::register);
}
