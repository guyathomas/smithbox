//! Settings, themes, shortcuts, localization and the app data folder.

pub mod settings;

pub use settings::*;

pub fn register(r: &mut sb_contract::Registry) {
    r.module("sb-settings/settings", settings::register);
}
