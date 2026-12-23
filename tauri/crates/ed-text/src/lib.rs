//! The Text Editor.

use sb_contract::Registry;

pub mod text_core;

pub fn register(r: &mut Registry) {
    r.module("ed-text/text_core", text_core::register);
}
