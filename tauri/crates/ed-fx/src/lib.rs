//! The FX Editor.

pub mod core;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-fx/core", core::register);
}
