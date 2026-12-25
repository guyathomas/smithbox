//! The properties of the selected event, for the grid of `core-props` (`CutscenePropertiesView.cs`): the event, its resource
//! and its timeline, one after another. The view of a target has the search, which is for the parameters.
//!
//! Paths: `Start`, `event.3` for a parameter of the event, `resource.3`, `timeline.3`, `event.3/0` for a sequence of its
//! keys and `event.3/0/2` for one key. The part `cutscene/key` is a button of the page: with `"add"` it adds a key at the
//! playhead, and with `"delete"` it deletes the one of its row.

mod rows;
pub(super) mod values;

use std::sync::Arc;

use sb_contract::{Action, AppError, Changes, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow};
use sb_contract::{Registry, Result, Target};
use sb_scripts::mqb::{Parameter, Point, Sequence};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::views::changes;
use super::words;
use crate::core::bank::{self, Cutscene, CutsceneBank};
use crate::core::events::set_duration;
use crate::core::resource_types::can_template;
use crate::core::{Content, Cut, Event};

pub(super) const EVENT: &str = "cutscene/event";

/// What fits into the file.
const LONGEST_NAME: usize = 31;

pub(super) fn register(r: &mut Registry) {
    r.provider(EVENT, Arc::new(EventProvider));
    r.edit("cutscene/event/keys/add", add_key);
    r.edit("cutscene/event/keys/delete", delete_key);
}

/// What the button of the part `cutscene/key` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(rename = "CutsceneKeyButton")]
pub enum KeyButton {
    Add,
    Delete,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddCutsceneKey")]
pub struct AddKey {
    pub view: u32,
    pub event: u32,
    /// Of the row with the sequence.
    pub path: String,
    /// Of the cut.
    pub frame: i32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DeleteCutsceneKey")]
pub struct DeleteKey {
    pub view: u32,
    pub event: u32,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Event,
    Resource,
    Timeline,
}

impl Owner {
    const ALL: [(&'static str, Self); 3] =
        [("event", Self::Event), ("resource", Self::Resource), ("timeline", Self::Timeline)];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, owner)| *owner == self).map_or("", |(name, _)| name)
    }
}

/// Where a parameter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    owner: Owner,
    parameter: usize,
    sequence: Option<usize>,
    key: Option<usize>,
}

impl Place {
    fn parse(path: &str) -> Option<Self> {
        let (owner, rest) = path.split_once('.')?;
        let (_, owner) = *Owner::ALL.iter().find(|(name, _)| *name == owner)?;
        let mut numbers = rest.split('/').map(|number| number.parse::<usize>().ok());
        let mut next = || numbers.next().map_or(Some(None), |number| number.map(Some));
        let place = Self { owner, parameter: next()??, sequence: next()?, key: next()? };
        next()?.is_none().then_some(place)
    }
}

/// The parameters that a place is in.
fn parameters_mut(content: &mut Content, event: u32, owner: Owner) -> Result<&mut Vec<Parameter>> {
    Ok(match owner {
        Owner::Event => &mut content.event_mut(event).ok_or_else(gone)?.data.parameters,
        Owner::Timeline => &mut content.timeline_mut(event).ok_or_else(gone)?.parameters,
        Owner::Resource => {
            let resource = content.event_mut(event).and_then(|event| event.resource.id()).ok_or_else(gone)?;
            &mut content.resource_mut(resource).ok_or_else(gone)?.data.parameters
        }
    })
}

fn parameter_mut(content: &mut Content, event: u32, place: Place) -> Result<&mut Parameter> {
    parameters_mut(content, event, place.owner)?.get_mut(place.parameter).ok_or_else(gone)
}

fn sequence_mut(content: &mut Content, event: u32, place: Place) -> Result<&mut Sequence> {
    let parameter = parameter_mut(content, event, place)?;
    place.sequence.and_then(|sequence| parameter.sequences.get_mut(sequence)).ok_or_else(gone)
}

fn gone() -> AppError {
    AppError::not_found("The event isn't there any more")
}

/// An event with what it is in.
struct Found<'a> {
    cutscene: &'a Cutscene,
    content: &'a Content,
    cut: &'a Cut,
    event: &'a Event,
}

impl<'a> Found<'a> {
    fn new(project: &'a Project, event: u32) -> Result<Self> {
        let find = |cutscene: &'a Cutscene| {
            let content = cutscene.content()?;
            let cut = content.cut_of(event)?;
            Some(Self { cutscene, content, cut, event: cut.event(event)? })
        };
        project.parts.get::<CutsceneBank>()?.cutscenes().find_map(find).ok_or_else(gone)
    }

    fn of(project: &'a Project, target: &Target) -> Result<Self> {
        match target.objects[..] {
            [event] => Self::new(project, event),
            _ => Err(AppError::invalid("One is shown at a time")),
        }
    }
}

struct EventProvider;

impl PropertyProvider for EventProvider {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        rows::rows(project, &Found::of(project, target)?, target.view, open)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let found = Found::of(project, target)?;
        let (event, doc) = (found.event.id, found.cutscene.doc);
        let texts = project.shared.get::<Localization>();
        let path = edit.path();
        let run = |name: String, change: &dyn Fn(&mut Content) -> Result<()>| bank::prepare(project, doc, name, change);
        let run_named = |key: &str, change: &dyn Fn(&mut Content) -> Result<()>| run(words(project, key, &[]), change);

        if let Some(place) = Place::parse(path) {
            // The change is worked out on a copy, which the action gets if it is one
            let change = |content: &mut Content| {
                let parameter = parameter_mut(content, event, place)?;
                let Some(sequence) = place.sequence else {
                    let (parts, step) = (values::parts_of(&parameter.value), values::steps_of(&parameter.value));
                    for (part, value) in values::edited(&parts, step, edit, &texts)? {
                        values::put(&mut parameter.value, part, value);
                    }
                    return Ok(());
                };
                let sequence = parameter.sequences.get_mut(sequence);
                let key = sequence.zip(place.key).and_then(|(sequence, key)| sequence.points.get_mut(key));
                let key = key.ok_or_else(gone)?;
                for (part, value) in values::edited(&values::parts_of_key(key), Some(0.01), edit, &texts)? {
                    values::put_in_key(key, part, value);
                }
                Ok(())
            };
            let parameters = match place.owner {
                Owner::Event => Some(&found.event.data.parameters),
                Owner::Timeline => found.cut.timeline_of(event).map(|timeline| &timeline.parameters),
                Owner::Resource => found.content.resource_of(found.event).map(|resource| &resource.data.parameters),
            };
            let parameter = parameters.and_then(|parameters| parameters.get(place.parameter)).ok_or_else(gone)?;
            return run(parameter.name.clone(), &change);
        }

        let number = |now: i32| -> Result<Option<i32>> {
            let edited = values::edited(&[values::whole(now)], Some(1.0), edit, &texts)?;
            Ok(edited.first().and_then(|(_, value)| value.as_integer()).and_then(|value| value.try_into().ok()))
        };
        let now = &found.event.data;
        let event_mut = |content: &mut Content, change: &dyn Fn(&mut sb_scripts::mqb::Event)| {
            change(&mut content.event_mut(event).ok_or_else(gone)?.data);
            Ok(())
        };
        match path {
            rows::START => {
                let Some(start) = number(now.start_frame)? else { return Ok(None) };
                let set = |content: &mut Content| event_mut(content, &|event| event.start_frame = start.max(0));
                run_named("CUTSCENE_Properties_Start", &set)
            }
            rows::LENGTH => {
                let Some(length) = number(now.duration)? else { return Ok(None) };
                let set = |content: &mut Content| event_mut(content, &|event| set_duration(event, length.max(1)));
                run_named("CUTSCENE_Properties_Duration", &set)
            }
            rows::UNK18 => {
                let Some(value) = number(now.unk18)? else { return Ok(None) };
                let set =
                    |content: &mut Content| event_mut(content, &|event| (event.unk18, event.unk1c) = (value, value));
                run(rows::UNK18.to_owned(), &set)
            }
            rows::NAME => {
                let resource = found.content.resource_of(found.event).ok_or_else(gone)?;
                if !can_template(resource.kind()) {
                    return Err(AppError::refused("The Havok file knows this resource by its name"));
                }
                let edited = values::edited(&[values::text(&resource.data.name)], None, edit, &texts)?;
                let Some((_, sb_fields::Value::String(name))) = edited.into_iter().next() else { return Ok(None) };
                if name.encode_utf16().count() > LONGEST_NAME {
                    return Err(AppError::invalid(format!("The name can have {LONGEST_NAME} characters at most")));
                }
                let set = |content: &mut Content| {
                    content.resource_mut(resource.id).ok_or_else(gone)?.data.name.clone_from(&name);
                    Ok(())
                };
                run_named("CUTSCENE_Properties_Name", &set)
            }
            _ => Err(AppError::unsupported("This can't be changed")),
        }
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![Found::of(project, target)?.cutscene.doc])
    }
}

/// With the value of the key before it, counted from the start of the event.
fn add_key(project: &mut Project, args: AddKey) -> Result<Option<Changes>> {
    let place = Place::parse(&args.path).filter(|place| place.key.is_none()).ok_or_else(gone)?;
    let found = Found::new(project, args.event)?;
    // Only the keys of an event are counted from its start
    let start = if place.owner == Owner::Event { found.event.data.start_frame } else { 0 };
    let frame = args.frame.saturating_sub(start).max(0);
    let doc = found.cutscene.doc;
    let edited = bank::edit(project, args.view, doc, "CUTSCENE_Keys_Add", |content, _| {
        let points = &mut sequence_mut(content, args.event, place)?.points;
        let at = points.iter().filter(|key| key.unk08 <= frame).count();
        let before = points.iter().rfind(|key| key.unk08 <= frame).or(points.first()).ok_or_else(gone)?;
        let new = Point { unk08: frame, ..before.clone() };
        points.insert(at, new);
        Ok(())
    });
    edited.map(changes)
}

/// The last one stays.
fn delete_key(project: &mut Project, args: DeleteKey) -> Result<Option<Changes>> {
    let place = Place::parse(&args.path).ok_or_else(gone)?;
    let doc = Found::new(project, args.event)?.cutscene.doc;
    let edited = bank::edit(project, args.view, doc, "CUTSCENE_Keys_Delete", |content, _| {
        let points = &mut sequence_mut(content, args.event, place)?.points;
        let key = place.key.filter(|key| *key < points.len()).ok_or_else(gone)?;
        if points.len() < 2 {
            return Err(AppError::refused("A sequence keeps at least one key"));
        }
        points.remove(key);
        Ok(())
    });
    edited.map(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        let place = |owner, parameter, sequence, key| Some(Place { owner, parameter, sequence, key });
        assert_eq!(Place::parse("event.3"), place(Owner::Event, 3, None, None));
        assert_eq!(Place::parse("timeline.0/1"), place(Owner::Timeline, 0, Some(1), None));
        assert_eq!(Place::parse("resource.0/1/2"), place(Owner::Resource, 0, Some(1), Some(2)));
        for wrong in ["Start", "event", "event.x", "other.1", "event.1/x", "event.1/2/3/4"] {
            assert_eq!(Place::parse(wrong), None, "{wrong}");
        }
    }
}
