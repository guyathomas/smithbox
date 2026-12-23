//! The Time Act Editor.

pub mod tae_data;
pub mod tae_edit;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-tae/tae_data", tae_data::register);
    r.module("ed-tae/tae_edit", tae_edit::register);
}
