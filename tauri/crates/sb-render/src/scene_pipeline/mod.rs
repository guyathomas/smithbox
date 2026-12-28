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
//! 6. The colours on the screen are made of the light, and the edges smoothed.
//! 7. The overlay is drawn over that, with a depth of its own.
//!
//! [`ScenePipeline::pick`] finds what is under the cursor, with one more drawing around it.
//!
//! Shaders include `SceneParams.wgsl`, `SceneLighting.wgsl` and `SceneTextures.wgsl` for group 0. The other groups are those
//! of [`scene_core`](crate::scene_core).

mod again;
mod chain;
mod color_luts;
mod finish;
mod frame;
mod full_screen;
mod fxaa;
mod light;
mod lighting_profile;
mod lighting_set;
mod look;
mod map_lighting;
mod mode;
mod params;
#[cfg(test)]
mod parity_tests;
mod passes;
mod picking;
mod pipeline;
mod post_effects;
mod profile;
mod record;
mod target;
mod tone_map;
mod view_group;

use crate::gpu_core::ShaderFile;

pub use again::Again;
pub use chain::POST_FORMAT;
pub use color_luts::{ColorLuts, MapLuts};
#[cfg(test)]
pub(crate) use finish::Finish;
pub use frame::{Frame, FrameInput, LightTables, LightVolumes, NavVolumeSlice, ShadowRequest, Sun, TableRange};
pub(crate) use full_screen::{bind, smooth_sampler, FullScreenPass, Slot, StepParams};
pub use light::{LightKind, SceneLight};
pub use lighting_profile::{ExposureModel, LightingProfile, LutFiles};
pub use lighting_set::{CubeTextures, DirectionalLightRecord, LightingSet};
pub use look::FrameLook;
pub use map_lighting::{
    angle_to_direction, DirectionalLight, EnvLighting, MapLighting, ShadowSettings, ToneCorrection,
};
pub use mode::{Features, RenderMode};
pub use params::{LightRecord, SceneParams, MAX_LIGHTS};
pub use passes::{Addition, Found, PostDraw, PostKind, PostPass, SceneDraw, ScenePass};
pub use picking::{picking_targets, PickFrom, Picked, PICKING_FORMAT, PICKING_REACH};
pub use pipeline::{FrameTimes, PipelineError, ScenePipeline};
pub use post_effects::*;
pub use profile::{RenderFamily, RenderProfile};
pub(crate) use record::record;
pub use record::Record;
pub(crate) use target::{depth_attachment, texture as create_texture, texture_with_levels};
pub use target::{
    depth_state, overlay_targets, scene_targets, SceneTarget, DEPTH_FORMAT, LINEAR_OUTPUT, SCENE_FORMATS,
};
#[cfg(test)]
pub(crate) use tone_map::ToneMapParams;
pub(crate) use view_group::buffer as create_buffer;
pub use view_group::{LightingBuffer, ViewGroup, ViewLayout, ViewTextures};

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new)
pub const SHADERS: &[ShaderFile] = &[
    ("SceneParams.wgsl", include_str!("shaders/SceneParams.wgsl")),
    ("ScreenSpace.wgsl", include_str!("shaders/ScreenSpace.wgsl")),
    ("SceneLighting.wgsl", include_str!("shaders/SceneLighting.wgsl")),
    ("SceneTextures.wgsl", include_str!("shaders/SceneTextures.wgsl")),
    ("ExposureState.wgsl", include_str!("shaders/ExposureState.wgsl")),
    ("ToneMap.wgsl", include_str!("shaders/ToneMap.wgsl")),
    ("Fxaa.wgsl", include_str!("shaders/Fxaa.wgsl")),
];
