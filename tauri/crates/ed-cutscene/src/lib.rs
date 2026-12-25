//! The Cutscene Editor.

pub mod core;
pub mod ui;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-cutscene/core", core::register);
    r.module("ed-cutscene/ui", ui::register);
}
