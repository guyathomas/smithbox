//! Adding, copying and deleting events, and what the files of the games keep to:
//!
//! - The numbers of the events are unique in a file. A new event gets the highest one plus 1.
//! - `unk18` and `unk1c` are mostly the event's duration or 101. When they were the duration, they stay that.
//! - A new event gets a timeline of its own at the end of the cut. A deleted one leaves its timeline, which the games' files
//!   have too.

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_io::Vector3;
use sb_scripts::mqb;

use super::content::{Content, Cut, Event, Link, NewId, Resource, Timeline};
use super::resource_types::{ANIMATION, OFFSET};

pub(crate) fn gone() -> AppError {
    AppError::not_found("It isn't in the cutscene any more")
}

/// Sets the duration, and with it what has the same value.
pub fn set_duration(event: &mut mqb::Event, duration: i32) {
    for follows in [&mut event.unk18, &mut event.unk1c] {
        if *follows == event.duration {
            *follows = duration;
        }
    }
    event.duration = duration;
}

/// What a new event is made of.
#[derive(Debug, Clone)]
pub struct NewEvent {
    /// Its number is a new one.
    pub data: mqb::Event,
    pub resource: NewResource,
    /// The timeline that its own is under.
    pub parent: Link,
    /// Of its timeline.
    pub parameters: Vec<mqb::Parameter>,
}

/// What an event is of.
#[derive(Debug, Clone)]
pub enum NewResource {
    /// One that is there.
    Existing(Link),
    New {
        data: mqb::Resource,
        parent: Link,
    },
}

/// Adds an event. The answer is its id.
pub fn add_event(content: &mut Content, cut: u32, new: NewEvent, new_id: NewId) -> Result<u32> {
    let number = content.next_event_number();
    let resource = match new.resource {
        NewResource::Existing(resource) => resource,
        NewResource::New { data, parent } => {
            let id = new_id();
            content.resources.push(Arc::new(Resource { id, parent, data }));
            Link::To(id)
        }
    };
    let id = new_id();
    let event = Arc::new(Event { id, resource, data: mqb::Event { id: number, ..new.data } });
    let timeline = Timeline { id: new_id(), parent: new.parent, parameters: new.parameters, events: vec![event] };
    content.cut_mut(cut).ok_or_else(gone)?.timelines.push(Arc::new(timeline));
    Ok(id)
}

/// Copies an event into a timeline of its own under the same parent. With `copies_resource` it also gets a copy of its
/// resource, so that a second subtitle or light can be another one.
pub fn duplicate_event(content: &mut Content, event: u32, copies_resource: bool, new_id: NewId) -> Result<u32> {
    let cut = content.cut_of(event).ok_or_else(gone)?;
    let timeline = cut.timeline_of(event).ok_or_else(gone)?;
    let source = cut.event(event).ok_or_else(gone)?;
    let resource = match content.resource_of(source).filter(|_| copies_resource) {
        Some(resource) => {
            let mut data = resource.data.clone();
            data.name = unique_name(content, &data.name);
            NewResource::New { data, parent: resource.parent }
        }
        None => NewResource::Existing(source.resource),
    };
    let (parent, parameters) = (timeline.parent, timeline.parameters.clone());
    let new = NewEvent { data: source.data.clone(), resource, parent, parameters };
    add_event(content, cut.id, new, new_id)
}

/// Takes an event out of its timeline.
pub fn delete_event(content: &mut Content, event: u32) -> Result<()> {
    let timeline = content.timeline_mut(event).ok_or_else(gone)?;
    timeline.events.retain(|other| other.id != event);
    Ok(())
}

/// A name that no resource has: this one, or with `_2`, `_3`... in place of the number at its end.
pub fn unique_name(content: &Content, name: &str) -> String {
    let names: HashSet<_> = content.resources.iter().map(|resource| &*resource.data.name).collect();
    if !names.contains(name) {
        return name.to_owned();
    }
    let numbered = name.rsplit_once('_').filter(|(stem, end)| !stem.is_empty() && end.trim().parse::<i32>().is_ok());
    let stem = numbered.map_or(name, |(stem, _)| stem);
    let mut names_with_number = (2..).map(|number: u64| format!("{stem}_{number}"));
    names_with_number.find(|name| !names.contains(&**name)).unwrap_or_default()
}

/// The timelines of a cut's animations that have no `offset.sib` above them, so that they are at the origin of the world.
pub fn unplaced_animations(content: &Content, cut: &Cut) -> Vec<u32> {
    let has = |timeline: &Timeline, kind| timeline.events.iter().any(|event| content.is_kind(event, kind));
    let is_unplaced = |timeline: &&Arc<Timeline>| {
        has(timeline, ANIMATION) && !cut.parent_of(timeline).is_some_and(|parent| has(parent, OFFSET))
    };
    cut.timelines.iter().filter(is_unplaced).map(|timeline| timeline.id).collect()
}

/// Gives every animation without an `offset.sib` one, as the games' files have them: a timeline before that of the animation,
/// with a key at the first and one at the last frame. They are at the origin, so nothing moves yet. `false` when there was
/// nothing to do.
pub fn add_offsets(content: &mut Content, cut: u32, new_id: NewId) -> Result<bool> {
    let source = content.cut(cut).ok_or_else(gone)?.clone();
    let unplaced = unplaced_animations(content, &source);
    let mut number = content.next_event_number();
    let mut timelines = Vec::with_capacity(source.timelines.len() + unplaced.len());
    let mut resources = Vec::new();
    for timeline in &source.timelines {
        let animation = timeline.events.iter().find(|event| content.is_kind(event, ANIMATION));
        let Some(animation) = animation.filter(|_| unplaced.contains(&timeline.id)) else {
            timelines.push(timeline.clone());
            continue;
        };
        let (start, duration) = (animation.data.start_frame, animation.data.duration.max(1));
        let resource = Resource {
            id: new_id(),
            parent: Link::NONE,
            data: mqb::Resource {
                name: "offset.sib".to_owned(),
                parent_index: -1,
                r#type: OFFSET,
                parameters: Vec::new(),
                path: Some(String::new()),
            },
        };
        let key = |frame: i32| mqb::Transform { frame: frame as f32, scale: Vector3::ONE, ..Default::default() };
        let data = mqb::Event {
            id: number,
            resource_index: -1,
            start_frame: start,
            duration,
            unk18: duration,
            unk1c: duration,
            transforms: vec![key(start), key(start.saturating_add(duration - 1))],
            ..Default::default()
        };
        number = number.saturating_add(1);
        let event = Event { id: new_id(), resource: Link::To(resource.id), data };
        resources.push(Arc::new(resource));
        let events = vec![Arc::new(event)];
        // One that isn't there becomes none, as the others that move do in C#
        let parent = timeline.parent.id().map_or(Link::NONE, Link::To);
        let offset = Timeline { id: new_id(), parent, parameters: Vec::new(), events };
        timelines.push(Arc::new(Timeline { parent: Link::To(offset.id), ..Timeline::clone(timeline) }));
        timelines.insert(timelines.len() - 1, Arc::new(offset));
    }
    content.resources.extend(resources);
    content.cut_mut(cut).ok_or_else(gone)?.timelines = timelines;
    Ok(!unplaced.is_empty())
}
