//! The EMEVD Editor.

use sb_contract::Registry;

pub mod emevd_core;
pub mod merge;
pub mod tools;
pub mod ui;

pub fn register(r: &mut Registry) {
    r.module("ed-emevd/emevd_core", emevd_core::register);
    r.module("ed-emevd/ui", ui::register);
    r.module("ed-emevd/tools", tools::register);
    r.module("ed-emevd/merge", merge::register);
}
