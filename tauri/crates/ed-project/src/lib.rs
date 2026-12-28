//! The Project Editor and the Settings Editor.

pub mod metadata_ui;
pub mod preferences_ui;
pub mod project_ui;
pub mod release;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-project/metadata_ui", metadata_ui::register);
    r.module("ed-project/preferences_ui", preferences_ui::register);
    r.module("ed-project/project_ui", project_ui::register);
    r.module("ed-project/release", release::register);
}
