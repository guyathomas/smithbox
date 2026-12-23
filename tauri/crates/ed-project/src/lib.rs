//! The Project Editor.

pub mod project_ui;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-project/project_ui", project_ui::register);
}
