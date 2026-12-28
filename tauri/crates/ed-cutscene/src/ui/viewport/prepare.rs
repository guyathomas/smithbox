//! Stage a cut beside the one currently drawn. Publish only after checking
//! the document references and the viewport lease a second time.
use super::{
    actors::{ActorState, Instance, Performer},
    audio::{Audio, Sources},
    effects::Effects,
    ground::{Ground, Standing},
    snapshot::{MapKey, Script, Snapshot},
    vertices, Scene,
};
use ed_map::scene::backdrop::{self, Backdrop};
use sb_contract::{AppError, Result, TaskContext};
use sb_render::resources::Use;
use sb_settings::Settings;
use sb_viewport::BoundingBox;
use std::sync::Arc;

pub(super) struct Map {
    pub key: MapKey,
    pub ground: Ground,
    pub backdrop: Backdrop,
}

impl Map {
    fn load(cx: &TaskContext, scene: &Scene, key: &MapKey, reload: bool) -> Result<Self> {
        let file = backdrop::read(cx, &key.name)?;
        let mut options = key.options;
        options.reload = reload;
        let backdrop = backdrop::load(cx, &scene.assets, &scene.stage, &key.name, &file, options)?;
        let project = scene.assets.resources.default_pool().project();
        let ground = Ground::read(cx, project, &key.name, &file, &backdrop)?;
        Ok(Self { key: key.clone(), ground, backdrop })
    }
    pub fn apply(&self, script: &Script, settings: &Settings, chosen: Option<&str>) -> Standing {
        let start = super::cameras::active(&script.cameras, 0.)
            .filter(|c| c.has_track())
            .map(|camera| camera.world(&script.placements, 0., settings).translation());
        self.ground.apply(
            &self.key.name,
            &self.backdrop,
            &script.roles,
            start,
            settings.cutscene_editor.CutsceneEditor_Map_Use_Draw_Groups,
            chosen,
        )
    }
}

#[derive(Default)]
pub(super) struct Reuse {
    map: Option<Arc<Map>>,
    actors: Vec<Instance>,
    audio: Option<Arc<Sources>>,
}
pub(super) struct Current {
    pub script: Script,
    pub path: super::overlay::Path,
    pub actors: Vec<Option<Performer>>,
    pub states: Vec<ActorState>,
    pub map: Option<Arc<Map>>,
    pub audio: Option<Audio>,
    pub effects: Option<Effects>,
    _textures: Vec<Use>,
}

fn fault(cx: &TaskContext, error: AppError, script: &mut Script) -> Result<()> {
    cx.check()?;
    script.problems.push(error.message);
    Ok(())
}

impl Current {
    pub fn prepare(cx: &TaskContext, scene: &Scene, work: Snapshot, mut reuse: Reuse, reload: bool) -> Result<Self> {
        let Snapshot { mut script, costumes, textures, sounds, effects } = work;
        let _loading = scene.stage.changes.start_load();
        let pool = scene.assets.resources.default_pool();
        let textures = vertices::load(pool, &script.key.file, &textures);
        let mut actors = Vec::new();
        let mut states = Vec::new();
        for (role, costume) in script.roles.iter().zip(costumes) {
            cx.check()?;
            if !scene.stage.viewport.is_open() {
                return Err(AppError::cancelled());
            }
            let (actor, state) = Performer::load(cx, &scene.assets, &scene.stage, role, costume, &mut reuse.actors)?;
            actors.push(actor);
            states.push(state);
        }
        let map = if let Some(key) = &script.key.map {
            if let Some(map) = reuse.map.filter(|m| m.key == *key) {
                Some(map)
            } else {
                match Map::load(cx, scene, key, reload) {
                    Ok(map) => Some(Arc::new(map)),
                    Err(error) => {
                        fault(cx, error, &mut script)?;
                        None
                    }
                }
            }
        } else {
            None
        };
        cx.check()?;
        let lines = if script.key.voices { script.key.captions.clone() } else { vec![] };
        let audio = match Audio::load(cx, sounds, lines, reuse.audio) {
            Ok(audio) => audio,
            Err(error) => {
                fault(cx, error, &mut script)?;
                None
            }
        };
        let effects = match Effects::load(cx, &scene.assets, &scene.stage, effects, script.fps) {
            Ok(effects) => effects,
            Err(error) => {
                fault(cx, error, &mut script)?;
                None
            }
        };
        let path = super::overlay::Path::of(cx, &scene.stage, &script)?;
        Ok(Self { script, path, actors, states, map, audio, effects, _textures: textures })
    }
    pub fn reuse(&self) -> Reuse {
        Reuse {
            map: self.map.clone(),
            audio: self.audio.as_ref().map(|a| a.sources.clone()),
            actors: self.actors.iter().flatten().map(|a| a.model.clone()).collect(),
        }
    }
    pub fn bounds(&self, frame: f32) -> Option<BoundingBox> {
        self.actors
            .iter()
            .zip(&self.script.roles)
            .filter_map(|(a, r)| a.as_ref().filter(|_| r.visible.at(frame))?.bounds(r, &self.script.placements, frame))
            .reduce(BoundingBox::combine)
            .or_else(|| self.map.as_ref()?.backdrop.bounds())
    }
    pub fn bind(&mut self) {
        for actor in self.actors.iter_mut().flatten() {
            actor.bind();
        }
    }
    pub fn unbind(&mut self) {
        for actor in self.actors.iter_mut().flatten() {
            actor.detach();
        }
        if let Some(map) = &self.map {
            map.backdrop.show(false)
        }
        if let Some(audio) = &mut self.audio {
            audio.stop()
        }
    }
}
