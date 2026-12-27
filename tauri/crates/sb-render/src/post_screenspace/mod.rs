//! Effects that go by what is on the screen: its depth, the surfaces that are seen, and the frames before.
//!
//! - [`AmbientOcclusion`] darkens the light from around in corners.
//! - [`ScreenReflections`] puts what is on the screen into glossy surfaces, in place of the environment.
//! - [`TemporalSmoothing`] mixes each frame into those before it, which smooths the edges.
//! - [`LightShafts`] smears the bright sky around the sun.
//!
//! [`post_tonemap::add_effects`](crate::post_tonemap::add_effects) adds them to a viewport.

mod light_shafts;
mod occlusion;
#[cfg(test)]
mod parity_tests;
mod reflections;
mod temporal;

use sb_io::Vector3;

use crate::gpu_core::ShaderFile;

pub use light_shafts::LightShafts;
pub use occlusion::AmbientOcclusion;
pub use reflections::ScreenReflections;
pub use temporal::TemporalSmoothing;

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new)
pub const SHADERS: &[ShaderFile] = &[
    ("AmbientOcclusion.wgsl", include_str!("shaders/AmbientOcclusion.wgsl")),
    ("ScreenReflections.wgsl", include_str!("shaders/ScreenReflections.wgsl")),
    ("TemporalSmoothing.wgsl", include_str!("shaders/TemporalSmoothing.wgsl")),
    ("LightShafts.wgsl", include_str!("shaders/LightShafts.wgsl")),
];

/// The height in pixels that the files give lengths on the screen for
const REFERENCE_HEIGHT: f32 = 1080.0;

fn half([width, height]: [u32; 2]) -> [u32; 2] {
    [(width / 2).max(1), (height / 2).max(1)]
}

fn floats(size: [u32; 2]) -> [f32; 2] {
    size.map(|length| length as f32)
}

fn three(Vector3 { x, y, z }: Vector3) -> [f32; 3] {
    [x, y, z]
}
