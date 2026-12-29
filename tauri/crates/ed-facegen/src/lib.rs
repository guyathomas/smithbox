//! The FaceGen Editor.

use sb_contract::Registry;

pub mod facegen_core;
pub mod ui;
pub mod viewport;

pub fn register(r: &mut Registry) {
    r.module("ed-facegen/facegen_core", facegen_core::register);
    r.module("ed-facegen/ui", ui::register);
    r.module("ed-facegen/viewport", viewport::register);
}
