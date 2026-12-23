//! The Model Editor.

pub mod model_core;
pub mod model_edits;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-model/model_core", model_core::register);
    r.module("ed-model/model_edits", model_edits::register);
}
