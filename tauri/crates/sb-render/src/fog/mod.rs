//! The fog of a map. All of it is only in a perspective view, as it grows with the distance from the eye.
//!
//! - [`VolumetricFog`]: that of Sekiro and later. A compute shader fills a volume with it, which has the shadows of the sun and the light of
//!   lamps in it. It is laid over what is opaque, and transparent models find their own part of it.
//! - [`DistanceFog`]: the plain one of Demon's Souls and Bloodborne.
//! - [`FogBox`]: the boxes of fog that Elden Ring, Nightreign and Armored Core VI put into a map.
//!
//! The first two are [passes](crate::scene_pipeline::ScenePass) that do what the [`MapLighting`](crate::scene_pipeline::MapLighting) says.
//!
//! See `docs/formats/renderer-fog.md`.

mod boxes;
mod distance;
#[cfg(test)]
mod parity_tests;
mod volumetric;

use wgpu::{BindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipeline};

use crate::gpu_core::{Constants, RenderPipelineDesc, ShaderFile, ShaderKey};
use crate::scene_pipeline::{scene_targets, PipelineError, SceneDraw, ViewLayout};

pub use boxes::{FogBox, FogBoxLook, FogBoxSettings};
pub use distance::DistanceFog;
pub use volumetric::VolumetricFog;

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new). They need those of
/// [`scene_pipeline`](crate::scene_pipeline), [`lighting`](crate::lighting) and [`basic_shaders`](crate::basic_shaders).
pub const SHADERS: &[ShaderFile] = &[
    ("FogLight.wgsl", include_str!("shaders/FogLight.wgsl")),
    ("FogInFront.wgsl", include_str!("shaders/FogInFront.wgsl")),
    ("VolumetricFogBuild.wgsl", include_str!("shaders/VolumetricFogBuild.wgsl")),
    ("VolumetricFog.wgsl", include_str!("shaders/VolumetricFog.wgsl")),
    ("DistanceFog.wgsl", include_str!("shaders/DistanceFog.wgsl")),
    ("FogBox.wgsl", include_str!("shaders/FogBox.wgsl")),
];

/// The scene times what the fog lets through, and the light of the fog
const FOG_BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::SrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

/// Draws over all of the scene, with the view as group 0 and `own` as group 1
struct Overlay {
    name: &'static str,
    pipeline: RenderPipeline,
}

impl Overlay {
    fn new(
        resources: &crate::scene_core::SceneResources,
        view: &ViewLayout,
        shader: &'static str,
        own: &wgpu::BindGroupLayout,
    ) -> Result<Self, PipelineError> {
        let targets = scene_targets(Some(FOG_BLEND), false);
        let desc = RenderPipelineDesc {
            shader: ShaderKey::new(shader),
            vertex: "vs_full_screen",
            fragment: Some("fs_main"),
            constants: Constants::default(),
            layouts: vec![view.layout().clone(), own.clone()],
            vertices: None,
            primitive: Default::default(),
            depth: None,
            targets,
        };
        Ok(Self { name: shader, pipeline: resources.pipelines.render(&desc)? })
    }

    fn draw(&self, draw: &mut SceneDraw, own: &BindGroup) {
        let mut pass = draw.target.begin_without_depth(draw.encoder, self.name);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, draw.view, &[]);
        pass.set_bind_group(1, own, &[]);
        pass.draw(0..3, 0..1);
    }
}
