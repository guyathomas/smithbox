//! Which events the graph shows, and in which rows.

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::{Project, Result};
use sb_scripts::tae;
use sb_settings::Settings;

use crate::tae_data::{Animation, Event, TimeActBanks, TimeActEntry, TimeActSource};
use crate::tae_edit::numbers::FRAME_DURATION;
use crate::tae_edit::{TimeActView, TimeActViews, Tracks};

/// Imports are followed this far.
const MAX_IMPORT_DEPTH: usize = 8;
/// An event that begins this much before another one ends still fits behind it.
const OVERLAP_TOLERANCE: f32 = 0.001;
/// So many frames are shown around what there is.
const PADDING: f64 = 10.0;

/// Most times are whole frames, which seconds only have nearly.
pub(super) fn frames(time: f32, frame: f32) -> f64 {
    let frames = f64::from(time / frame);
    let whole = frames.round();
    if (frames - whole).abs() < 0.001 {
        whole
    } else {
        frames
    }
}

/// What the graph of a view shows.
pub(super) struct Shown<'a> {
    pub frame: f32,
    duration: Option<f32>,
    pub view: &'a TimeActView,
    pub source: &'a TimeActSource,
    pub entry: &'a TimeActEntry,
    pub animation: &'a Arc<Animation>,
    pub import: Option<Imported<'a>>,
}

/// The animation has the events of another one. They can only be looked at.
pub(super) struct Imported<'a> {
    /// The full ID of the one that it imports.
    pub id: i64,
    /// The one that has the events, when the imports lead to one.
    pub origin: Option<(&'a TimeActEntry, &'a Arc<Animation>)>,
}

/// `None` when no animation is selected.
pub(super) fn shown(project: &Project, view: u32) -> Result<Option<Shown<'_>>> {
    let number = view;
    let view = project.parts.get::<TimeActViews>()?.get(view)?;
    let banks = project.parts.get::<TimeActBanks>()?;
    let Some((source, entry, animation)) = view.animation().and_then(|animation| banks.find_animation(animation).ok())
    else {
        return Ok(None);
    };
    let import = animation.import().filter(|import| import.with_events);
    let import = import.map(|import| Imported { id: import.id, origin: origin(source, entry, animation) });
    let (frame, duration) = crate::viewport::timing(project, number, animation.uid)
        .map_or((FRAME_DURATION, None), |(frame, duration)| (frame, Some(duration)));
    Ok(Some(Shown { frame, duration, view, source, entry, animation, import }))
}

/// The first animation with events of its own. `None` when one is missing or they go round in circles.
fn origin<'a>(
    source: &'a TimeActSource,
    entry: &'a TimeActEntry,
    animation: &'a Arc<Animation>,
) -> Option<(&'a TimeActEntry, &'a Arc<Animation>)> {
    let mut at = (entry, animation);
    for _ in 0..MAX_IMPORT_DEPTH {
        let Some(import) = at.1.import().filter(|import| import.with_events) else { return Some(at) };
        at = source.find_animation(import.id).filter(|next| next.1.uid != at.1.uid)?;
    }
    None
}

/// A row of the graph: some events of one type that don't overlap, or all of them.
pub(super) struct Lane {
    pub event_type: i32,
    /// From 0 in each type.
    pub lane: usize,
}

pub(super) struct Placed<'a> {
    pub event: &'a Event,
    pub row: u32,
}

impl Shown<'_> {
    /// Those of the animation, or of the one it imports.
    pub fn events(&self) -> &[Event] {
        match &self.import {
            None => &self.animation.events,
            Some(import) => import.origin.map_or(&[], |(_, animation)| &animation.events),
        }
    }

    /// The time act and the animation that the events are in.
    pub fn owner(&self) -> Option<(&TimeActEntry, &Arc<Animation>)> {
        match &self.import {
            None => Some((self.entry, self.animation)),
            Some(import) => import.origin,
        }
    }

    pub fn layout(&self) -> (Vec<Lane>, Vec<Placed<'_>>) {
        layout(self.events(), self.view.tracks(), self.frame)
    }

    /// How many frames the animation has. Without its file it is as long as its events, and has at least one.
    pub fn length(&self) -> f64 {
        self.duration.map_or_else(|| self.event_length(), |duration| self.frames(duration))
    }
    pub fn frames(&self, time: f32) -> f64 {
        frames(time, self.frame)
    }
    fn event_length(&self) -> f64 {
        self.events().iter().map(|event| self.frames(last(&event.data))).fold(1.0, f64::max)
    }

    /// The first and the last frame that the graph shows.
    pub fn extent(&self, settings: &Settings) -> (f64, f64) {
        let length = self.length();
        if !settings.time_act_editor.TimeActEditor_Graph_Display_Outside_Playback {
            return (0.0, length.ceil());
        }
        let first = self.events().iter().map(|event| self.frames(event.data.start_time)).fold(0.0, f64::min);
        (first.floor() - PADDING, length.max(self.event_length()).ceil() + PADDING)
    }
}

/// The last time of an event that is known: one that lasts to the end of the animation has only a start.
fn last(event: &tae::Event) -> f32 {
    match event.is_infinite_end() {
        true => event.start_time,
        false => event.end_time,
    }
}

/// By type, and by their start. Each goes into the first row of its type where there is room.
fn layout<'a>(events: &'a [Event], tracks: &Tracks, frame: f32) -> (Vec<Lane>, Vec<Placed<'a>>) {
    let mut types = BTreeMap::<i32, Vec<&Event>>::new();
    for event in events.iter().filter(|event| tracks.is_shown(event.data.event_type)) {
        types.entry(event.data.event_type).or_default().push(event);
    }
    let (mut lanes, mut placed) = (Vec::new(), Vec::with_capacity(events.len()));
    for (event_type, mut events) in types {
        events.sort_by(|a, b| a.data.start_time.total_cmp(&b.data.start_time));
        let first = lanes.len();
        let mut ends = Vec::<f32>::new();
        for event in events {
            let (start, end) = (event.data.start_time, event.data.end_time);
            let lane = match tracks.is_collapsed(event_type) && !ends.is_empty() {
                true => Some(0),
                false => ends.iter().position(|end| *end <= start + OVERLAP_TOLERANCE),
            };
            let lane = lane.unwrap_or_else(|| {
                lanes.push(Lane { event_type, lane: ends.len() });
                ends.push(0.0);
                ends.len() - 1
            });
            // An event takes up at least a frame, however short it is
            ends[lane] = end.max(start + frame);
            placed.push(Placed { event, row: (first + lane) as u32 });
        }
    }
    (lanes, placed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(uid: u32, event_type: i32, start: f32, end: f32) -> Event {
        Event::new(uid, None, tae::Event::new(start, end, event_type, 0, Vec::new()))
    }

    fn rows(events: &[Event], tracks: &Tracks) -> Vec<(u32, u32)> {
        layout(events, tracks, FRAME_DURATION).1.iter().map(|placed| (placed.event.uid, placed.row)).collect()
    }

    #[test]
    fn events_that_overlap_get_rows_of_their_own() {
        let events = [
            event(1, 5, 0.0, 1.0),
            event(2, 1, 0.5, 0.5),
            event(3, 5, 0.5, 2.0),
            event(4, 5, 0.9995, 1.5),
            event(5, 1, 0.51, 0.6),
        ];
        let mut tracks = Tracks::default();
        // The second of type 1 begins within the frame that the first takes up
        assert_eq!(rows(&events, &tracks), [(2, 0), (5, 1), (1, 2), (3, 3), (4, 2)]);
        tracks.collapse(5, true);
        assert_eq!(rows(&events, &tracks), [(2, 0), (5, 1), (1, 2), (3, 2), (4, 2)]);
        tracks.hide(1);
        assert_eq!(rows(&events, &tracks), [(1, 0), (3, 0), (4, 0)]);
        assert_eq!(layout(&events, &tracks, FRAME_DURATION).0.len(), 1);
    }
}
