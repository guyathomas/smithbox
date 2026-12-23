//! Settings, themes, shortcuts, localization and the app data folder.

pub mod settings;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-settings/settings", settings::register);
}
