//! A view has one transport shared by the timeline and the renderer.
//! The timeline is in 30 fps event frames. Step uses the loaded clip's
//! sample rate, which can differ.
use super::{Frame, Take};
use ed_preview::animation::{layers::Evaluation, Drive};
use sb_io::Matrix4x4;
use sb_render::animation::{Layer, Movement};
use sb_resources::animation_data::{Clip, RootMotionScale};
use sb_settings::settings::TimeActEditorSettings as Options;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Clone)]
struct Fade {
    clip: Arc<Clip>,
    from: f32,
    start: f32,
    duration: f32,
}

#[derive(Clone)]
pub struct Clock {
    pub time: f32,
    pub playing: bool,
    pub looping: bool,
    pub speed: f32,
    pub disabled: HashSet<i32>,
    pub blend_weight: f32,
    pub offset: Matrix4x4,
    fade: Option<Fade>,
    delay: f32,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            time: 0.,
            playing: false,
            looping: true,
            speed: 1.,
            disabled: HashSet::new(),
            blend_weight: 0.,
            offset: Matrix4x4::IDENTITY,
            fade: None,
            delay: 0.,
        }
    }
}

fn scale(options: &Options) -> RootMotionScale {
    RootMotionScale {
        ground: options.TimeActEditor_Root_Motion_Scale_Ground,
        up: options.TimeActEditor_Root_Motion_Scale_Up,
        turn: options.TimeActEditor_Root_Motion_Scale_Turn,
    }
}

impl Clock {
    /// Change clips without losing per-view loop, speed or disabled states.
    /// Pass the previous clip only when both clips belong to the same rig.
    pub fn select(
        &mut self,
        previous: Option<&Take>,
        next: Option<&Take>,
        options: &Options,
        combo: Option<(f32, Matrix4x4)>,
    ) {
        let start = combo.map_or(0., |v| v.0);
        self.clear_fade();
        if options.TimeActEditor_Sim_Blending && (combo.is_some() || options.TimeActEditor_Blend_On_Animation_Change) {
            if let (Some(clip), Some(next)) = (previous.and_then(Take::clip), next) {
                let duration = next.events.blend_duration();
                if duration > 0. && next.clip().is_some() {
                    self.fade = Some(Fade { clip: clip.clone(), from: self.time, start, duration });
                }
            }
        }
        self.offset = match combo {
            None => Matrix4x4::IDENTITY,
            Some((_, carried)) => {
                let root = next
                    .and_then(Take::clip)
                    .and_then(|c| c.root_motion.as_ref())
                    .filter(|_| options.TimeActEditor_Apply_Root_Motion);
                root.and_then(|r| r.sample(start, scale(options)).invert()).map_or(carried, |inverse| inverse * carried)
            }
        };
        self.time = start;
        self.playing = combo.is_some();
        self.delay =
            if next.is_some() && combo.is_none() && options.TimeActEditor_Auto_Play_Animation { 0.5 } else { 0. };
    }
    /// An old clip is only valid on its original rig. Replacing a rig
    /// preserves time and transport state but invalidates this blend.
    pub fn clear_fade(&mut self) {
        self.fade = None;
        self.blend_weight = 0.;
    }
    pub fn stop(&mut self) {
        self.seek(0.);
        self.clear_fade();
        self.offset = Matrix4x4::IDENTITY;
    }
    pub fn seek(&mut self, time: f32) {
        self.delay = 0.;
        self.playing = false;
        self.time = time.max(0.);
    }
    pub fn play(&mut self, on: bool, duration: f32) {
        self.delay = 0.;
        if on && !self.playing && self.time >= duration {
            self.time = 0.
        }
        self.playing = on;
    }
    pub fn running(&self) -> bool {
        self.playing || self.delay > 0.
    }
    pub fn advance(&mut self, seconds: f32, take: &Take, options: &Options) -> Frame {
        self.advance_until(seconds, take, options, None)
    }
    pub(crate) fn advance_until(&mut self, seconds: f32, take: &Take, options: &Options, cut: Option<f32>) -> Frame {
        let duration = take.duration();
        let current = take.events.frame(self.time, duration, options, &self.disabled);
        if seconds <= 0. {
            return current;
        }
        if self.delay > 0. {
            self.delay -= seconds;
            if self.delay <= 0. {
                self.playing = true;
            }
            // As with a manual Play, publish the starting pose once with
            // playing set so the first sound interval includes frame zero.
            return current;
        }
        if !self.playing {
            return current;
        }
        let next = self.time + seconds * self.speed * current.speed;
        if !next.is_finite() {
            self.playing = false;
            return current;
        }
        if let Some(end) = cut.filter(|&end| next >= end) {
            // Carry the exact cut pose into the next step, as the bake does.
            // A slow frame at high playback speed can span many clip frames.
            self.time = end;
            self.playing = false;
        } else if next >= duration {
            self.time = if self.looping {
                if take.clip().is_some() {
                    next.rem_euclid(duration)
                } else {
                    0.
                }
            } else {
                duration
            };
            self.playing = self.looping;
        } else {
            self.time = next.max(0.);
        }
        take.events.frame(self.time, duration, options, &self.disabled)
    }
    fn fade(&mut self, layers: &mut Vec<Layer>, enabled: bool) {
        self.blend_weight = 0.;
        let Some(fade) = &self.fade else { return };
        let elapsed = self.time - fade.start;
        if !enabled || elapsed < 0. || elapsed >= fade.duration {
            self.fade = None;
            return;
        }
        self.blend_weight = 1. - elapsed / fade.duration;
        layers.push(Layer {
            clip: fade.clip.clone(),
            time: (fade.from + elapsed).min(fade.clip.duration),
            weight: self.blend_weight,
            additive: false,
            bone_weights: None,
            underlay: false,
        });
    }
    pub fn movement(&self, turn: f32, options: &Options) -> Movement {
        Movement {
            apply_root: options.TimeActEditor_Apply_Root_Motion,
            scale: scale(options),
            turn: turn * std::f32::consts::PI / 180.,
            offset: self.offset,
        }
    }
    /// Apply the crossfade first, then behavior layers and finally TAE
    /// additives. An absent clip must clear the previous pose.
    pub fn pose(
        &mut self,
        take: &Take,
        drive: &mut Drive,
        frame: &Frame,
        behavior: Option<&Evaluation>,
        options: &Options,
    ) {
        let animator = &mut drive.animator;
        let selected = take.clip();
        let same = match (selected, animator.clip()) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if !same {
            animator.show(selected.cloned())
        }
        let time = self.time.min(animator.duration());
        if animator.time() != time {
            animator.seek(time)
        }
        animator.set_movement(self.movement(frame.turn, options));
        let mut layers = Vec::new();
        self.fade(&mut layers, options.TimeActEditor_Sim_Blending);
        if let Some(plan) = behavior.filter(|_| options.TimeActEditor_Sim_Behavior_Layers) {
            plan.append(self.time, &mut layers)
        }
        if selected.is_some() {
            for motion in &frame.layers {
                let Some(clip) = take.layers.get(&motion.animation).filter(|clip| clip.duration > 0.) else { continue };
                if motion.one_shot && motion.time >= clip.duration {
                    continue;
                }
                layers.push(Layer {
                    clip: clip.clone(),
                    time: motion.time % clip.duration,
                    weight: motion.weight,
                    additive: true,
                    bone_weights: None,
                    underlay: false,
                });
            }
        }
        animator.set_layers(&layers);
        drive.update(0.);
    }
}
