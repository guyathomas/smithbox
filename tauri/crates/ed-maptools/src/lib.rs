//! The tools of the Map Editor.

pub mod query;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-maptools/query", query::register);
}
