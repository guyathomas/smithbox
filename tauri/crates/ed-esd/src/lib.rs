//! The ESD Editor.

pub mod esd_core;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-esd/esd_core", esd_core::register);
}
