//! A playback's dependent assets, prepared once for the selection.
//! Replacing an actor invalidates all dummy anchors. Transport controls
//! instead keep the voices and change when their events next trigger.
use super::{
    effects::{self, Effects},
    magic::{Magic, Rows},
    prepare::Prepared,
    rumble::Rumble,
    sound::{self, Audio},
    Scene,
};
use crate::{
    playback::{anchors::Posed, floor::Floors, Clock},
    tae_data::{SimulationRole, TimeActDef},
};
use ed_projectile::projectile_sim::SimulationSettings;
use sb_contract::{DocId, Project, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_render::{scene_pipeline::SceneLight, viewport_host::Stage};
use sb_settings::Settings;
use sb_viewport::CameraView;
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, PartialEq)]
pub struct Key {
    pub effects: bool,
    pub available: bool,
    pub sounds: bool,
    pub rumble: bool,
    pub audio: Option<(DocId, DocId, Option<u32>)>,
    material: i32,
    magic: Option<SimulationSettings>,
}

impl Key {
    pub fn of(project: &Project, settings: &Settings, params: &mut Vec<(DocId, u64)>) -> Self {
        let opts = &settings.time_act_editor;
        let available = effects::available(project);
        let effects = available && opts.TimeActEditor_Display_Effects;
        let sounds = opts.TimeActEditor_Play_Event_Sounds;
        let audio = sound::stamp(project);
        let magic = if opts.TimeActEditor_Sim_Magic {
            Rows::of(project, opts.TimeActEditor_Cast_Magic_ID, opts.TimeActEditor_Cast_Magic_Charged).map(|rows| {
                params.extend(rows.versions());
                SimulationSettings::of(&settings.projectile_editor)
            })
        } else {
            None
        };
        params.extend(Floors::of(project).versions());
        Self {
            effects,
            available,
            sounds,
            rumble: opts.TimeActEditor_Sim_Rumble_Cam,
            audio,
            material: opts.TimeActEditor_Floor_Material,
            magic,
        }
    }
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MediaStatus {
    sounds: usize,
    missing_sounds: usize,
    rumbling: usize,
    cues: usize,
    running: usize,
    missing: usize,
    particles: usize,
    loading: bool,
    magic_cues: usize,
    magic_running: usize,
    magic_missing: usize,
    duration: f32,
    tracks: usize,
    damage: usize,
    warnings: u32,
}

#[derive(Default)]
pub struct Media {
    audio: Option<Audio>,
    effects: Option<Effects>,
    magic: Option<Magic>,
    rumble: Rumble,
    pub shake: Matrix4x4,
    pub pending: bool,
    eye: Option<(Vector3, Vector3)>,
}

impl Media {
    pub fn load(cx: &TaskContext, scene: &Scene, current: &mut Prepared, def: Option<&TimeActDef>) -> Result<Self> {
        let mut result = Self { shake: Matrix4x4::IDENTITY, ..Default::default() };
        let Some(take) = current.take.as_ref() else { return Ok(result) };
        let key = &current.key.media;
        if let Some(def) = def.filter(|_| key.sounds) {
            match Audio::load(cx, take, def) {
                Ok(audio) => result.audio = audio,
                Err(error) => current.warning = Some(error.message),
            }
            cx.check()?;
        }
        let project = scene.assets.resources.default_pool().project();
        if key.rumble {
            match Rumble::load(cx, project, take) {
                Ok(rumble) => result.rumble = rumble,
                Err(error) => current.warning = Some(error.message),
            }
            cx.check()?;
        }
        if current.subject.is_none() {
            return Ok(result);
        }
        let settings = cx.shared().get::<Settings>();
        let opts = &settings.time_act_editor;
        let (rows, floors) = cx.read(|p| {
            let rows = if key.magic.is_some()
                && take.events.0.iter().any(|e| e.simulation.role == SimulationRole::CastMagic)
            {
                Rows::of(p, opts.TimeActEditor_Cast_Magic_ID, opts.TimeActEditor_Cast_Magic_Charged)
            } else {
                None
            };
            Ok((rows, Floors::of(p)))
        })?;
        if let Some(def) = def.filter(|_| key.effects) {
            match Effects::load(cx, scene, current, def, &floors, rows.as_ref()) {
                Ok(fx) => result.effects = fx,
                Err(error) => current.warning = Some(error.message),
            }
            cx.check()?;
        }
        if let Some(rows) = rows {
            match Magic::new(rows, &settings) {
                Ok(magic) => result.magic = magic,
                Err(error) => current.warning = Some(error.message),
            }
        }
        Ok(result)
    }

    pub fn stop(&mut self) {
        if let Some(audio) = &mut self.audio {
            audio.stop()
        }
        self.rumble.stop();
        self.shake = Matrix4x4::IDENTITY;
    }

    pub fn current(&self, p: &Project, stage: &Stage) -> bool {
        self.effects.as_ref().is_none_or(|fx| fx.current(p, stage))
    }

    pub fn status(&self) -> MediaStatus {
        let stats = self.effects.as_ref().map(|s| s.stats).unwrap_or_default();
        let result = self.magic.as_ref().and_then(Magic::latest);
        MediaStatus {
            sounds: self.audio.as_ref().map_or(0, Audio::count),
            missing_sounds: self.audio.as_ref().map_or(0, |a| a.missing),
            rumbling: self.rumble.count(),
            cues: self.effects.as_ref().map_or(0, |fx| fx.count),
            missing: stats.missing,
            running: stats.active,
            particles: stats.particles,
            loading: self.pending,
            magic_cues: self.effects.as_ref().map_or(0, |fx| fx.magic_count),
            magic_running: self.effects.as_ref().map_or(0, |fx| fx.magic_stats.active),
            magic_missing: self.effects.as_ref().map_or(0, |fx| fx.magic_stats.missing),
            duration: result.map_or(0., |r| r.duration),
            tracks: result.map_or(0, |r| r.tracks.len()),
            damage: result.map_or(0, |r| r.damage.len()),
            warnings: result.map_or(0, |r| r.warnings.0),
        }
    }

    pub fn lights(&self, into: &mut Vec<SceneLight>) {
        if let Some(fx) = &self.effects {
            into.extend_from_slice(fx.player.lights());
            if let Some(magic) = &fx.magic {
                into.extend_from_slice(magic.lights())
            }
        }
    }

    pub fn needs_update(&self, view: &CameraView) -> bool {
        self.pending || self.effects.is_some() && self.eye != Some((view.position, view.forward))
    }

    pub fn draw(
        &mut self,
        current: &Prepared,
        clock: &Clock,
        pose: Option<&Posed<'_>>,
        stage: &Stage,
        view: &CameraView,
        elapsed: f32,
    ) -> Result<()> {
        let Some(take) = current.take.as_ref() else { return Ok(()) };
        let settings = stage.host.shared.get::<Settings>();
        let opts = &settings.time_act_editor;
        let states = opts.TimeActEditor_Sim_State_Info;
        if let Some(audio) = &mut self.audio {
            audio.update(
                take,
                clock,
                settings.sound_editor.SoundEditor_Volume,
                opts.TimeActEditor_Play_Event_Sounds,
                states,
            )
        }
        self.shake = self.rumble.update(take, clock, pose, states, view.position, elapsed);
        self.pending = self.rumble.count() > 0;
        let Some(pose) = pose else { return Ok(()) };
        self.eye = Some((view.position, view.forward));
        if let Some(magic) = &mut self.magic {
            self.pending |= magic.update(stage, current, clock, pose, states)?;
        }
        if let Some(fx) = &mut self.effects {
            fx.draw(current, pose, clock, self.magic.as_ref(), view, states)?
        }
        Ok(())
    }
}
