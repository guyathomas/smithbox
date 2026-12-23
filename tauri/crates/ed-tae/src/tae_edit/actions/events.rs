use std::collections::BTreeMap;

use sb_contract::{Action, AppError, Changes, Description, Project, Result};
use sb_scripts::tae::{Event, ParamValue};

use super::{changed, compound, described, is_source_shown, revealing};
use crate::tae_data::{forced_bytes, TimeActAssets, TimeActBanks, TimeActDef};
use crate::tae_edit::{event_name, same_value, value_text, words};

/// A change to one event.
#[derive(Debug, Clone, PartialEq)]
pub struct EventEdit {
    pub event: u32,
    pub change: EventChange,
}

/// What an event has after a change.
#[derive(Debug, Clone, PartialEq)]
pub enum EventChange {
    /// 100 is an end that stands for an infinite one.
    Times {
        start: f32,
        end: f32,
    },
    Unk04(i32),
    /// The value of one parameter, as bytes at its place. The others stay, also when another view has changed them since.
    Parameter {
        at: usize,
        bytes: Vec<u8>,
        length: usize,
    },
    /// All parameters.
    Bytes(Vec<u8>),
    /// Everything but its type and group.
    Values(EventValues),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventValues {
    start: f32,
    end: f32,
    is_real_end: bool,
    unk04: i32,
    bytes: Vec<u8>,
}

impl From<&Event> for EventValues {
    fn from(event: &Event) -> Self {
        Self {
            start: event.start_time,
            end: event.end_time,
            is_real_end: event.read_end_time_as_placeholder_value,
            unk04: event.unk04,
            bytes: event.parameter_bytes.clone(),
        }
    }
}

impl EventChange {
    /// `None` when the event has no layout that fits, or its layout has no such parameter that can be changed.
    pub fn parameter(def: &TimeActDef, event: &Event, big_endian: bool, key: &str, value: ParamValue) -> Option<Self> {
        let (layout, mut values) = def.parameters(event, big_endian)?;
        *values.get_mut(key)? = value;
        let written = layout.write_parameters(&values, big_endian).ok()?;
        let at = layout.parameters.iter().take_while(|(other, _)| *other != key).map(|(_, p)| p.byte_count()).sum();
        let bytes = written.get(at..at + layout.parameters.get(key)?.byte_count())?.to_vec();
        Some(Self::Parameter { at, bytes, length: written.len().max(event.parameter_bytes.len()) })
    }

    /// Puts it into the event, and takes what was there before.
    fn swap(&mut self, event: &mut Event) {
        match self {
            Self::Times { start, end } => {
                std::mem::swap(start, &mut event.start_time);
                std::mem::swap(end, &mut event.end_time);
            }
            Self::Unk04(value) => std::mem::swap(value, &mut event.unk04),
            Self::Parameter { at, bytes, length } => {
                let old = &mut event.parameter_bytes;
                let (from, to, before) = (*at, *at + bytes.len(), old.len());
                old.resize(before.max(to), 0);
                old[from..to].swap_with_slice(bytes);
                // The layout can be longer than the event was. Only the zeros that were added for it are taken off again
                if old.len() < *length || old[*length..].iter().all(|byte| *byte == 0) {
                    old.resize(*length, 0);
                }
                *length = before;
            }
            Self::Bytes(bytes) => std::mem::swap(bytes, &mut event.parameter_bytes),
            Self::Values(values) => {
                std::mem::swap(&mut values.start, &mut event.start_time);
                std::mem::swap(&mut values.end, &mut event.end_time);
                std::mem::swap(&mut values.is_real_end, &mut event.read_end_time_as_placeholder_value);
                std::mem::swap(&mut values.unk04, &mut event.unk04);
                std::mem::swap(&mut values.bytes, &mut event.parameter_bytes);
            }
        }
    }
}

/// Changes events: their times and values, or puts them back as the game has them (`TimeActMoveEventAction`,
/// `TimeActSetParameterAction`, `TimeActSetParameterBytesAction`, `TimeActForceTemplateAction`, `TimeActRevertEventsAction`).
pub struct EditEvents {
    view: u32,
    /// By animation, in the order they were given. An undo goes through them from the end.
    edits: Vec<(u32, Vec<EventEdit>)>,
    description: Description,
}

impl EditEvents {
    /// `None` without edits.
    pub fn new(project: &Project, view: u32, edits: Vec<EventEdit>, description: Description) -> Result<Option<Self>> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let mut groups: Vec<(u32, Vec<EventEdit>)> = Vec::new();
        let mut places = BTreeMap::new();
        for edit in edits {
            let animation = banks.find_event(edit.event)?.2.uid;
            let at = *places.entry(animation).or_insert_with(|| {
                groups.push((animation, Vec::new()));
                groups.len() - 1
            });
            groups[at].1.push(edit);
        }
        Ok((!groups.is_empty()).then_some(Self { view, edits: groups, description }))
    }

    /// Edits with the name of each. Those of several events go into one step.
    fn named(project: &Project, view: u32, edits: Vec<(EventEdit, String)>) -> Result<Option<Self>> {
        let Some(first) = edits.first().map(|(_, name)| name.clone()) else { return Ok(None) };
        let name = compound(project, first, edits.len());
        let description = described(project, name, edits.iter().map(|(edit, _)| edit.event));
        Self::new(project, view, edits.into_iter().map(|(edit, _)| edit).collect(), description)
    }

    /// Moves events to these starts and ends, as in the graph and the properties. Those that are there stay.
    pub fn times(project: &Project, view: u32, times: &[(u32, f32, f32)]) -> Result<Option<Self>> {
        let edits = edits_of(project, times.iter().map(|(event, ..)| *event), |def, event, big_endian, n| {
            let (_, start, end) = times[n];
            let is_same = event.start_time == start && event.end_time == end;
            let name = || words(project, "TAE_History_Move_Event", &[&event_name(def, event, big_endian)]);
            Ok((!is_same).then(|| (EventChange::Times { start, end }, name())))
        })?;
        Self::named(project, view, edits)
    }

    pub fn unk04(project: &Project, view: u32, events: &[u32], value: i32) -> Result<Option<Self>> {
        let field = words(project, "TAE_PropertiesWindow_Unk04", &[]);
        let edits = edits_of(project, events.iter().copied(), |_, event, _, _| {
            let name = || words(project, "TAE_History_Set_Property", &[&field, &value]);
            Ok((event.unk04 != value).then(|| (EventChange::Unk04(value), name())))
        })?;
        Self::named(project, view, edits)
    }

    /// Sets a parameter of all events that have it, by its key in the layout.
    pub fn parameter(
        project: &Project,
        view: u32,
        events: &[u32],
        key: &str,
        value: &ParamValue,
    ) -> Result<Option<Self>> {
        let edits = edits_of(project, events.iter().copied(), |def, event, big_endian, _| {
            let Some((def, (_, values))) = def.and_then(|def| Some((def, def.parameters(event, big_endian)?))) else {
                return Ok(None);
            };
            if values.get(key).is_none_or(|old| same_value(old, value)) {
                return Ok(None);
            }
            let Some(change) = EventChange::parameter(def, event, big_endian, key, value.clone()) else {
                return Ok(None);
            };
            let name = event_name(Some(def), event, big_endian);
            Ok(Some((change, words(project, "TAE_History_Set_Parameter", &[&key, &name, &value_text(value)]))))
        })?;
        Self::named(project, view, edits)
    }

    /// Changes one byte or more of events without a layout that fits. All must have as many.
    pub fn bytes(project: &Project, view: u32, events: &[(u32, Vec<u8>)]) -> Result<Option<Self>> {
        let edits = edits_of(project, events.iter().map(|(event, _)| *event), |def, event, big_endian, n| {
            let bytes = &events[n].1;
            let name = || words(project, "TAE_History_Set_Bytes", &[&event_name(def, event, big_endian)]);
            Ok((event.parameter_bytes != *bytes).then(|| (EventChange::Bytes(bytes.clone()), name())))
        })?;
        Self::named(project, view, edits)
    }

    /// Puts the layout of its type on an event that it doesn't fit: the event gets the bytes that the layout writes, and what
    /// the layout doesn't keep is given up.
    pub fn force_layout(project: &Project, view: u32, event: u32) -> Result<Option<Self>> {
        let edits = edits_of(project, [event], |def, event, big_endian, _| {
            let layout = def.and_then(|def| def.event(event.event_type));
            let layout = layout.ok_or_else(|| {
                AppError::unsupported(words(project, "TAE_TemplateFit_No_Template", &[&event.event_type]))
            })?;
            let bytes = forced_bytes(event, layout, big_endian)?;
            let name = event_name(def, event, big_endian);
            let name = words(project, "TAE_History_Force_Template", &[&layout.name, &name]);
            Ok((event.parameter_bytes != bytes).then_some((EventChange::Bytes(bytes), name)))
        })?;
        Self::named(project, view, edits)
    }

    /// Puts events back as the game has them: these are its events. Their place and group stay.
    pub fn revert(project: &Project, view: u32, events: &[(u32, &Event)]) -> Result<Option<Self>> {
        let Some((first, _)) = events.first() else { return Ok(None) };
        let name = match events.len() {
            1 => {
                let names = edits_of(project, [*first], |def, event, big_endian, _| {
                    Ok(Some((EventChange::Unk04(0), event_name(def, event, big_endian))))
                })?;
                words(project, "TAE_History_Revert_Event", &[&names[0].1])
            }
            count => words(project, "TAE_History_Revert_Events", &[&count]),
        };
        let edit = |(event, vanilla): &(u32, &Event)| EventEdit {
            event: *event,
            change: EventChange::Values(EventValues::from(*vanilla)),
        };
        let description = described(project, name, events.iter().map(|(event, _)| *event));
        Self::new(project, view, events.iter().map(edit).collect(), description)
    }

    fn done(&self, project: &Project, redo: bool) -> Result<Changes> {
        let events = self.edits.iter().flat_map(|(_, edits)| edits).map(|edit| edit.event);
        let mut ids: Vec<_> = events.collect();
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(*id));
        let changes = changed(project, self.edits.iter().map(|(animation, _)| *animation), ids.clone())?;
        match &self.edits[..] {
            [(animation, _)] if redo || is_source_shown(project, self.view, *animation) => {
                Ok(revealing(changes, self.view, ids))
            }
            _ => Ok(changes),
        }
    }
}

/// An edit for each event that `edit` gives one for, with its name.
fn edits_of(
    project: &Project,
    events: impl IntoIterator<Item = u32>,
    edit: impl Fn(Option<&TimeActDef>, &Event, bool, usize) -> Result<Option<(EventChange, String)>>,
) -> Result<Vec<(EventEdit, String)>> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let assets = project.parts.get::<TimeActAssets>()?;
    let mut edits = Vec::new();
    for (n, uid) in events.into_iter().enumerate() {
        let (source, entry, _, event) = banks.find_event(uid)?;
        let def = assets.def(&source.name).map(|def| &**def);
        if let Some((change, name)) = edit(def, &event.data, entry.big_endian(), n)? {
            edits.push((EventEdit { event: uid, change }, name));
        }
    }
    Ok(edits)
}

impl Action for EditEvents {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (animation, edits) in &mut self.edits {
            banks.edit_animation(*animation, |animation| {
                edits.iter_mut().try_for_each(|edit| {
                    edit.change.swap(&mut animation.event(edit.event)?.data);
                    Ok(())
                })
            })?;
        }
        self.done(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (animation, edits) in self.edits.iter_mut().rev() {
            banks.edit_animation(*animation, |animation| {
                edits.iter_mut().rev().try_for_each(|edit| {
                    edit.change.swap(&mut animation.event(edit.event)?.data);
                    Ok(())
                })
            })?;
        }
        self.done(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
