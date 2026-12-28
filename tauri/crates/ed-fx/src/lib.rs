//! The FX Editor.

pub mod core;
pub mod display;
pub mod edits;
pub mod merge;
pub mod ui_list;
pub mod ui_tree;
pub mod viewport;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-fx/core", core::register);
    r.module("ed-fx/edits", edits::register);
    r.module("ed-fx/merge", merge::register);
    r.module("ed-fx/ui_list", ui_list::register);
    r.module("ed-fx/ui_tree", ui_tree::register);
    r.module("ed-fx/viewport", viewport::register);
}
