//! Per-view clock, game externals and forces. Seeking backwards starts from
//! the same seed and catches up with the same fixed-step simulation.
use sb_contract::{AppError, Result};
use sb_fxmodel::fx_runtime::{FxEffectDef, FxEffectInstance, FxHost, FxRuntimeContext};
use sb_io::{Matrix4x4, Vector3};
use sb_settings::FxEditorSettings;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::Arc, time::Instant};
use ts_rs::TS;

#[derive(Debug, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum FxControl {
    Playing { value: bool },
    Restart,
    Seek { time: f32 },
    Terminate,
    External { id: i32, value: Option<f32> },
    Frame { selected: bool },
}

pub(super) struct Playback {
    pub time: f32,
    pub playing: bool,
    pub values: Arc<BTreeMap<i32, f32>>,
    pub revision: u64,
    restart: bool,
    terminate: bool,
    last: Option<Instant>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            time: 0.,
            playing: true,
            values: Arc::new(BTreeMap::from([(0, 0.)])),
            revision: 0,
            restart: false,
            terminate: false,
            last: None,
        }
    }
}

pub(super) struct Tick {
    pub time: f32,
    pub playing: bool,
    pub values: Arc<BTreeMap<i32, f32>>,
    pub revision: u64,
    restart: bool,
    terminate: bool,
}

impl Playback {
    pub fn reset(&mut self) {
        self.time = 0.;
        self.last = None;
        self.restart = true;
        self.terminate = false;
        self.revision = self.revision.wrapping_add(1);
    }
    fn length(s: &FxEditorSettings) -> f32 {
        s.FxEditor_Playback_Length.clamp(0.1, 600.)
    }
    pub fn change(&mut self, action: FxControl, s: &FxEditorSettings) -> Result<()> {
        match action {
            FxControl::Playing { value } => {
                self.playing = value;
                self.last = None;
            }
            FxControl::Restart => {
                self.reset();
                self.playing = true;
            }
            FxControl::Seek { time } => {
                if !time.is_finite() {
                    return Err(AppError::invalid("Invalid playback time."));
                }
                self.time = time.clamp(0., Self::length(s));
                self.playing = false;
                self.last = None;
            }
            FxControl::Terminate => self.terminate = true,
            FxControl::External { id, value } => {
                if id < 0 || value.is_some_and(|v| !v.is_finite()) {
                    return Err(AppError::invalid("Invalid external value."));
                }
                let values = Arc::make_mut(&mut self.values);
                if let Some(value) = value {
                    values.insert(id, value);
                } else {
                    values.remove(&id);
                }
            }
            FxControl::Frame { .. } => return Ok(()),
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    pub fn tick(&mut self, now: Instant, s: &FxEditorSettings) -> Tick {
        let dt = self.last.replace(now).map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
        let length = Self::length(s);
        if self.playing {
            self.time += dt * s.FxEditor_Playback_Speed.clamp(0.01, 10.);
            if self.time >= length {
                if s.FxEditor_Playback_Loop {
                    self.reset();
                    self.last = Some(now);
                } else {
                    self.playing = false;
                    self.time = length;
                }
            }
        } else {
            self.time = self.time.min(length);
        }
        Tick {
            time: self.time,
            playing: self.playing,
            revision: self.revision,
            values: self.values.clone(),
            restart: std::mem::take(&mut self.restart),
            terminate: std::mem::take(&mut self.terminate),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Motion {
    mode: i32,
    speed: f32,
    radius: f32,
    angular_speed: f32,
    wind: bool,
    yaw: f32,
    strength: f32,
    volumes: bool,
}

impl From<&FxEditorSettings> for Motion {
    fn from(s: &FxEditorSettings) -> Self {
        Self {
            mode: s.FxEditor_Preview_Motion,
            speed: s.FxEditor_Preview_Motion_Speed,
            radius: s.FxEditor_Preview_Swing_Radius,
            angular_speed: s.FxEditor_Preview_Swing_Speed,
            wind: s.FxEditor_Preview_Wind,
            yaw: s.FxEditor_Preview_Wind_Yaw,
            strength: s.FxEditor_Preview_Wind_Strength,
            volumes: s.FxEditor_Preview_Effect_Forces,
        }
    }
}

impl Motion {
    fn wind(self) -> Vector3 {
        if self.wind {
            let a = self.yaw.to_radians();
            Vector3::new(a.sin(), 0., a.cos()) * self.strength
        } else {
            Vector3::ZERO
        }
    }
    fn at(self, t: f32) -> Option<Matrix4x4> {
        match self.mode {
            1 => Some(Matrix4x4::from_translation(Vector3::UNIT_Z * (self.speed * t))),
            2 => {
                let a = self.angular_speed.to_radians() * t;
                let position = Vector3::new(a.sin() * self.radius, 0., a.cos() * self.radius);
                Some(
                    Matrix4x4::from_rotation_y(a + std::f32::consts::FRAC_PI_2) * Matrix4x4::from_translation(position),
                )
            }
            _ => None,
        }
    }
}

pub(super) struct Host<'a> {
    pub effects: &'a BTreeMap<i32, Arc<FxEffectDef>>,
    pub motion: Motion,
    pub values: &'a BTreeMap<i32, f32>,
}

impl FxHost for Host<'_> {
    fn external(&self, id: i32) -> f32 {
        self.values.get(&id).copied().unwrap_or_default()
    }
    fn motion(&self, time: f32) -> Option<Matrix4x4> {
        self.motion.at(time)
    }
    fn effect(&mut self, id: i32) -> Option<Arc<FxEffectDef>> {
        self.effects.get(&id).cloned()
    }
}

pub(super) struct Running {
    pub instance: FxEffectInstance,
    pub context: FxRuntimeContext,
    motion: Motion,
}

impl Running {
    pub fn sample<'a>(
        this: &'a mut Option<Self>,
        definition: &Arc<FxEffectDef>,
        seed: u32,
        time: &Tick,
        eye: Vector3,
        host: &mut Host,
    ) -> &'a Self {
        if time.restart
            || this.as_ref().is_some_and(|r| {
                r.motion != host.motion
                    || !Arc::ptr_eq(r.instance.def(), definition)
                    || time.time < r.instance.time() - 1e-4
            })
        {
            *this = None;
        }
        let running = this.get_or_insert_with(|| {
            let mut context = FxRuntimeContext::default();
            context.forces.wind = host.motion.wind();
            context.forces.use_volumes = host.motion.volumes;
            let instance = FxEffectInstance::new(definition.clone(), seed | 1, &mut context);
            Self { instance, context, motion: host.motion }
        });
        if time.terminate {
            running.instance.terminate();
        }
        running.context.camera_position = eye;
        let behind = time.time - running.instance.time();
        if behind > 0. {
            let step = (1. / 30_f32).max(behind / 900.);
            running.instance.simulate_to(time.time, step, &mut running.context, host);
        }
        running
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_fxmodel::fx_runtime::{FxNodeDef, FxNodeKind, FxStateLogic};
    use std::time::Duration;

    #[test]
    fn loop_returns_to_zero_and_seek_pauses() {
        let mut playback = Playback::default();
        let mut s =
            FxEditorSettings { FxEditor_Playback_Length: 2., FxEditor_Playback_Speed: 2., ..Default::default() };
        let mut now = Instant::now();
        assert_eq!(playback.tick(now, &s).time, 0.);
        now += Duration::from_millis(600);
        assert_eq!(playback.tick(now, &s).time, 1.2);
        now += Duration::from_millis(500);
        let t = playback.tick(now, &s);
        assert!(t.restart && t.playing && t.time == 0.);
        s.FxEditor_Playback_Loop = false;
        now += Duration::from_secs(2);
        let t = playback.tick(now, &s);
        assert!(!t.restart && !t.playing && t.time == 2.);
        playback.change(FxControl::Restart, &s).unwrap();
        assert!(playback.tick(now, &s).playing);
        playback.change(FxControl::Seek { time: 0.5 }, &s).unwrap();
        let t = playback.tick(now, &s);
        assert!(!t.playing && t.time == 0.5);
        assert!(playback.change(FxControl::Seek { time: f32::NAN }, &s).is_err());
    }
    #[test]
    fn deterministic_motion_uses_vertical_axis_and_matching_world_wind() {
        let mut playback = Playback::default();
        let s = FxEditorSettings {
            FxEditor_Preview_Motion: 2,
            FxEditor_Preview_Wind: true,
            FxEditor_Preview_Wind_Yaw: 90.,
            ..Default::default()
        };
        playback.change(FxControl::External { id: 1, value: Some(0.75) }, &s).unwrap();
        let definition = Arc::new(FxEffectDef {
            id: 6,
            states: FxStateLogic::Fxr(Vec::new()),
            root: Arc::new(FxNodeDef { kind: FxNodeKind::Root, ..Default::default() }),
            untyped_actions: 0,
            unmapped: Default::default(),
        });
        let mut running = None;
        let mut poses = Vec::new();
        for t in [0.25, 0.75, 0.25] {
            playback.change(FxControl::Seek { time: t }, &s).unwrap();
            let tick = playback.tick(Instant::now(), &s);
            let mut host = Host { effects: &BTreeMap::default(), values: &tick.values, motion: Motion::from(&s) };
            assert_eq!(host.external(1), 0.75);
            let preview = Running::sample(&mut running, &definition, 6, &tick, Vector3::ZERO, &mut host);
            assert_eq!(preview.instance.seed(), 7);
            assert!(preview.context.forces.wind.distance(Vector3::UNIT_X * 10.) < 1e-5);
            poses.push(*preview.instance.world());
        }
        assert!(poses[0].translation().distance(Vector3::UNIT_X) < 1e-5);
        assert!(poses[1].translation().distance(-Vector3::UNIT_X) < 1e-5);
        assert_eq!(poses[2], poses[0]);
    }
}
