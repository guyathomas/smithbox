//! The Map Editor.

pub mod actions;
pub mod break_data;
pub mod check_search;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;
#[cfg(test)]
extern crate self as ed_map;
pub mod companion;
pub mod data;
pub mod entities;
pub mod generators;
pub mod havok_banks;
pub mod lighting;
pub mod page;
pub mod param_links;
pub mod placement_rules;
pub mod properties;
pub mod scene;
pub mod session;
pub mod visibility;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-map/session", session::register);
    r.module("ed-map/scene", scene::register);
    r.module("ed-map/rendering", scene::rendering::tool::register);
    r.module("ed-map/entities", entities::register);
    r.module("ed-map/actions", actions::register);
    r.module("ed-map/placement-rules", placement_rules::register);
    r.module("ed-map/check-search", check_search::register);
    r.module("ed-map/generators", generators::register);
    r.module("ed-map/havok-banks", havok_banks::register);
    r.module("ed-map/companion", companion::register);
    r.module("ed-map/break-data", break_data::register);
    r.module("ed-map/page", page::register);
    r.module("ed-map/properties", properties::register);
    r.module("ed-map/data", data::register);
    r.module("ed-map/param-links", param_links::register);
}
