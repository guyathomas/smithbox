use sb_io::Vector3;

use super::Frame;

/// How the last frame was lit, for the tool that sets it
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameLook {
    /// By the files of a map, not by the light of the settings
    pub is_lit_by_map: bool,
    /// What makes colours of the light, and what becomes white
    pub tone_map: (&'static str, f32),
    /// Where each part of the shadows ends, in metres from the camera. Empty without shadows.
    pub shadow_ends: Vec<f32>,
    pub fog: Option<&'static str>,
    /// The middle of the map of the rain, and how much was drawn into it
    pub rain: Option<(Vector3, usize)>,
    /// How many volumes light the scene, and what brings their light to that of the view
    pub volumes: (u32, f32),
    pub lights: u32,
}

impl FrameLook {
    /// Without what only a pass knows, see [`ScenePass::report`](super::ScenePass::report)
    pub(super) fn of(frame: &Frame, tone_map: (&'static str, f32)) -> Self {
        let (params, tables) = (&frame.params, &frame.input.tables);
        Self {
            is_lit_by_map: frame.lighting.is_some(),
            tone_map,
            shadow_ends: frame.depth.ends.iter().take(frame.depth.cascade_count as usize).copied().collect(),
            volumes: (params.irradiance_volume_count, tables.volumes.map_or(1.0, |volumes| volumes.auto_exposure)),
            lights: tables.lights.map_or(0, |lights| lights.count),
            ..Self::default()
        }
    }
}
