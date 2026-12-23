//! The Sound Editor.

pub mod backend;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-sound/backend", backend::register);
}
