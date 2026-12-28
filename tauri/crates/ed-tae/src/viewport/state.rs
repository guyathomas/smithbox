//! Shared transport. The presentation thread advances it. Timeline edits,
//! keyboard shortcuts and tools all control the same playhead.
use super::{
    prepare::{Pending, Prepared},
    Scene,
};
use crate::playback::{anchors::Posed, markers::Display, Clock, Frame, Take};
use ed_preview::animation::{Drive, PathDisplay, RigLabel};
use sb_contract::{AppError, Result};
use sb_io::Matrix4x4;
use sb_render::{editor, presenter::Change};
use sb_settings::{settings::TimeActEditorSettings as Options, Settings};
use serde::{Deserialize, Serialize};
use std::time::Instant;
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
pub enum TaeAction {
    Play { playing: bool },
    Silence,
    Stop,
    Loop { enabled: bool },
    Speed { value: f32 },
    Seek { seconds: f32 },
    Step { frames: i32 },
    State { id: i32, enabled: bool },
    EnableStates,
    Meshes { visible: bool },
    Frame,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaeStatus {
    combo: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    combo_cut: Option<super::combo::ComboCut>,
    next: Option<u32>,
    media: super::media::MediaStatus,
    animation: Option<u32>,
    time: f32,
    duration: f32,
    frame_duration: f32,
    playing: bool,
    pending: bool,
    looping: bool,
    speed: f32,
    rate: f32,
    speed_event: Option<u32>,
    disabled: Vec<i32>,
    style: i32,
    turn: f32,
    turning: bool,
    opacity: f32,
    blend: f32,
    overlays: usize,
    meshes: bool,
    markers: usize,
    labels: Vec<RigLabel>,
    error: Option<String>,
}

pub struct State {
    pub combo: Option<super::combo::Running>,
    pub media: super::media::Media,
    pub current: Option<Prepared>,
    pub clock: Clock,
    pub revision: u64,
    pub rig_revision: u64,
    pub capturing: bool,
    pub drive: Option<Drive>,
    dirty: bool,
    last: Option<Instant>,
    meshes: bool,
    frame: Frame,
    display: Display,
    markers: usize,
    path: PathDisplay,
    error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            combo: None,
            media: Default::default(),
            current: None,
            clock: Clock::default(),
            revision: 0,
            rig_revision: 0,
            capturing: false,
            drive: None,
            dirty: false,
            last: None,
            meshes: true,
            frame: Frame::new(0),
            display: Display::default(),
            markers: 0,
            path: PathDisplay::default(),
            error: None,
        }
    }
}

impl State {
    pub fn refresh(&mut self) {
        self.dirty = true;
        self.error = None;
    }

    pub fn install(&mut self, scene: &Scene, pending: Pending, settings: &Options) {
        let Pending { prepared, drive, replacement, media } = pending;
        self.media = media;
        if self.combo.as_ref().is_some_and(|c| !c.matches(&prepared.key) || prepared.take.is_none()) {
            self.end_combo();
        }
        let incoming = self.combo.as_mut().and_then(|c| c.incoming(prepared.take.as_ref()?, &self.clock, settings));
        let previous = self.current.as_ref();
        let selected = previous.is_none_or(|old| !old.key.matches_transport(&prepared.key));
        if selected || incoming.is_some() {
            let prior = previous.filter(|_| !replacement).and_then(|p| p.take.as_ref());
            self.clock.select(prior, prepared.take.as_ref(), settings, incoming);
            self.changed();
        } else if let Some(take) = &prepared.take {
            self.clock.time = self.clock.time.min(take.duration())
        }
        if replacement {
            self.rig_revision = self.rig_revision.wrapping_add(1);
            self.clock.clear_fade();
            if let Some(old) = &mut self.drive {
                old.unbind()
            }
            self.drive = drive;
            if let Some(next) = &mut self.drive {
                next.bind()
            }
            if let Some(bounds) = prepared.subject.as_ref().and_then(|s| s.actor.bounds()) {
                editor::frame(&scene.stage.viewport, bounds);
            }
            self.path = PathDisplay::default();
        }
        self.display = Display::default();
        self.markers = 0;
        self.current = Some(prepared);
        self.last = None;
        self.refresh();
    }

    pub fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.capturing = false;
    }
    pub fn take(&self) -> Option<&Take> {
        self.current.as_ref()?.take.as_ref()
    }

    pub fn status(&self, settings: &Options) -> TaeStatus {
        let take = self.take();
        let labels = self
            .current
            .as_ref()
            .and_then(|p| p.subject.as_ref())
            .map(|s| {
                s.bones.labels(settings.TimeActEditor_DisplayNodeLabels, settings.TimeActEditor_DisplayDummyLabels)
            })
            .unwrap_or_default();
        let mut disabled: Vec<_> = self.clock.disabled.iter().copied().collect();
        disabled.sort_unstable();
        let step = self.combo_status(settings);
        TaeStatus {
            combo: self.combo.as_ref().map(|c| c.index),
            next: step.as_ref().and_then(|s| s.next),
            combo_cut: step.and_then(|s| s.cut),
            media: self.media.status(),
            animation: take.map(|t| t.uid),
            time: self.clock.time,
            duration: take.map_or(0., Take::duration),
            frame_duration: take.map_or(1. / 30., Take::frame_duration),
            playing: self.clock.playing,
            pending: self.combo.as_ref().is_some_and(super::combo::Running::selecting)
                || self.clock.running() && !self.clock.playing,
            looping: self.clock.looping,
            speed: self.clock.speed,
            rate: self.frame.speed,
            speed_event: self.frame.speed_event,
            disabled,
            style: self.frame.style,
            turn: self.frame.turn,
            turning: self.frame.has_turns,
            opacity: self.frame.opacity,
            blend: self.clock.blend_weight,
            overlays: self.frame.layers.len(),
            meshes: self.meshes,
            markers: self.markers,
            labels,
            error: self.error.clone(),
        }
    }

    pub fn control(&mut self, scene: &Scene, action: TaeAction) -> Result<()> {
        let duration = self.take().map_or(0., Take::duration);
        match action {
            TaeAction::Play { playing } => self.clock.play(playing && duration > 0., duration),
            // Hiding the canvas stops sounds and camera vibration without
            // losing the selected clip, time or transport state.
            TaeAction::Silence => self.media.stop(),
            TaeAction::Stop => {
                if self.combo.is_some() {
                    self.clock.seek(0.);
                    self.clock.clear_fade();
                } else {
                    self.clock.stop();
                }
                self.media.stop()
            }
            TaeAction::Loop { enabled } => {
                if let Some(active) = &mut self.combo {
                    active.saved_loop = enabled
                } else {
                    self.clock.looping = enabled
                }
            }
            TaeAction::Speed { value } => {
                if !(0.01..=10.).contains(&value) {
                    return Err(AppError::invalid("Playback speed must be between 0.01 and 10"));
                }
                self.clock.speed = value;
            }
            TaeAction::Seek { seconds } => {
                if !seconds.is_finite() {
                    return Err(AppError::invalid("Invalid position in the animation"));
                }
                self.clock.seek(seconds.clamp(0., duration));
            }
            TaeAction::Step { frames } => {
                let step = self.take().map_or(1. / 30., Take::frame_duration);
                let snapped = (self.clock.time / step).round_ties_even() * step;
                self.clock.seek((snapped + frames as f32 * step).clamp(0., duration));
            }
            TaeAction::State { id, enabled } => {
                if enabled {
                    self.clock.disabled.remove(&id);
                } else {
                    self.clock.disabled.insert(id);
                }
            }
            TaeAction::EnableStates => self.clock.disabled.clear(),
            TaeAction::Meshes { visible } => self.meshes = visible,
            TaeAction::Frame => {
                if let Some(bounds) =
                    self.current.as_ref().and_then(|p| p.subject.as_ref()).and_then(|s| s.actor.bounds())
                {
                    editor::frame(&scene.stage.viewport, bounds);
                }
            }
        }
        self.last = None;
        self.refresh();
        Ok(())
    }

    fn draw(&mut self, scene: &Scene, elapsed: f32, settings: &Settings, view: &sb_viewport::CameraView) -> Result<()> {
        let options = &settings.time_act_editor;
        let Some(current) = self.current.as_ref() else { return Ok(()) };
        let take = current.take.as_ref();
        let step = self.combo_status(options);
        let delta = if step.as_ref().is_some_and(|s| s.next.is_some()) { 0. } else { elapsed };
        self.frame = take.map_or_else(
            || Frame::new(options.TimeActEditor_Weapon_Style),
            |take| self.clock.advance_until(delta, take, options, step.map(|s| s.end)),
        );
        let Some(subject) = &current.subject else {
            return self.media.draw(current, &self.clock, None, &scene.stage, view, elapsed);
        };
        let actor = &subject.actor;
        if let Some(drive) = &mut self.drive {
            if let Some(take) = take {
                current.placements.apply(&take.events, &self.frame, drive);
                self.clock.pose(take, drive, &self.frame, current.behavior.as_ref(), options);
            } else {
                drive.animator.show(None);
                drive.animator.set_movement(Default::default());
                drive.animator.set_layers(&[]);
                drive.update(0.);
            }
            let target = self.frame.has_turns.then_some(options.TimeActEditor_Turn_Target_Angle);
            self.path.show(&scene.stage, &drive.animator, options.TimeActEditor_Display_Root_Motion, target)?;
        }
        let pose = Posed { points: &subject.points, actor, drive: self.drive.as_ref() };
        actor.show(self.meshes, Matrix4x4::IDENTITY, self.frame.opacity);
        actor.masks(current.mask.as_deref(), &self.frame.masks, self.frame.hidden);
        subject.bones.show(
            self.drive.as_ref().map(|d| &d.animator),
            Matrix4x4::IDENTITY,
            options.TimeActEditor_DisplayNodes,
            options.TimeActEditor_DisplayDummies,
            &settings.viewport,
        );
        if let Some(take) = take {
            self.markers = self.display.show(&scene.stage, &pose, &current.visuals, take, &self.clock, options)?;
        }
        self.media.draw(current, &self.clock, Some(&pose), &scene.stage, view, elapsed)
    }

    pub fn advance(&mut self, scene: &Scene, now: Instant, view: &sb_viewport::CameraView) -> Change {
        let previous = self.last.replace(now);
        if !self.dirty && !self.clock.running() && !self.media.needs_update(view) {
            return Change::None;
        }
        self.dirty = false;
        let elapsed = previous.map_or(0., |t| now.saturating_duration_since(t).as_secs_f32().min(0.1));
        if let Err(error) = self.draw(scene, elapsed, &scene.stage.host.shared.get::<Settings>(), view) {
            self.clock.seek(self.clock.time);
            self.media.pending = false;
            self.error = Some(error.message);
        }
        if self.clock.running() || self.media.pending {
            Change::Moving
        } else {
            Change::Still
        }
    }
}
