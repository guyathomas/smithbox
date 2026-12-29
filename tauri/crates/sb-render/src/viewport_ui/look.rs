use sb_contract::{App, Registry, Result};
use serde::Serialize;
use ts_rs::TS;

use super::find;
use crate::presenter::ViewportId;
use crate::scene_pipeline::FrameLook;

pub(super) fn register(r: &mut Registry) {
    r.app_query("viewport/look", look);
}

/// How the last picture was lit, for the tool that sets it (`ViewportRenderingTool`)
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewportLook {
    /// By the files of a map, not by the light of the settings
    pub is_lit_by_map: bool,
    /// What makes colours of the light
    pub tone_map: &'static str,
    /// The light that becomes white
    pub white_point: f32,
    /// Where each part of the shadows ends, in metres from the camera. Empty without shadows.
    pub shadow_ends: Vec<f32>,
    /// The names of the fog and of the effects over the picture, in the order they are drawn in
    pub effects: Vec<&'static str>,
    /// Of the auto exposure, `null` while it is off. What it measures comes a little after the picture.
    pub exposure: Option<MeasuredExposure>,
    pub rain: Option<RainArea>,
    /// How many volumes light the scene
    pub volumes: u32,
    /// What brings the light of the volumes to that of the view, without the exposure of a map
    pub volume_exposure: f32,
    /// How many lights of maps are near the camera
    pub lights: u32,
}

/// In stops: 1 is twice the light
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MeasuredExposure {
    /// The mean of the light in the units of the game, as a power of 2
    pub mean: f32,
    pub now: f32,
    pub target: f32,
}

/// Where the rain is stopped by what is above
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RainArea {
    pub x: f32,
    pub z: f32,
    /// How many things can stop it
    pub drawn: u32,
}

fn look(app: &App, viewport: ViewportId) -> Result<ViewportLook> {
    let viewport = find(app, viewport)?;
    let drawn = viewport.drawn();
    let FrameLook { is_lit_by_map, tone_map: (tone_map, white_point), shadow_ends, fog, rain, volumes, lights } =
        drawn.look;
    Ok(ViewportLook {
        is_lit_by_map,
        tone_map,
        white_point,
        shadow_ends,
        effects: fog.into_iter().chain(drawn.effects).collect(),
        exposure: viewport.exposure().map(|state| MeasuredExposure {
            mean: state.mean_log,
            now: state.ev,
            target: state.target_ev,
        }),
        rain: rain.map(|(center, drawn)| RainArea {
            x: center.x,
            z: center.z,
            drawn: u32::try_from(drawn).unwrap_or(u32::MAX),
        }),
        volumes: volumes.0,
        volume_exposure: volumes.1,
        lights,
    })
}
