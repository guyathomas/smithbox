//! Shared effect playback for the FX editor and other animation timelines.
pub mod ambient;
mod billboards;
mod cues;
mod library;
mod models;
mod provider;
mod resources;

use sb_contract::{AppError, Result};
use sb_fxmodel::fx_model::ItemId;
use sb_fxmodel::fx_runtime::{FxAppearance, FxEffectDef, FxEffectInstance, FxHost, FxLightInstance};
use sb_io::Vector3;
use sb_render::gpu_core::OutOfMemory;
use sb_render::scene_pipeline::{LightKind, SceneLight, MAX_LIGHTS};
use sb_render::viewport_host::Stage;
use std::sync::Arc;

pub use library::Library;
pub(crate) use provider::Provider;
pub use sb_render::fx::effects::{Cue, Settings, Stats};

fn failed(e: OutOfMemory) -> AppError {
    AppError::refused(e.to_string())
}

#[derive(Default)]
pub(crate) struct Display {
    billboards: billboards::Billboards,
    models: models::Models,
    lights: Vec<SceneLight>,
    library: Option<Arc<Library>>,
}

struct View<'a> {
    host: &'a dyn FxHost,
    files: &'a resources::Resources,
    stage: &'a Stage,
    eye: Vector3,
    forward: Vector3,
}

pub(crate) struct Picture<'a> {
    pub host: &'a dyn FxHost,
    pub stage: &'a Stage,
    pub library: &'a Arc<Library>,
    pub settings: Settings,
    pub eye: Vector3,
    pub forward: Vector3,
}

impl Display {
    pub fn lights(&self) -> &[SceneLight] {
        &self.lights
    }

    pub fn draw<'a>(
        &mut self,
        picture: Picture,
        instances: impl IntoIterator<Item = &'a FxEffectInstance>,
        hidden: &dyn Fn(&FxEffectDef, ItemId) -> bool,
        stats: &mut Stats,
    ) -> Result<()> {
        let Picture { stage, library, settings, eye, forward, host } = picture;
        if !Arc::ptr_eq(&stage.card, &library.card) {
            return Err(AppError::conflict("The graphics device changed."));
        }
        if !self.library.as_ref().is_some_and(|known| Arc::ptr_eq(known, library)) {
            *self = Self { library: Some(library.clone()), ..Self::default() };
        }
        self.lights.clear();
        let view = View { host, files: &library.files, stage, eye, forward };
        let mut quads = billboards::Frame::new(&settings, view.files, eye, host);
        self.models.start();
        let mut active = false;
        for instance in instances {
            active = true;
            for node in instance.visible_nodes(hidden) {
                quads.gpu(node, stats);
                let Some(config) = node.config() else { continue };
                for p in node.particle_outputs() {
                    for look in &config.appearances {
                        match &look.content {
                            FxAppearance::Light(d) if settings.lights => {
                                if let Some(source) = d.evaluate(&p, host) {
                                    self.lights.push(light(source, settings.light_brightness));
                                }
                            }
                            FxAppearance::Model(_) if settings.models => self.models.add(&view, look, &p, stats)?,
                            _ => quads.add(&p, look, stats),
                        }
                    }
                }
            }
        }
        if !active {
            *self = Default::default();
            return Ok(());
        }
        self.billboards.update(stage, quads, stats)?;
        if settings.models {
            self.models.finish(settings.brightness)?;
        } else {
            self.models = Default::default();
        }
        stats.lights = self.lights.len();
        prioritize(&mut self.lights);
        stats.drawn_lights = self.lights.len();
        Ok(())
    }
}

fn light(source: FxLightInstance, brightness: f32) -> SceneLight {
    let mut light = SceneLight {
        position: source.position,
        color: source.color,
        range: source.range,
        intensity: source.intensity * brightness,
        fade_across_range: true,
        ..Default::default()
    };
    if let Some(spot) = source.spot {
        light.kind = LightKind::Spot;
        light.direction = spot.direction;
        light.outer_cone_angle = spot.degrees;
        light.inner_cone_angle = (spot.degrees * 0.8).max(spot.degrees - 10.);
    }
    light
}

fn prioritize(lights: &mut Vec<SceneLight>) {
    // Leave one slot for a camera light.
    if lights.len() >= MAX_LIGHTS {
        let power = |l: &SceneLight| l.intensity * l.range;
        lights.sort_by(|a, b| power(b).total_cmp(&power(a)));
        lights.truncate(MAX_LIGHTS - 1);
    }
}

/// One per viewport. Set cues by passing the complete list on each update.
/// Removing an item drops its simulation immediately. A cue with an end
/// terminates there, then continues to draw its surviving particles.
pub struct Player {
    stage: Stage,
    display: Display,
    timeline: cues::Timeline,
    pub max_linger: f32,
    pub settings: Option<Settings>,
}

impl Player {
    pub fn new(stage: &Stage) -> Self {
        Self {
            stage: stage.clone(),
            display: Display::default(),
            timeline: cues::Timeline::default(),
            max_linger: 20.,
            settings: None,
        }
    }

    pub fn clear(&mut self) {
        self.timeline.clear();
        self.display = Display::default();
    }

    pub fn lights(&self) -> &[SceneLight] {
        self.display.lights()
    }

    pub fn frame(
        &mut self,
        library: &Arc<Library>,
        cues: &[Cue],
        time: f32,
        eye: Vector3,
        forward: Vector3,
    ) -> Result<Stats> {
        if !time.is_finite() {
            return Err(AppError::invalid("Invalid effect time."));
        }
        let mut stats = Stats::default();
        self.timeline.update(&library.effects, cues, time, eye, self.max_linger, &mut stats);
        let settings = self
            .settings
            .unwrap_or_else(|| Settings::from(&self.stage.host.shared.get::<sb_settings::Settings>().fx_editor));
        let picture = Picture { host: &(), stage: &self.stage, library, settings, eye, forward };
        self.display.draw(picture, self.timeline.instances(), &|_, _| false, &mut stats)?;
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_fxmodel::fx_runtime::FxSpotCone;

    #[test]
    fn stronger_effects_use_the_light_budget_and_keep_camera_space() {
        let mut lights: Vec<_> = (0..MAX_LIGHTS + 5)
            .map(|i| {
                light(
                    FxLightInstance {
                        position: Vector3::ZERO,
                        color: Vector3::ONE,
                        range: i as f32,
                        intensity: 2.,
                        spot: Some(FxSpotCone { direction: Vector3::UNIT_X, degrees: 70. }),
                    },
                    1.5,
                )
            })
            .collect();
        prioritize(&mut lights);
        assert_eq!(lights.len(), MAX_LIGHTS - 1);
        assert_eq!(lights[0].range, (MAX_LIGHTS + 4) as f32);
        assert_eq!(lights[0].intensity, 3.);
        assert_eq!(lights[0].inner_cone_angle, 60.);
    }
}
