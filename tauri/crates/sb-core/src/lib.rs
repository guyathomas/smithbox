//! What all editors build on: the project list, tasks, logs, properties and filters.

pub mod app_host;
pub mod filter;
pub mod props;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-core/app_host", app_host::register);
    r.module("sb-core/props", props::register);
}
