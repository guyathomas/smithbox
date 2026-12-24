//! The FX Editor.

pub mod core;
pub mod edits;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-fx/core", core::register);
    r.module("ed-fx/edits", edits::register);
}
