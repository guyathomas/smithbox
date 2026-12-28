//! TimeActSimulation. Computing a frame is independent of the previous one,
//! so playing, scrubbing and stepping to a time produce the same pose.
use super::{Event, Events};
use crate::tae_data::SimulationRole as Role;
use indexmap::IndexMap;
use sb_settings::settings::TimeActEditorSettings as Options;
use std::collections::HashSet;

pub const MIN_SPEED: f32 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub animation: i64,
    pub weight: f32,
    pub time: f32,
    pub one_shot: bool,
}

pub struct Frame {
    pub speed: f32,
    pub speed_event: Option<u32>,
    pub masks: [Option<bool>; 100],
    pub style: i32,
    /// In order, the events moving weapons to a new absorption position.
    pub locations: Vec<u32>,
    pub hidden: [bool; 2],
    /// Right hand, left hand.
    pub dummies: [Option<i32>; 2],
    pub turn: f32,
    pub has_turns: bool,
    pub layers: Vec<Layer>,
    pub opacity: f32,
}

impl Frame {
    pub fn new(style: i32) -> Self {
        Self {
            speed: 1.,
            speed_event: None,
            masks: [None; 100],
            style,
            locations: vec![],
            hidden: [false; 2],
            dummies: [None; 2],
            turn: 0.,
            has_turns: false,
            layers: vec![],
            opacity: 1.,
        }
    }
    fn masks(&mut self, event: &Event) {
        for (i, visible) in self.masks.iter_mut().enumerate() {
            let Some(field) = event.float(&format!("Mask{i}")) else { break };
            match (event.simulation.role, field as i32) {
                (Role::DrawMask, 0) => *visible = Some(false),
                (Role::DrawMask, 1) => *visible = Some(true),
                (Role::HideMask, n) if n != 0 => *visible = Some(false),
                (Role::ShowMask, n) if n != 0 => *visible = Some(true),
                _ => {}
            }
        }
    }
}

impl Events {
    pub(super) fn layer_ids(&self) -> HashSet<i64> {
        let mut ids = HashSet::new();
        let mut layers = IndexMap::new();
        for event in &self.0 {
            match event.simulation.role {
                Role::AdditiveOneShot => {
                    if let Some(id) = event.float("AnimID").filter(|id| *id >= 0.) {
                        ids.insert(id as i64);
                    }
                }
                Role::AdditiveAnim => {
                    additive_layers(&mut layers, event, event.start, event.end, true);
                    ids.extend(layers.values().map(|l| l.animation));
                    layers.clear();
                }
                _ => {}
            }
        }
        ids
    }

    pub fn frame(&self, time: f32, end: f32, options: &Options, disabled: &HashSet<i32>) -> Frame {
        let mut frame = Frame::new(options.TimeActEditor_Weapon_Style);
        let mut layers = IndexMap::new();
        let mut turns = Vec::new();
        let weapons = options.TimeActEditor_Sim_Weapons;
        let additive = options.TimeActEditor_Sim_Additive_Anims;
        let masks = options.TimeActEditor_Sim_Model_Masks;
        for event in &self.0 {
            if options.TimeActEditor_Sim_State_Info && !event.enabled(disabled) {
                continue;
            }
            let role = event.simulation.role;
            if role == Role::TurnSpeed && options.TimeActEditor_Sim_Turning {
                if let Some(speed) = event.float("TurnSpeed") {
                    turns.push((event, speed));
                }
            }
            if time < event.start {
                continue;
            }
            let active = time < event.end;
            let field = |name| event.float(name);
            match role {
                Role::SpeedGradient | Role::SpeedFrames if options.TimeActEditor_Sim_Speed_Events && active => {
                    if let Some(speed) = speed(event, time, end) {
                        frame.speed = speed.max(MIN_SPEED);
                        frame.speed_event = Some(event.uid);
                    }
                }
                Role::DrawMask if masks => frame.masks(event),
                Role::HideMask | Role::ShowMask if masks && active => frame.masks(event),
                Role::WeaponStyle if weapons => {
                    if let Some(style) = field("WeaponStyle") {
                        frame.style = style as i32
                    }
                }
                Role::WeaponLocation if weapons && active => frame.locations.push(event.uid),
                Role::WeaponDummyLocation if weapons && active => {
                    if let (Some(part), Some(dummy)) =
                        (field("WeaponModelType"), field("Model0DummyPolyID").filter(|id| *id >= 0.))
                    {
                        if let Some(place) = frame.dummies.get_mut(part as i32 as usize) {
                            *place = Some(dummy as i32)
                        }
                    }
                }
                Role::HideWeapon if weapons && active => {
                    let hides = |name| field(name).is_some_and(|v| v > 0.);
                    frame.hidden[0] |= hides("RightHand") || hides("RightHand_WithScabbard");
                    frame.hidden[1] |= hides("LeftHand") || hides("LeftHand_WithScabbard");
                }
                Role::Opacity if options.TimeActEditor_Sim_Opacity => {
                    if let (Some(from), Some(to)) = (field("OpacityAtEventStart"), field("OpacityAtEventEnd")) {
                        frame.opacity = (from + (to - from) * event.progress(time, end).unwrap_or(1.)).clamp(0., 1.);
                    }
                }
                Role::AdditiveAnim if additive && active => {
                    additive_layers(&mut layers, event, time, end, options.TimeActEditor_Assume_SpEffects)
                }
                Role::AdditiveOneShot if additive => {
                    if let Some(id) = field("AnimID").filter(|id| *id >= 0.) {
                        frame.layers.push(Layer {
                            animation: id as i64,
                            weight: 1.,
                            time: time - event.start,
                            one_shot: true,
                        })
                    }
                }
                _ => {}
            }
        }
        frame.layers.extend(layers.into_values());
        frame.has_turns = !turns.is_empty();
        frame.turn = turn(time, &turns, options.TimeActEditor_Turn_Target_Angle);
        frame
    }
}

fn speed(event: &Event, time: f32, end: f32) -> Option<f32> {
    if event.simulation.role == Role::SpeedFrames {
        let frames = event.float("AnimSpeed")?;
        return (frames > 0. && event.end != f32::MAX).then(|| (event.end - event.start) * 30. / frames);
    }
    let from = event.float("SpeedAtStart")?;
    let to = event.float("SpeedAtEnd")?;
    Some(from + (to - from) * event.progress(time, end).unwrap_or(0.))
}

fn additive_layers(layers: &mut IndexMap<i64, Layer>, event: &Event, time: f32, end: f32, assume: bool) {
    let field = |name| event.float(name);
    if !assume && field("SpEffectID_Exist").or_else(|| field("SpEffectID_IsExist")).is_some_and(|v| v > 0.) {
        return;
    }
    let weight = if let (Some(start), Some(stop)) = (field("WeightAtEventStart"), field("WeightAtEventEnd")) {
        start + (stop - start) * event.progress(time, end).unwrap_or(0.)
    } else {
        field("Weight").or_else(|| field("AnimWeight")).unwrap_or(1.)
    };
    let layer = |animation| Layer { animation, weight, time: time - event.start, one_shot: false };
    if let Some(id) = field("AnimID").filter(|id| *id >= 0.) {
        layers.insert(-1 - id as i64, layer(id as i64));
        return;
    }
    let meta = event.simulation;
    for key in ["AnimType", "StayAnimType", "StayAnimType1", "StayAnimType2"] {
        let Some(kind) = field(key).filter(|k| *k >= 0.) else { continue };
        let kind = kind as i64;
        let other = field("AnimType2").unwrap_or(0.) as i64;
        let id = meta
            .animation_base
            .wrapping_add(kind.wrapping_mul(meta.animation_step))
            .wrapping_add(other.wrapping_mul(10));
        layers.insert(kind, layer(id));
    }
}

/// On each interval the last active event in the list takes precedence.
/// Recompute the turn even when seeking backwards over a speed change.
fn turn(time: f32, events: &[(&Event, f32)], target: f32) -> f32 {
    if time <= 0. || events.is_empty() {
        return 0.;
    }
    let mut times = vec![0., time];
    times.extend(events.iter().flat_map(|(e, _)| [e.start, e.end]).filter(|&t| t > 0. && t < time));
    times.sort_unstable_by(f32::total_cmp);
    let mut turn: f32 = 0.;
    for pair in times.windows(2) {
        let length = pair[1] - pair[0];
        if length <= 0. {
            continue;
        }
        let middle = pair[0] + length / 2.;
        let Some((_, speed)) = events.iter().rev().find(|(e, _)| e.active(middle)) else { continue };
        if *speed <= 0. {
            continue;
        }
        let step = speed * length;
        turn = if (target - turn).abs() <= step { target } else { turn + (target - turn).signum() * step };
    }
    turn
}
