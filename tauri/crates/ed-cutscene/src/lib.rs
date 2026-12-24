//! The Cutscene Editor.

pub mod core;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-cutscene/core", core::register);
}
