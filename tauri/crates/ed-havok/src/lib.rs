//! The Havok Editor and the Behavior Editor.

pub mod bhv_backend;
pub mod doc_model;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-havok/bhv_backend", bhv_backend::register);
    r.module("ed-havok/doc_model", doc_model::register);
}
