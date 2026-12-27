//! The tools of the Map Editor.

pub mod list_files;
pub mod query;
pub mod selection;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-maptools/list_files", list_files::register);
    r.module("ed-maptools/query", query::register);
    r.module("ed-maptools/selection", selection::register);
}
