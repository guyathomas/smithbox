//! How a scene becomes a picture: the light and the settings of a frame, the order of the passes, and what they draw into.
//!
//! A viewport has a [`ScenePipeline`], which is given the [`RenderScene`](crate::scene_core::RenderScene) and a
//! [`FrameInput`] for each picture. It draws in this order:
//!
//! 1. The [passes](ScenePass) that others add prepare theirs, such as the shadows.
//! 2. What is opaque, into the [`SceneTarget`]: linear light, and what effects have to know of the surfaces.
//! 3. The depth is copied, and what is transparent is drawn, which can read the copy.
//! 4. If there are screen effects, the picture is copied for them.
//! 5. The [effects](PostPass) over the whole picture.
//! 6. The colours on the screen are made of the light.
//! 7. The overlay is drawn over that, with a depth of its own.
//!
//! [`ScenePipeline::pick`] finds what is under the cursor, with one more drawing around it.
//!
//! Shaders include `SceneParams.wgsl`, `SceneLighting.wgsl` and `SceneTextures.wgsl` for group 0. The other groups are those
//! of [`scene_core`](crate::scene_core).

mod chain;
mod depth;
mod fog;
mod frame;
mod light;
mod lighting_profile;
mod lighting_set;
mod look;
mod map_lighting;
mod mode;
mod params;
#[cfg(test)]
pub(crate) mod parity_pictures;
#[cfg(test)]
mod parity_tests;
mod passes;
mod picking;
mod pipeline;
mod post;
mod post_effects;
mod profile;
mod record;
mod target;
mod tone_map;
mod view_group;

use crate::gpu_core::ShaderFile;

pub use chain::POST_FORMAT;
pub use depth::{face_distance, IconOcclusion, SnapDepthRequest, MAX_ICON_POINTS, MAX_SNAP_GROUPS};
pub use frame::{
    DepthStatus, Frame, FrameInput, LightTables, LightVolumes, NavVolumeSlice, ShadowRequest, Sun, TableRange,
};
pub use light::{LightKind, SceneLight};
pub use lighting_profile::{ExposureModel, LightingProfile, LutFiles};
pub use lighting_set::{CubeTextures, DirectionalLightRecord, LightingSet};
pub use look::FrameLook;
pub use map_lighting::{
    angle_to_direction, DirectionalLight, EnvLighting, MapLighting, ShadowSettings, ToneCorrection,
};
pub use mode::{Features, RenderMode};
pub use params::{LightRecord, SceneParams, MAX_LIGHTS};
pub use passes::{Addition, PostDraw, PostKind, PostPass, SceneDraw, ScenePass};
pub use picking::{picking_targets, PickFrom, Picked, PICKING_FORMAT, PICKING_REACH};
pub use pipeline::{FrameTimes, PipelineError, ScenePipeline};
pub use post::grading::{ColorGradingLuts, GradingSlots};
pub use post::probe::ExposureReading;
pub(crate) use post::probe::Probe;
pub use post_effects::*;
pub use profile::{RenderFamily, RenderProfile};
pub(crate) use record::record;
pub use record::Record;
pub use target::{
    depth_state, overlay_targets, scene_targets, SceneTarget, DEPTH_FORMAT, LINEAR_OUTPUT, SCENE_FORMATS,
};
pub(crate) use view_group::buffer as create_buffer;
pub use view_group::{LightingBuffer, ViewGroup, ViewLayout, ViewTextures};

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new)
pub const SHADERS: &[ShaderFile] = &[
    ("SceneParams.wgsl", include_str!("shaders/SceneParams.wgsl")),
    ("SceneLighting.wgsl", include_str!("shaders/SceneLighting.wgsl")),
    ("SceneTextures.wgsl", include_str!("shaders/SceneTextures.wgsl")),
    ("ToneMap.wgsl", include_str!("shaders/ToneMap.wgsl")),
    ("SurfaceView.wgsl", include_str!("shaders/SurfaceView.wgsl")),
    ("AutoExposure.wgsl", include_str!("shaders/AutoExposure.wgsl")),
    ("Fxaa.wgsl", include_str!("shaders/Fxaa.wgsl")),
    ("Bloom.wgsl", include_str!("shaders/Bloom.wgsl")),
    ("SnapDepth.wgsl", include_str!("shaders/SnapDepth.wgsl")),
    ("IconOcclusion.wgsl", include_str!("shaders/IconOcclusion.wgsl")),
    ("ScreenGeometry.wgsl", include_str!("shaders/ScreenGeometry.wgsl")),
    ("Downsample.wgsl", include_str!("shaders/Downsample.wgsl")),
    ("Ssao.wgsl", include_str!("shaders/Ssao.wgsl")),
    ("Ssr.wgsl", include_str!("shaders/Ssr.wgsl")),
    ("Taa.wgsl", include_str!("shaders/Taa.wgsl")),
    ("LightShaft.wgsl", include_str!("shaders/LightShaft.wgsl")),
    ("MapSpot.wgsl", include_str!("shaders/MapSpot.wgsl")),
    ("FogParams.wgsl", include_str!("shaders/FogParams.wgsl")),
    ("FogBuild.wgsl", include_str!("shaders/FogBuild.wgsl")),
    ("VolumetricFog.wgsl", include_str!("shaders/VolumetricFog.wgsl")),
    ("DistanceFog.wgsl", include_str!("shaders/DistanceFog.wgsl")),
    ("FogVolume.wgsl", include_str!("shaders/FogVolume.wgsl")),
];
