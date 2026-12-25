//! The Model Editor.

pub mod check_diff;
pub mod model_core;
pub mod model_edits;
pub mod search_massedit;
pub mod transfer_export;
pub mod ui_lists;
pub mod ui_props;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-model/model_core", model_core::register);
    r.module("ed-model/model_edits", model_edits::register);
    r.module("ed-model/check_diff", check_diff::register);
    r.module("ed-model/search_massedit", search_massedit::register);
    r.module("ed-model/transfer_export", transfer_export::register);
    r.module("ed-model/ui_lists", ui_lists::register);
    r.module("ed-model/ui_props", ui_props::register);
}
