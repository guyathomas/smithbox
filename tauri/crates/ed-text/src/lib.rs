//! The Text Editor.

use sb_contract::Registry;

pub mod text_core;
pub mod tools;
pub mod ui;

pub fn register(r: &mut Registry) {
    r.module("ed-text/text_core", text_core::register);
    r.module("ed-text/ui", ui::register);
    r.module("ed-text/tools", tools::register);
}
