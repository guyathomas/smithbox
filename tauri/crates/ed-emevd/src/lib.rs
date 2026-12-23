//! The EMEVD Editor.

use sb_contract::Registry;

pub mod emevd_core;

pub fn register(r: &mut Registry) {
    r.module("ed-emevd/emevd_core", emevd_core::register);
}
