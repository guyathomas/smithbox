//! What is done to events in the graph.

use sb_contract::list::SelectMode;
use sb_contract::timeline::{Drag, ItemId, Picked};
use sb_contract::{AppError, Changes, Part, Project, Result};
use sb_scripts::tae;
use sb_settings::Settings;
use serde::Deserialize;
use ts_rs::TS;

use super::layout::{shown, Shown};
use super::TrackChange;
use crate::tae_data::{Event, TimeActAssets};
use crate::tae_edit::actions::{AddEvents, EditEvents, NewEvent};

use crate::tae_edit::{run, TimeActViews};

/// How many frames a new event lasts.
const NEW_EVENT_FRAMES: f32 = 10.0;

/// The events that were copied last. They can go into any animation of the project.
#[derive(Debug)]
pub struct CopiedEvents(Vec<tae::Event>);
impl Part for CopiedEvents {}

impl CopiedEvents {
    pub fn get(project: &Project) -> &[tae::Event] {
        project.parts.get::<Self>().map_or(&[], |copied| &copied.0)
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PickEvents {
    pub view: u32,
    pub pick: Picked,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct DragEvents {
    pub view: u32,
    /// The animation that the drag began in.
    pub animation: u32,
    pub drag: Drag,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreateEvent {
    pub view: u32,
    pub event_type: i32,
    pub frame: f64,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct PasteEvents {
    pub view: u32,
    /// Where the first of them begins.
    pub frame: f64,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ChangeTracks {
    pub view: u32,
    pub change: TrackChange,
}

fn uid(id: &ItemId) -> Option<u32> {
    match id {
        ItemId::Number(id) => Some(*id),
        ItemId::Text(_) => None,
    }
}

/// The animation whose events can be edited here. Those of an imported one are edited where they are.
fn own(project: &Project, view: u32) -> Result<Option<Shown<'_>>> {
    Ok(shown(project, view)?.filter(|shown| shown.import.is_none()))
}

pub(super) fn pick(project: &mut Project, args: PickEvents) -> Result<()> {
    let Some(shown) = own(project, args.view)? else { return Ok(()) };
    let (events, mode) = match &args.pick {
        Picked::None => (Vec::new(), SelectMode::Replace),
        Picked::Only { id } => (uid(id).into_iter().collect(), SelectMode::Replace),
        Picked::Toggle { id } => (uid(id).into_iter().collect(), SelectMode::Toggle),
        Picked::Add { id } => (uid(id).into_iter().collect(), SelectMode::Add),
        Picked::Box { rows, span, add } => {
            let (_, placed) = shown.layout();
            let is_in = |event: &tae::Event| {
                let end = (!event.is_infinite_end()).then(|| shown.frames(event.end_time));
                span.takes_bar(shown.frames(event.start_time), end)
            };
            let taken = placed.iter().filter(|placed| (rows.0..=rows.1).contains(&placed.row));
            let taken = taken.filter(|placed| is_in(&placed.event.data)).map(|placed| placed.event.uid).collect();
            (taken, if *add { SelectMode::Add } else { SelectMode::Replace })
        }
    };
    TimeActViews::select_events(project, args.view, &events, mode)
}

pub(super) fn select_all(project: &mut Project, view: u32) -> Result<()> {
    let Some(shown) = own(project, view)? else { return Ok(()) };
    let events: Vec<_> = shown.layout().1.iter().map(|placed| placed.event.uid).collect();
    TimeActViews::select_events(project, view, &events, SelectMode::Replace)
}

/// The selected events, in the order they were selected.
fn selected<'a>(shown: &'a Shown<'a>) -> impl Iterator<Item = &'a Event> {
    shown.view.events().iter().filter_map(|event| shown.animation.event(*event))
}

pub(super) fn drag(project: &mut Project, args: DragEvents) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let Some(shown) = own(project, args.view)? else { return Ok(None) };
        // The press can have been refused, and then something else is selected
        let is_dragged = |id| uid(id).is_some_and(|id| shown.view.events().contains(&id));
        if shown.animation.uid != args.animation || !is_dragged(args.drag.id()) {
            return Ok(None);
        }
        let first = shown.extent(&project.shared.get::<Settings>()).0 as f32 * shown.frame;
        let events: Vec<_> = selected(&shown).collect();
        let times = dragged(&events, &args.drag, first, shown.frame)?;
        EditEvents::times(project, args.view, &times)
    })
}

/// The times that events get. None is dragged to before `first`, where the graph begins.
fn dragged(events: &[&Event], drag: &Drag, first: f32, frame: f32) -> Result<Vec<(u32, f32, f32)>> {
    let time = |by: f64| by as f32 * frame;
    let events = events.iter().map(|event| (event.uid, &event.data));
    // One can be there already, when those frames are hidden
    let least = |event: &tae::Event| first.min(event.start_time);
    Ok(match drag {
        Drag::Move { by, .. } => {
            // They stop as one, and so keep their distances
            let by = events.clone().fold(time(*by), |by, (_, event)| by.max(least(event) - event.start_time));
            events.map(|(uid, event)| moved(uid, event, by)).collect()
        }
        Drag::Start { by, .. } => events
            .map(|(uid, event)| {
                let least = least(event);
                let most = (event.end_time - frame).max(least);
                (uid, (event.start_time + time(*by)).max(least).min(most), event.end_time)
            })
            .collect(),
        Drag::End { by, .. } => events
            .filter(|(_, event)| !event.is_infinite_end())
            .map(|(uid, event)| (uid, event.start_time, (event.end_time + time(*by)).max(event.start_time + frame)))
            .collect(),
        Drag::Scale { .. } => return Err(AppError::unsupported("Events can't be scaled")),
    })
}

/// An end that stands for that of the animation stays, or the event would stop before it.
fn moved(uid: u32, event: &tae::Event, by: f32) -> (u32, f32, f32) {
    let end = if event.is_infinite_end() { event.end_time } else { event.end_time + by };
    (uid, event.start_time + by, end)
}

pub(super) fn create(project: &mut Project, args: CreateEvent) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let Some(shown) = own(project, args.view)? else { return Ok(None) };
        let def = project.parts.get::<TimeActAssets>()?.def(&shown.source.name);
        let layout = def.and_then(|def| def.event(args.event_type));
        let layout = layout.ok_or_else(|| AppError::not_found(format!("Unknown event {}", args.event_type)))?;
        let start = args.frame as f32 * shown.frame;
        // What this field means isn't known. The type may have a value elsewhere in the animation
        let same = shown.animation.events.iter().find(|event| event.data.event_type == args.event_type);
        let unk04 = same.map_or(0, |event| event.data.unk04);
        let bytes = layout.default_bytes(shown.entry.big_endian())?;
        let end = start + NEW_EVENT_FRAMES * shown.frame;
        let event = tae::Event::new(start, end, args.event_type, unk04, bytes);
        AddEvents::new(project, args.view, vec![NewEvent { animation: shown.animation.uid, event }])
    })
}

fn copies(animation: u32, events: &[tae::Event], by: f32) -> Vec<NewEvent> {
    let copy = |event: &tae::Event| {
        let (_, start_time, end_time) = moved(0, event, by);
        NewEvent { animation, event: tae::Event { start_time, end_time, ..event.clone() } }
    };
    events.iter().map(copy).collect()
}

pub(super) fn duplicate(project: &mut Project, view: u32) -> Result<Option<Changes>> {
    run(project, view, |project| {
        let Some(shown) = own(project, view)? else { return Ok(None) };
        let events: Vec<_> = selected(&shown).map(|event| event.data.clone()).collect();
        AddEvents::new(project, view, copies(shown.animation.uid, &events, 0.0))
    })
}

/// Later edits of the events don't change the copies. Nothing selected leaves what was copied before.
pub(super) fn copy(project: &mut Project, view: u32) -> Result<()> {
    let Some(shown) = own(project, view)? else { return Ok(()) };
    let copied: Vec<_> = selected(&shown).map(|event| event.data.clone()).collect();
    if copied.is_empty() {
        return Ok(());
    }
    project.parts.insert(CopiedEvents(copied));
    TimeActViews::tell_all(project)
}

pub(super) fn paste(project: &mut Project, args: PasteEvents) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let copied = CopiedEvents::get(project);
        let Some(shown) = own(project, args.view)?.filter(|_| !copied.is_empty()) else { return Ok(None) };
        let first = copied.iter().map(|event| event.start_time).fold(f32::INFINITY, f32::min);
        let by = args.frame as f32 * shown.frame - first;
        AddEvents::new(project, args.view, copies(shown.animation.uid, copied, by))
    })
}

pub(super) fn change_tracks(project: &mut Project, args: ChangeTracks) -> Result<()> {
    if let TrackChange::Select { event_type } = args.change {
        let Some(shown) = own(project, args.view)? else { return Ok(()) };
        let of_type = |event: &&Event| event.data.event_type == event_type;
        let placed = shown.layout().1;
        let events: Vec<_> = placed.iter().map(|placed| placed.event).filter(of_type).map(|event| event.uid).collect();
        return TimeActViews::select_events(project, args.view, &events, SelectMode::Replace);
    }
    TimeActViews::change_tracks(project, args.view, |tracks| match args.change {
        TrackChange::Select { .. } => {}
        TrackChange::Collapse { event_type, collapsed } => tracks.collapse(event_type, collapsed),
        TrackChange::Hide { event_type } => tracks.hide(event_type),
        TrackChange::Only { event_type } => tracks.show_only(event_type),
        TrackChange::ShowAll => tracks.show_all(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = crate::tae_edit::numbers::FRAME_DURATION;

    fn event(uid: u32, start: f32, end: f32) -> Event {
        Event::new(uid, None, tae::Event::new(start * FRAME, end, 1, 0, Vec::new()))
    }

    #[test]
    fn dragging_uses_the_clip_frame_duration() {
        let event = event(9, 0., 1.);
        let frame = 1. / 60.;
        let moved = dragged(&[&event], &Drag::Move { id: ItemId::Number(9), by: 15., copy: false }, 0., frame).unwrap();
        assert_eq!(moved, [(9, 0.25, 1.25)]);
    }

    fn times(events: &[Event], drag: &Drag, first: f32) -> Vec<(i32, i32)> {
        let times = dragged(&events.iter().collect::<Vec<_>>(), drag, first * FRAME, FRAME).unwrap();
        let frames = |time| super::super::layout::frames(time, FRAME);
        times.iter().map(|(_, start, end)| (frames(*start).round() as i32, frames(*end).round() as i32)).collect()
    }

    /// 100 s is what an end without one is stored as.
    #[test]
    fn a_drag_keeps_to_the_graph() {
        let events = [event(1, 3.0, 8.0 * FRAME), event(2, 10.0, 100.0)];
        let id = || ItemId::Number(1);
        assert_eq!(times(&events, &Drag::Move { id: id(), by: -9.0, copy: false }, 0.0), [(0, 5), (7, 3000)]);
        assert_eq!(times(&events, &Drag::Move { id: id(), by: 2.0, copy: false }, 0.0), [(5, 10), (12, 3000)]);
        // Each stops by itself, a frame before its end
        assert_eq!(times(&events, &Drag::Start { id: id(), by: 9.0 }, 0.0), [(7, 8), (19, 3000)]);
        assert_eq!(times(&events, &Drag::Start { id: id(), by: -9.0 }, 0.0), [(0, 8), (1, 3000)]);
        assert_eq!(times(&events, &Drag::End { id: id(), by: -9.0 }, 0.0), [(3, 4)]);
        // One that begins before the graph does isn't moved into it
        assert_eq!(times(&events[..1], &Drag::Move { id: id(), by: -1.0, copy: false }, 5.0), [(3, 8)]);
    }
}
