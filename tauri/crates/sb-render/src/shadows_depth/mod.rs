//! Maps of the depth that are drawn from elsewhere than the camera: from the sun for its shadows, from above for what the rain
//! reaches, and along any direction for how far things are from the surface that they are put on. Also which points of a view are
//! hidden by the scene.
//!
//! All of them are [passes](crate::scene_pipeline::ScenePass) of a viewport. [`SunShadows`] and [`RainMap`] do their work by what the
//! [`Frame`](crate::scene_pipeline::Frame) says. [`SnapDepth`] and [`PointDepth`] come with a [`Probe`], through which another thread
//! asks for something and gets its answer once the card has it.
//!
//! In every map 1 is the nearest and 0 the farthest, or that there is nothing.

mod cascades;
#[cfg(test)]
mod parity_tests;
mod points;
mod probe;
mod rain;
mod shadows;
mod snap;
mod straight_view;

use crate::gpu_core::ShaderFile;

pub use points::{PointDepth, PointProbe, ScreenPoint};
pub use probe::Probe;
pub use rain::RainMap;
pub use shadows::SunShadows;
pub use snap::{reach, SnapDepth, SnapProbe, SnapRequest};

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new)
pub const SHADERS: &[ShaderFile] = &[
    ("SnapDepth.wgsl", include_str!("shaders/SnapDepth.wgsl")),
    ("PointDepth.wgsl", include_str!("shaders/PointDepth.wgsl")),
];
