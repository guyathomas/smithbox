//! The 3D view. It draws into textures and knows nothing of windows, so it also runs where there is no screen.

pub mod animation;
pub mod basic_shaders;
pub mod collision;
pub mod debug_primitives;
pub mod flver_geometry;
pub mod flver_materials;
pub mod flver_model;
pub mod flver_shaders;
pub mod fog;
pub mod gizmos_grids;
pub mod gpu_core;
pub mod lighting;
pub mod mesh_proxies;
#[cfg(test)]
mod parity_pictures;
pub mod particles;
pub mod post_screenspace;
pub mod post_tonemap;
pub mod presenter;
pub mod previews;
pub mod resources;
pub mod scene_core;
pub mod scene_pipeline;
pub mod shadows_depth;
pub mod textures;
pub mod viewport_host;
pub mod viewport_ui;

use sb_contract::Registry;
/// For the crates that draw: they need the same version
pub use wgpu;

pub fn register(r: &mut Registry) {
    r.module("sb-render/presenter", presenter::register);
    r.module("sb-render/viewport_ui", viewport_ui::register);
}
