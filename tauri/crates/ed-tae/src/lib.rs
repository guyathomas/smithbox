//! The Time Act Editor.

pub mod tae_data;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-tae/tae_data", tae_data::register);
}
