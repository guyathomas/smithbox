//! The tools of the Map Editor.

pub mod asset_transfer;
pub mod collision_world;
pub mod list_files;
pub mod obj_export;
pub mod query;
pub mod selection;
pub mod world_map;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-maptools/asset_transfer", asset_transfer::register);
    r.module("ed-maptools/list_files", list_files::register);
    r.module("ed-maptools/obj_export", obj_export::register);
    r.module("ed-maptools/query", query::register);
    r.module("ed-maptools/selection", selection::register);
    r.module("ed-maptools/world_map", world_map::register);
}
