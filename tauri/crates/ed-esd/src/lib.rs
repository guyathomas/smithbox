//! The ESD Editor.

pub mod esd_core;
pub mod merge;
pub mod tools;
pub mod ui;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-esd/esd_core", esd_core::register);
    r.module("ed-esd/ui", ui::register);
    r.module("ed-esd/tools", tools::register);
    r.module("ed-esd/merge", merge::register);
}
