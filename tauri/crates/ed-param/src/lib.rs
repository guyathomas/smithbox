//! The Param Editor.

pub mod assets;
pub mod bank;
pub mod data_transfer;
pub mod edit_core;
pub mod search_engine;
pub mod ui_fields;
pub mod ui_shell_lists;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-param/assets", assets::register);
    r.module("ed-param/bank", bank::register);
    r.module("ed-param/data_transfer", data_transfer::register);
    r.module("ed-param/edit_core", edit_core::register);
    r.module("ed-param/search_engine", search_engine::register);
    r.module("ed-param/ui_fields", ui_fields::register);
    r.module("ed-param/ui_shell_lists", ui_shell_lists::register);
}
