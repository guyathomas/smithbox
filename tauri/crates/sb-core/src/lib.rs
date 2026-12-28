//! What all editors build on: the project list, tasks, logs, properties, references and filters.

pub mod app_host;
pub mod filter;
pub mod game_files;
pub mod matching;
pub mod merge;
pub mod pattern;
pub mod props;
pub mod reference_helpers;
pub mod script_docs;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-core/app_host", app_host::register);
    r.module("sb-core/props", props::register);
    r.module("sb-core/reference_helpers", reference_helpers::register);
}
