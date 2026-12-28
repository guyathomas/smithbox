//! Map tools operate on the same maps and use the same histories as the editor.
pub mod asset_transfer;
pub mod browsers;
pub mod capture;
pub mod collision;
pub mod collision_world;
pub mod creation;
pub mod display;
pub mod extraction;
pub mod first_person;
pub mod forbidden;
pub mod ledges;
pub mod light_shell;
pub mod lists;
pub mod live_preview;
pub mod nav;
pub mod obj_export;
pub mod overlays;
pub mod point_shape;
pub mod port;
pub mod prefab;
pub mod query;
pub mod selection;
pub mod transfer;
pub mod transform;
pub mod variant;
pub mod visibility;
pub mod world;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-maptools/asset_transfer", asset_transfer::register);
    r.module("ed-maptools/browsers", browsers::register);
    r.module("ed-maptools/collision", collision::register);
    r.module("ed-maptools/collision-world", collision_world::register);
    r.module("ed-maptools/creation", creation::register);
    r.module("ed-maptools/display", display::register);
    r.module("ed-maptools/first-person", first_person::register);
    r.module("ed-maptools/forbidden", forbidden::register);
    r.module("ed-maptools/ledges", ledges::register);
    r.module("ed-maptools/light-shell", light_shell::register);
    r.module("ed-maptools/lists", lists::register);
    r.module("ed-maptools/live-preview", live_preview::register);
    r.module("ed-maptools/nav", nav::register);
    r.module("ed-maptools/obj", extraction::register);
    r.module("ed-maptools/obj_export", obj_export::register);
    r.module("ed-maptools/overlays", overlays::register);
    r.module("ed-maptools/point-shape", point_shape::register);
    r.module("ed-maptools/port", port::register);
    r.module("ed-maptools/prefab", prefab::register);
    r.module("ed-maptools/query", query::register);
    r.module("ed-maptools/selection", selection::register);
    r.module("ed-maptools/transfer", transfer::register);
    r.module("ed-maptools/transform", transform::register);
    r.module("ed-maptools/variant", variant::register);
    r.module("ed-maptools/visibility", visibility::register);
    r.module("ed-maptools/world", world::register);
}
