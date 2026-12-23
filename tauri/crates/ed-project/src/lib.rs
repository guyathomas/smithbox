//! The Project Editor and the Settings Editor.

pub mod preferences_ui;
pub mod project_ui;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-project/preferences_ui", preferences_ui::register);
    r.module("ed-project/project_ui", project_ui::register);
}
