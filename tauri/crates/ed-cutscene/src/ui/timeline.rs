//! The events of the cut that a view shows over its frames (`CutsceneTimelineView.cs`), for the timeline of the page.

use std::collections::{HashMap, HashSet};

use sb_contract::timeline::{Bar, Drag, Edit, Empty, ItemId, Picked, Row};
use sb_contract::{AppError, Changes, DocId, Project, Registry, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::scene::Scene;
use super::views::{changes, edit_cut, CutsceneViews, OfView, Shown};
use super::{no_cut, words};
use crate::core::bank::CutsceneBank;
use crate::core::camera::Axes;
use crate::core::events::{add_event, delete_event, duplicate_event, set_duration, unique_name, NewEvent, NewResource};
use crate::core::resource_types::{can_template, name_key, CAMERA};
use crate::core::{Cut, Link, Timeline};

pub(super) fn register(r: &mut Registry) {
    r.query("cutscene/timeline", timeline);
    r.edit("cutscene/timeline/pick", pick);
    r.edit("cutscene/timeline/drag", drag);
    r.query("cutscene/templates", templates);
    r.edit("cutscene/events/add", add);
    r.edit("cutscene/events/duplicate", |project, args: DuplicateEvent| {
        let name = match args.with_resource {
            true => "CUTSCENE_Timeline_Duplicate_New_Resource",
            false => "CUTSCENE_Timeline_Duplicate",
        };
        let made = edit_cut(project, args.view, name, |content, new_id, _| {
            let resource = content.cut_of(args.event).and_then(|cut| content.resource_of(cut.event(args.event)?));
            // Models, cameras and animations need the clips of the cut
            if args.with_resource && !resource.is_some_and(|resource| can_template(resource.kind())) {
                return Err(AppError::refused("A resource of this type can't be copied"));
            }
            duplicate_event(content, args.event, args.with_resource, new_id)
        })?;
        select_made(project, args.view, made)
    });
    r.edit("cutscene/events/delete", |project, args: OfEvent| {
        let delete = |content: &mut crate::core::Content, _: crate::core::NewId, _| delete_event(content, args.event);
        edit_cut(project, args.view, "CUTSCENE_Timeline_Delete", delete).map(changes)
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfCutsceneEvent")]
pub struct OfEvent {
    pub view: u32,
    pub event: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "DuplicateCutsceneEvent")]
pub struct DuplicateEvent {
    pub view: u32,
    pub event: u32,
    /// With a resource of its own.
    pub with_resource: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PickCutsceneEvent")]
pub struct PickEvent {
    pub view: u32,
    pub pick: Picked,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DragCutsceneEvent")]
pub struct DragEvent {
    pub view: u32,
    /// The cut that the drag began in.
    pub cut: u32,
    pub drag: Drag,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AddCutsceneEvent")]
pub struct AddEvent {
    pub view: u32,
    /// The type of its resource, one of `cutscene/templates`.
    pub kind: i32,
    pub frame: i32,
    /// The timeline it goes under, or at the top of the cut.
    pub under: Option<u32>,
}

/// What the timeline of a view shows. It changes with every `view-changed` of the view, its `docs` and the settings of the
/// editor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutsceneTimeline {
    pub cut: Option<u32>,
    pub frames: i32,
    pub framerate: f32,
    pub rows: Vec<Row>,
    /// The id of each row's timeline.
    pub timelines: Vec<TimelineOfRow>,
    pub bars: Vec<Bar>,
    /// What each bar is.
    pub events: Vec<EventOfBar>,
    pub event: Option<u32>,
    /// The timeline of the selected event, which new events go under.
    pub timeline: Option<TimelineOfRow>,
    pub cameras: Vec<CameraOfCut>,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct TimelineOfRow {
    pub id: u32,
    /// Its number in the cut.
    pub place: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EventOfBar {
    pub id: u32,
    /// The ID that the game knows it by.
    pub number: i32,
    pub name: String,
    /// Whether it can be copied with its resource.
    pub can_copy: bool,
}

/// A camera for the readout of the playhead.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CameraOfCut {
    /// The id of its resource.
    pub camera: u32,
    pub name: String,
    /// The first frame of each of its events, and the one after the last. The first camera that has the playhead is shown, or else the first of all.
    pub spans: Vec<(i32, i32)>,
    /// The field of view in degrees at each frame, or none without one.
    pub fovs: Vec<Option<f32>>,
}

/// The name of a type of resources.
pub(super) fn type_name(project: &Project, kind: i32) -> String {
    match name_key(kind) {
        Some(key) => words(project, &key, &[]),
        None => words(project, "CUTSCENE_Type_Unknown", &[&kind]),
    }
}

/// The first frame of an event and the one after its last. It is always there for one.
pub(super) fn span(event: &crate::core::Event) -> (i32, i32) {
    let start = event.data.start_frame;
    (start, start.saturating_add(event.data.duration.max(1)))
}

fn color(kind: i32) -> &'static str {
    match kind {
        1 => "rgb(89 166 255 / 75%)",
        3 => "rgb(255 153 51 / 75%)",
        265 | 266 => "rgb(191 191 191 / 75%)",
        // Subtitles and films
        27 | 28 | 37 | 38 | 39 => "rgb(242 230 115 / 75%)",
        // Effects and sounds
        103 | 104 | 135 => "rgb(204 115 242 / 75%)",
        // Lights
        198 | 199 | 232 | 233 | 243 | 244 => "rgb(255 217 89 / 75%)",
        // Fades
        15..=17 => "rgb(140 140 140 / 75%)",
        _ => "rgb(115 204 140 / 75%)",
    }
}

/// The timelines with those under each after it, and how deep each is. Those that are under each other in a ring come last.
fn rows(cut: &Cut) -> Vec<(usize, u32)> {
    let places: HashMap<_, _> = cut.timelines.iter().zip(0..).map(|(timeline, place)| (timeline.id, place)).collect();
    let mut under: Vec<Vec<usize>> = vec![Vec::new(); cut.timelines.len()];
    let mut next = Vec::new();
    for (place, timeline) in cut.timelines.iter().enumerate() {
        match timeline.parent.id().and_then(|parent| places.get(&parent)).filter(|parent| **parent != place) {
            Some(parent) => under[*parent].push(place),
            None => next.push((place, 0)),
        }
    }
    next.reverse();
    let (mut rows, mut seen) = (Vec::new(), HashSet::new());
    let mut all = 0..cut.timelines.len();
    loop {
        while let Some((place, depth)) = next.pop() {
            if seen.insert(place) {
                rows.push((place, depth));
                next.extend(under[place].iter().rev().map(|place| (*place, depth + 1)));
            }
        }
        match all.find(|place| !seen.contains(place)) {
            Some(place) => next.push((place, 0)),
            None => return rows,
        }
    }
}

fn timeline(project: &Project, args: OfView) -> Result<CutsceneTimeline> {
    let empty = CutsceneTimeline { version: project.version(), ..CutsceneTimeline::default() };
    let Some((shown, scene)) = Scene::of_view(project, args.view)? else { return Ok(empty) };
    let (content, cut) = (shown.content, shown.cut);
    let axes = Axes::from_settings(&project.shared.get());
    let selected = shown.event().map(|event| event.id);
    let mut timeline = CutsceneTimeline {
        cut: Some(cut.id),
        frames: cut.frame_count(),
        framerate: content.framerate(),
        event: selected,
        docs: vec![shown.cutscene.doc],
        ..empty
    };
    let row_of = |place: usize| TimelineOfRow { id: cut.timelines[place].id, place };
    timeline.timeline = shown.timeline().and_then(|id| cut.timelines.iter().position(|of| of.id == id)).map(row_of);
    for ((place, depth), row) in rows(cut).into_iter().zip(0..) {
        let of: &Timeline = &cut.timelines[place];
        let first = of.events.first().and_then(|event| content.resource_of(event));
        let label = match first {
            Some(resource) => format!("{}  [{}]", resource.data.name, type_name(project, resource.kind())),
            None => words(project, "CUTSCENE_Timeline_Empty_Row", &[&place]),
        };
        timeline.rows.push(Row { id: format!("t{}", of.id), label, depth, empty: Empty::Scrub, ..Row::default() });
        timeline.timelines.push(row_of(place));
        for event in &of.events {
            let resource = content.resource_of(event);
            let kind = resource.map_or(0, |resource| resource.kind());
            let (start, end) = (event.data.start_frame, event.data.start_frame.saturating_add(event.data.duration));
            let name = resource.map_or("?", |resource| &resource.data.name).to_owned();
            let camera = resource.filter(|_| kind == CAMERA).and_then(|resource| scene.camera(resource.id));
            let keys = camera.filter(|camera| camera.plays_keys()).and_then(|camera| camera.keys);
            let keys = keys.map(|keys| keys.keys()).unwrap_or_default();
            timeline.bars.push(Bar {
                label: name.clone(),
                selected: selected == Some(event.id),
                primary: selected == Some(event.id),
                // As the start can't be dragged in C#: it isn't clear what the clips should do then
                edit: Edit { start: false, ..Edit::ALL },
                points: keys
                    .iter()
                    .map(|key| key.frame)
                    .filter(|at| (start..=end).contains(at))
                    .map(f64::from)
                    .collect(),
                ..Bar::new(event.id, row, f64::from(start), Some(f64::from(end)), color(kind))
            });
            timeline.events.push(EventOfBar {
                id: event.id,
                number: event.data.id,
                name,
                can_copy: resource.is_some() && can_template(kind),
            });
        }
    }
    timeline.cameras = scene
        .cameras
        .iter()
        .map(|camera| CameraOfCut {
            camera: camera.resource.id,
            name: camera.resource.data.name.clone(),
            spans: camera.events.iter().map(|event| span(event)).collect(),
            fovs: match camera.track {
                Some(_) => {
                    let fov = |frame: i32| camera.fov(frame as f32, &axes).map(f32::to_degrees);
                    (0..timeline.frames).map(fov).collect()
                }
                None => Vec::new(),
            },
        })
        .collect();
    Ok(timeline)
}

/// One event at a time is selected.
fn pick(project: &mut Project, args: PickEvent) -> Result<()> {
    match args.pick {
        Picked::Only { id: ItemId::Number(id) }
        | Picked::Toggle { id: ItemId::Number(id) }
        | Picked::Add { id: ItemId::Number(id) } => CutsceneViews::select_event(project, args.view, Some(id)),
        // A press beside the bars moves the playhead, and leaves what is selected
        _ => Ok(()),
    }
}

fn shown(project: &Project, view: u32) -> Result<Shown<'_>> {
    project.parts.get::<CutsceneViews>()?.get(view)?.shown(project.parts.get::<CutsceneBank>()?).ok_or_else(no_cut)
}

fn drag(project: &mut Project, args: DragEvent) -> Result<Option<Changes>> {
    let shown = shown(project, args.view)?;
    let Some(event) = shown.event().filter(|_| shown.cut.id == args.cut) else { return Ok(None) };
    // The press can have been refused, and then something else is selected
    if *args.drag.id() != ItemId::Number(event.id) {
        return Ok(None);
    }
    let id = event.id;
    let (name, by) = match args.drag {
        Drag::Move { by, .. } => ("CUTSCENE_Properties_Start", by),
        Drag::End { by, .. } => ("CUTSCENE_Properties_Duration", by),
        _ => return Err(AppError::unsupported("An event can be moved and its end dragged")),
    };
    let edited = edit_cut(project, args.view, name, |content, _, _| {
        let event = &mut content.event_mut(id).ok_or_else(no_cut)?.data;
        let by = by.round() as i32;
        match args.drag {
            Drag::Move { .. } => event.start_frame = event.start_frame.saturating_add(by).max(0),
            _ => set_duration(event, event.duration.saturating_add(by).max(1)),
        }
        Ok(())
    });
    edited.map(changes)
}

/// The types that an event can be made of.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EventTemplates {
    /// Before that `cutscene/templates/read` has to read the cutscenes.
    pub is_read: bool,
    pub templates: Vec<EventTemplateInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct EventTemplateInfo {
    pub kind: i32,
    pub name: String,
    /// Which event it is like.
    pub help: String,
}

fn templates(project: &Project, (): ()) -> Result<EventTemplates> {
    let Some(index) = project.parts.get::<CutsceneViews>()?.index() else { return Ok(EventTemplates::default()) };
    let info = |template: &crate::core::bank::EventTemplate| {
        let count = template.event.parameters.len();
        let about = [&template.source as &dyn sb_settings::localization::Argument, &template.resource.name, &count];
        EventTemplateInfo {
            kind: template.kind,
            name: type_name(project, template.kind),
            help: words(project, "CUTSCENE_Timeline_Template_TT", &about),
        }
    };
    Ok(EventTemplates { is_read: true, templates: index.templates.iter().map(info).collect() })
}

/// The values of the template are those that the event begins with. It ends with the cut at the latest.
fn add(project: &mut Project, args: AddEvent) -> Result<Option<Changes>> {
    let index = project.parts.get::<CutsceneViews>()?.index().cloned();
    let template = index.as_ref().and_then(|index| index.templates.iter().find(|other| other.kind == args.kind));
    let missing = || AppError::not_found(words(project, "CUTSCENE_Timeline_Templates_None", &[]));
    let template = template.ok_or_else(missing)?.clone();
    let made = edit_cut(project, args.view, "CUTSCENE_Timeline_Add_Event", |content, new_id, cut| {
        let shown = content.cut(cut).ok_or_else(no_cut)?;
        let frames = shown.frame_count();
        let parent = args.under.filter(|under| shown.timeline(*under).is_some()).map_or(Link::NONE, Link::To);
        let (mut event, mut resource) = (template.event, template.resource);
        event.start_frame = args.frame.clamp(0, frames - 1);
        let duration = event.duration.clamp(1, (frames - event.start_frame).max(1));
        set_duration(&mut event, duration);
        resource.name = unique_name(content, &resource.name);
        let resource = NewResource::New { data: resource, parent: Link::NONE };
        let new = NewEvent { data: event, resource, parent, parameters: template.parameters };
        add_event(content, cut, new, new_id)
    })?;
    select_made(project, args.view, made)
}

/// Selects a new event.
pub(super) fn select_made(project: &mut Project, view: u32, made: Option<(u32, Changes)>) -> Result<Option<Changes>> {
    let Some((event, changes)) = made else { return Ok(None) };
    CutsceneViews::select_event(project, view, Some(event))?;
    Ok(Some(changes))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn rows_follow_their_parents() {
        let timeline = |id, parent| Arc::new(Timeline { id, parent, parameters: Vec::new(), events: Vec::new() });
        let timelines = vec![
            timeline(10, Link::NONE),
            // Under one that comes later
            timeline(11, Link::To(13)),
            timeline(12, Link::To(10)),
            timeline(13, Link::Index(99)),
            // A ring, and one under itself
            timeline(14, Link::To(15)),
            timeline(15, Link::To(14)),
            timeline(16, Link::To(16)),
        ];
        let cut = Cut { id: 1, name: String::new(), unk44: 0, duration: 1, timelines };
        assert_eq!(rows(&cut), [(0, 0), (2, 1), (3, 0), (1, 1), (6, 0), (4, 0), (5, 1)]);
    }
}
