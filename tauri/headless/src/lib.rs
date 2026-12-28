//! Every command of the program without a window. The library puts the registry together, for `app` too; the program
//! serves it over HTTP to a browser.

pub mod demo;
pub mod platform;
pub mod server;

use std::sync::Arc;

pub use ed_model::snapshots::capture as capture_models;
use sb_contract::{Host, Registry, Shared};

/// Registers all crates. A new one gets a line here.
pub fn register(r: &mut Registry) {
    sb_contract::register(r);
    r.module("sb-release/updater", sb_release::updater::register);
    sb_settings::register(r);
    sb_project::register(r);
    sb_edit::register(r);
    sb_gameread::register(r);
    sb_core::register(r);
    sb_process::register(r);
    ed_material::register(r);
    ed_cutscene::register(r);
    ed_gparam::register(r);
    ed_text::register(r);
    ed_texture::register(r);
    ed_animation::register(r);
    sb_render::register(r);
    ed_map::register(r);
    ed_maptools::register(r);
    ed_emevd::register(r);
    ed_facegen::register(r);
    ed_fx::register(r);
    ed_model::register(r);
    ed_param::register(r);
    ed_project::register(r);
    ed_preview::register(r);
    ed_projectile::register(r);
    ed_esd::register(r);
    ed_files::register(r);
    ed_lua::register(r);
    ed_sound::register(r);
    ed_havok::register(r);
    ed_tae::register(r);
    ed_tools::register(r);
    sb_servers::register(r);
}

/// The whole program, before anything is loaded.
pub fn host(shared: Shared) -> Arc<Host> {
    let mut registry = Registry::default();
    register(&mut registry);
    Host::new(shared, registry)
}

/// Only the desktop shell has one page that replaces another. HTTP clients can reconnect independently.
pub fn release_desktop_viewports(host: &Host, through: sb_contract::TaskId) {
    for project in host.projects() {
        // A project closed in the meantime has already dropped its leases.
        let _ = host.edit_project(project, |project| {
            sb_render::editor::release_page(project, through, ed_map::scene::retire_viewport);
            Ok(())
        });
    }
}
