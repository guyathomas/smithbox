//! Particle playback for editors that need the project's current FX files.
//! The FX editor supplies this service. Scene owners keep a prepared library
//! for their drawing thread, with no project lock required during playback.
use std::sync::Arc;

use sb_contract::{Project, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_settings::FxEditorSettings;
use serde::Serialize;
use ts_rs::TS;

use crate::{editor::Assets, scene_pipeline::SceneLight, viewport_host::Stage};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub billboards: bool,
    pub gpu_particles: bool,
    pub screen_effects: bool,
    pub lens_flares: bool,
    pub models: bool,
    pub lights: bool,
    pub brightness: f32,
    pub light_brightness: f32,
}

impl From<&FxEditorSettings> for Settings {
    fn from(s: &FxEditorSettings) -> Self {
        Self {
            billboards: s.FxEditor_Viewport_Display_Billboards,
            gpu_particles: s.FxEditor_Viewport_Display_Gpu_Particles,
            screen_effects: s.FxEditor_Viewport_Display_Screen_Effects,
            lens_flares: s.FxEditor_Viewport_Display_Lens_Flares,
            models: s.FxEditor_Viewport_Display_Models,
            lights: s.FxEditor_Viewport_Display_Lights,
            brightness: s.FxEditor_Viewport_Billboard_Brightness,
            light_brightness: s.FxEditor_Viewport_Light_Brightness,
        }
    }
}

#[derive(Clone, Copy, Default, Serialize, TS, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub active: usize,
    pub missing: usize,
    pub particles: usize,
    pub billboards: usize,
    pub segments: usize,
    pub batches: usize,
    pub screen_effects: bool,
    pub models: usize,
    pub lights: usize,
    pub drawn_lights: usize,
}

/// Times are seconds on the host timeline, including the argument of world_at.
/// A zero seed uses the effect ID. Distinct seeds identify simultaneous cues.
pub struct Cue<'a> {
    pub id: i32,
    pub start: f32,
    pub end: Option<f32>,
    pub seed: u32,
    pub world_at: &'a dyn Fn(f32) -> Matrix4x4,
}

pub trait Provider: Send + Sync {
    /// False when this project has no loaded FX editor.
    fn available(&self, project: &Project) -> bool;
    /// Resolve transitive dependencies and acquire GPU resources on a worker.
    fn load(&self, cx: &TaskContext, stage: &Stage, assets: &Assets, ids: &[i32]) -> Result<Arc<dyn Library>>;
}

pub trait Library: Send + Sync {
    /// False after an edit, a document reload or a graphics device change.
    fn is_current(&self, project: &Project, stage: &Stage) -> bool;
    fn contains(&self, id: i32) -> bool;
    fn missing(&self) -> &[String];
    fn player(self: Arc<Self>, stage: &Stage) -> Result<Box<dyn Player>>;
}

pub trait Player: Send {
    fn configure(&mut self, settings: Option<Settings>, max_linger: f32);
    /// Supply the complete set of cues at each step, also when scrubbing backwards.
    fn frame(&mut self, cues: &[Cue], time: f32, eye: Vector3, forward: Vector3) -> Result<Stats>;
    fn lights(&self) -> &[SceneLight];
    fn clear(&mut self);
}
