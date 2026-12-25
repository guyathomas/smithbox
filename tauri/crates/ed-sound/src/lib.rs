//! The Sound Editor.

pub mod backend;
pub mod ui;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-sound/backend", backend::register);
    r.module("ed-sound/ui", ui::register);
}
