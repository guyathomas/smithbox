//! The Time Act Editor.

pub mod merge;
pub mod tae_data;
pub mod tae_edit;
pub mod ui;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-tae/tae_data", tae_data::register);
    r.module("ed-tae/tae_edit", tae_edit::register);
    r.module("ed-tae/ui", ui::register);
    r.module("ed-tae/merge", merge::register);
}
