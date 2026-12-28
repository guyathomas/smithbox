//! The Param Editor.

pub mod ac_assembly;
pub mod assets;
pub mod bank;
pub mod categories;
pub mod data_transfer;
pub mod delta_patcher;
pub mod edit_core;
pub mod finders_compare;
pub mod mass_edit_engine;
pub mod merge;
pub mod pin_groups;
pub mod references;
pub mod reloader;
pub mod search_engine;
pub mod ui_fields;
pub mod ui_mass_edit;
pub mod ui_shell_lists;
pub mod ui_tables;
pub mod upgrader;
pub mod weapon_generator;
mod workflow_file;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-param/ac_assembly", ac_assembly::register);
    r.module("ed-param/assets", assets::register);
    r.module("ed-param/bank", bank::register);
    r.module("ed-param/categories", categories::register);
    r.module("ed-param/data_transfer", data_transfer::register);
    r.module("ed-param/delta_patcher", delta_patcher::register);
    r.module("ed-param/edit_core", edit_core::register);
    r.module("ed-param/finders_compare", finders_compare::register);
    r.module("ed-param/mass_edit_engine", mass_edit_engine::register);
    r.module("ed-param/merge", merge::register);
    r.module("ed-param/pin_groups", pin_groups::register);
    r.module("ed-param/references", references::register);
    r.module("ed-param/reloader", reloader::register);
    r.module("ed-param/search_engine", search_engine::register);
    r.module("ed-param/ui_fields", ui_fields::register);
    r.module("ed-param/ui_mass_edit", ui_mass_edit::register);
    r.module("ed-param/ui_shell_lists", ui_shell_lists::register);
    r.module("ed-param/ui_tables", ui_tables::register);
    r.module("ed-param/upgrader", upgrader::register);
    r.module("ed-param/weapon_generator", weapon_generator::register);
}
