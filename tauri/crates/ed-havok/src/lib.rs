//! The Havok Editor and the Behavior Editor.

pub mod bank;
pub mod behavior_core;
mod behavior_editor;
pub mod behavior_ops;
pub mod behavior_tools;
pub mod behavior_ui;
pub mod bhv_backend;
pub mod bhv_ui;
pub mod collision_material;
pub mod doc_model;
pub mod editor_ui;
pub mod properties_ui;
pub mod scripts;
pub mod viewport;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-havok/bank", bank::register);
    r.module("ed-havok/behavior_editor", behavior_editor::register);
    r.module("ed-havok/behavior_core", behavior_core::register);
    r.module("ed-havok/behavior_ops", behavior_ops::register);
    r.module("ed-havok/merge", behavior_ops::merge::register);
    r.module("ed-havok/behavior_tools", behavior_tools::register);
    r.module("ed-havok/behavior_ui", behavior_ui::register);
    r.module("ed-havok/bhv_backend", bhv_backend::register);
    r.module("ed-havok/bhv_ui", bhv_ui::register);
    r.module("ed-havok/collision-material", collision_material::register);
    r.module("ed-havok/doc_model", doc_model::register);
    r.module("ed-havok/editor_ui", editor_ui::register);
    r.module("ed-havok/properties_ui", properties_ui::register);
    r.module("ed-havok/scripts", scripts::register);
    r.module("ed-havok/viewport", viewport::register);
}
