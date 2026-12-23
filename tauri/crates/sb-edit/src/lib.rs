//! Undo, unsaved marks and saving.

pub mod save_undo;

pub use save_undo::*;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-edit/save_undo", save_undo::register);
}
