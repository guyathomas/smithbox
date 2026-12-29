//! The GPARAM Editor.

pub mod gparam_core;
pub mod merge;
pub mod search_massedit;
pub mod transfer;
pub mod ui;
pub mod viewport;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-gparam/gparam_core", gparam_core::register);
    r.module("ed-gparam/merge", merge::register);
    r.module("ed-gparam/search_massedit", search_massedit::register);
    r.module("ed-gparam/transfer", transfer::register);
    r.module("ed-gparam/ui", ui::register);
    r.module("ed-gparam/viewport", viewport::register);
}
