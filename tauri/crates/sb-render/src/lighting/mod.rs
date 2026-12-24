//! The light of a map: tables of its lights, light volumes and lightmaps among the materials, and the clusters of a view, which say
//! which lights and volumes may reach a pixel.
//!
//! The tables are for all viewports. Who reads the map fills them, and gives their places in
//! [`FrameInput::tables`](crate::scene_pipeline::FrameInput). [`LightClusters`] is a [pass](crate::scene_pipeline::ScenePass) of
//! each viewport. Shaders include `SceneLights.wgsl`.
//!
//! How a map is lit at a time of day is in [`scene_pipeline`](crate::scene_pipeline::MapLighting).

mod clusters;
mod lightmaps;
#[cfg(test)]
mod parity_tests;
mod tables;

use crate::gpu_core::ShaderFile;

pub use clusters::LightClusters;
pub use lightmaps::{LightmapBinding, LightmapEntry, LightmapGlobals, LightmapRecord, LightmapTable};
pub use tables::{LightVolumeRecord, LightVolumeTable, MapLight, MapLightRecord, MapLightTable};

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new). They need those of
/// [`scene_pipeline`](crate::scene_pipeline::SHADERS).
pub const SHADERS: &[ShaderFile] = &[
    ("LightClusters.wgsl", include_str!("shaders/LightClusters.wgsl")),
    ("LightClusterBuild.wgsl", include_str!("shaders/LightClusterBuild.wgsl")),
    ("SceneLights.wgsl", include_str!("shaders/SceneLights.wgsl")),
];
