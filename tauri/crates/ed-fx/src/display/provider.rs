//! Keep the FX implementation behind a service for editors whose data the
//! effect reference search already depends on (Time Act and projectiles).
use std::sync::Arc;

use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::Vector3;
use sb_render::{editor::Assets, fx::effects, scene_pipeline::SceneLight, viewport_host::Stage};

use super::{Cue, Library, Player, Settings, Stats};
use crate::core::FxBank;

pub(crate) struct Provider;

impl effects::Provider for Provider {
    fn available(&self, p: &Project) -> bool {
        p.parts.get::<FxBank>().is_ok()
    }

    fn load(&self, cx: &TaskContext, stage: &Stage, assets: &Assets, ids: &[i32]) -> Result<Arc<dyn effects::Library>> {
        Ok(Library::load(cx, stage, assets, ids)?)
    }
}

impl effects::Library for Library {
    fn is_current(&self, project: &Project, stage: &Stage) -> bool {
        Arc::ptr_eq(&self.card, &stage.card) && self.is_current(project)
    }
    fn contains(&self, id: i32) -> bool {
        self.effect(id).is_some()
    }
    fn missing(&self) -> &[String] {
        self.missing()
    }
    fn player(self: Arc<Self>, stage: &Stage) -> Result<Box<dyn effects::Player>> {
        if !Arc::ptr_eq(&self.card, &stage.card) {
            return Err(AppError::conflict("The graphics device changed."));
        }
        Ok(Box::new(Bound { library: self, player: Player::new(stage) }))
    }
}

struct Bound {
    library: Arc<Library>,
    player: Player,
}

impl effects::Player for Bound {
    fn configure(&mut self, settings: Option<Settings>, max_linger: f32) {
        self.player.settings = settings;
        self.player.max_linger = max_linger.max(0.);
    }
    fn frame(&mut self, cues: &[Cue], time: f32, eye: Vector3, forward: Vector3) -> Result<Stats> {
        self.player.frame(&self.library, cues, time, eye, forward)
    }
    fn lights(&self) -> &[SceneLight] {
        self.player.lights()
    }
    fn clear(&mut self) {
        self.player.clear();
    }
}
