//! How bright a picture is made, and the light that spreads from what is bright in it: effects between the scene and the colours on the
//! screen. The exposure, the curves and the colour grading that end a picture are those of the
//! [`ScenePipeline`](crate::scene_pipeline::ScenePipeline) itself.
//!
//! - [`AutoExposure`] measures the light, and moves the exposure towards it over some frames.
//! - [`Bloom`] adds the light around what is bright, and again around what surfaces give off themselves (the glow).
//! - [`SurfaceView`] shows what the shaders have written of the surfaces, in place of the picture.

mod auto_exposure;
mod bloom;
#[cfg(test)]
mod parity_tests;
mod surface_view;

use crate::gpu_core::ShaderFile;
use crate::post_screenspace::{AmbientOcclusion, LightShafts, ScreenReflections, TemporalSmoothing};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{PipelineError, ScenePipeline};

pub use auto_exposure::{AutoExposure, ExposureState, ExposureWatch};
pub use bloom::Bloom;
pub use surface_view::SurfaceView;

/// The shader files of this package, for [`SceneResources::new`]
pub const SHADERS: &[ShaderFile] = &[
    ("AutoExposure.wgsl", include_str!("shaders/AutoExposure.wgsl")),
    ("Bloom.wgsl", include_str!("shaders/Bloom.wgsl")),
    ("SurfaceView.wgsl", include_str!("shaders/SurfaceView.wgsl")),
];

/// Adds the effects of a viewport, in the order of the game: those that change the light of the scene, then what measures it, and then
/// those that go by the exposure. What replaces the picture is last.
pub fn add_effects(resources: &SceneResources, pipeline: &mut ScenePipeline) -> Result<ExposureWatch, PipelineError> {
    let exposure = AutoExposure::new(resources)?;
    let watch = exposure.watch();
    pipeline.add_effect(Box::new(AmbientOcclusion::new(resources)?));
    pipeline.add_effect(Box::new(ScreenReflections::new(resources)?));
    pipeline.add_effect(Box::new(TemporalSmoothing::new(resources)?));
    pipeline.add_effect(Box::new(exposure));
    pipeline.add_effect(Box::new(LightShafts::new(resources)?));
    pipeline.add_effect(Box::new(Bloom::new(resources)?));
    pipeline.add_effect(Box::new(Bloom::of_glow(resources)?));
    pipeline.add_effect(Box::new(SurfaceView::new(resources)?));
    Ok(watch)
}
