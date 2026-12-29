//! The table reports cancel windows at the 30 fps event scale. Playback
//! and baking use the selected clip's own frame duration instead.
use crate::{
    playback::{Event, Events},
    tae_data::{SimulationRole as Role, TimeActDef},
};
use serde::Serialize;
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Clone, Debug)]
pub struct Step {
    pub animation: i64,
    pub start: i32,
    pub end: i32,
    pub cancel: i32,
}

#[derive(Serialize, TS, Default, PartialEq, Debug)]
pub struct Cut {
    pub normal: Option<i32>,
    pub early: Option<i32>,
}

/// The active clip's cancel time and any lead over the normal opening,
/// expressed in the timeline's thirty-frame units.
#[derive(Serialize, TS, Debug, PartialEq)]
pub struct ComboCut {
    frame: i32,
    earlier: Option<i32>,
}

pub struct Timing {
    pub span: (f32, f32),
    pub cut: Option<ComboCut>,
}

fn event_frame(time: f32) -> i32 {
    (time * 30.).round_ties_even() as i32
}

#[derive(Default)]
struct Window {
    normal: Option<f32>,
    early: Option<f32>,
}

fn flag(event: &Event) -> Option<(i32, bool)> {
    let early = match event.simulation.role {
        Role::ActionFlag => false,
        Role::ActivateCancelEarly => true,
        _ => return None,
    };
    let key = if early { "JumpTableID_ToActivateEarly" } else { "FlagType" };
    Some((event.float(key)? as i32, early))
}

pub fn choices(events: &Events, def: Option<&TimeActDef>) -> Vec<(i32, String)> {
    let mut ordered: Vec<_> = events.0.iter().filter_map(|e| Some((e, flag(e)?))).collect();
    ordered.sort_by(|a, b| a.0.start.total_cmp(&b.0.start));
    let mut options: Vec<(i32, String)> = vec![];
    for (event, (id, early)) in ordered {
        let label = || {
            let param = def?.event(event.kind)?.parameters.get("FlagType")?;
            Some(param.format_value(event.parameters.get("FlagType")?))
        };
        let plain = id.to_string();
        let name = if early { None } else { label() };
        if let Some((_, old)) = options.iter_mut().find(|(n, _)| *n == id) {
            if *old == plain {
                if let Some(name) = name {
                    *old = name
                }
            }
        } else {
            options.push((id, name.unwrap_or(plain)))
        }
    }
    options
}

pub type Disabled<'a> = Option<&'a HashSet<i32>>;

impl Step {
    pub fn new(animation: i64) -> Self {
        Self { animation, start: 0, end: -1, cancel: -1 }
    }

    fn window(&self, events: &Events, from: f32, disabled: Disabled<'_>) -> Window {
        let mut window = Window::default();
        if self.cancel < 0 {
            return window;
        }
        for event in &events.0 {
            if event.end <= from || disabled.is_some_and(|d| !event.enabled(d)) {
                continue;
            }
            let Some((id, early)) = flag(event) else { continue };
            if id != self.cancel {
                continue;
            }
            let slot = if early { &mut window.early } else { &mut window.normal };
            let start = event.start.max(from);
            *slot = Some(slot.map_or(start, |n| n.min(start)));
        }
        if let Some(normal) = window.normal {
            window.early = window.early.filter(|e| *e < normal);
        }
        window
    }
    pub fn cut(&self, events: &Events, disabled: Disabled<'_>) -> Cut {
        let window = self.window(events, self.start.max(0) as f32 / 30., disabled);
        Cut { normal: window.normal.map(event_frame), early: window.early.map(event_frame) }
    }
    pub fn timing(&self, events: &Events, frame: f32, duration: f32, disabled: Disabled<'_>, early: bool) -> Timing {
        let start = (self.start.max(0) as f32 * frame).min(duration);
        let window = self.window(events, start, disabled);
        let sooner = window.early.filter(|_| early);
        let cut = sooner.or(window.normal);
        let end = cut.unwrap_or(if self.end < 0 { duration } else { self.end as f32 * frame });
        Timing {
            span: (start, end.max(start).min(duration)),
            cut: cut.map(|at| ComboCut {
                frame: event_frame(at),
                earlier: sooner.map(|_| event_frame(window.normal.unwrap_or(duration)) - event_frame(at)),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tae_data::Simulation;
    use sb_scripts::tae::ParamValue;
    fn event(start: f32, end: f32, early: bool) -> Event {
        let (role, key) = if early {
            (Role::ActivateCancelEarly, "JumpTableID_ToActivateEarly")
        } else {
            (Role::ActionFlag, "FlagType")
        };
        let mut e = Event {
            uid: 0,
            kind: 0,
            start,
            end,
            state: None,
            simulation: Simulation { role, animation_base: 0, animation_step: 1 },
            parameters: Default::default(),
        };
        e.parameters.insert(key.into(), ParamValue::S32(7));
        e
    }
    #[test]
    fn cut_at_the_earliest_open_window_after_the_start() {
        let mut step = Step { animation: 3000, start: 30, end: 90, cancel: 7 };
        let events =
            Events(vec![event(2., 3., true), event(1., 1.6, false), event(0.25, 0.5, true), event(0.75, 1.8, true)]);
        assert_eq!(choices(&events, None), vec![(7, "7".into())]);
        assert_eq!(step.cut(&events, None), Cut { normal: Some(30), early: None });
        let early = step.timing(&events, 1. / 60., 3., None, true);
        assert_eq!(early.span, (0.5, 0.75));
        assert_eq!(early.cut, Some(ComboCut { frame: 22, earlier: Some(8) }));
        let normal = step.timing(&events, 1. / 60., 3., None, false);
        assert_eq!(normal.span, (0.5, 1.));
        assert_eq!(normal.cut, Some(ComboCut { frame: 30, earlier: None }));
        step.start = 180;
        assert_eq!(step.timing(&events, 1. / 60., 2., None, true).span, (2., 2.));
    }
    #[test]
    fn a_slow_frame_carries_the_exact_cancel_pose_instead_of_running_past_it() {
        use crate::playback::{Clock, Take};
        use sb_io::Matrix4x4;
        use std::sync::Arc;

        let options = sb_settings::Settings::default().time_act_editor;
        let take = Take {
            uid: 1,
            id: 3000,
            name: "a000_003000".into(),
            events: Arc::new(Events(vec![event(0.75, 1.8, true)])),
            selected: None,
            layers: Default::default(),
        };
        let step = Step { animation: take.id, start: 15, end: -1, cancel: 7 };
        let timing = step.timing(&take.events, take.frame_duration(), take.duration(), None, true);
        let mut clock = Clock::default();
        clock.select(None, Some(&take), &options, Some((timing.span.0, Matrix4x4::IDENTITY)));
        clock.looping = false;
        clock.speed = 10.;
        clock.advance_until(0.1, &take, &options, Some(timing.span.1));
        assert_eq!(clock.time, 0.75);
        assert!(!clock.running());
        clock.advance(0.1, &take, &options);
        assert_eq!(clock.time, 0.75);
    }

    #[test]
    fn early_only_disabled_or_unknown_uses_the_numeric_end() {
        let mut e = event(0.5, 1., true);
        e.state = Some(24);
        let events = Events(vec![e]);
        let mut step = Step { animation: 10, start: 0, end: 60, cancel: 7 };
        let disabled = HashSet::from([24]);
        let gated = step.timing(&events, 1. / 30., 4., Some(&disabled), true);
        assert_eq!(gated.span, (0., 2.));
        assert_eq!(gated.cut, None);
        let normal = step.timing(&events, 1. / 30., 4., None, false);
        assert_eq!(normal.span, (0., 2.));
        assert_eq!(normal.cut, None);
        let early = step.timing(&events, 1. / 30., 4., None, true);
        assert_eq!(early.span, (0., 0.5));
        assert_eq!(early.cut, Some(ComboCut { frame: 15, earlier: Some(105) }));
        step.cancel = 8;
        step.end = -1;
        assert_eq!(step.timing(&events, 1. / 30., 4., None, true).span, (0., 4.));
    }
}
