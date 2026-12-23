use std::collections::BTreeMap;

use sb_contract::{Action, AppError, Changes, Description, Project, Result};
use sb_scripts::tae::{Event, ParamValue};

use super::{changed, compound, described, revealing_again};
use crate::tae_data::{forced_bytes, TimeActAssets, TimeActBanks, TimeActDef};
use crate::tae_edit::{event_label, event_name, same_value, value_text, words};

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

    /// What the event has now where this puts something else.
    fn before(&self, event: &Event) -> Self {
        match self {
            Self::Times { .. } => Self::Times { start: event.start_time, end: event.end_time },
            Self::Unk04(_) => Self::Unk04(event.unk04),
            Self::Parameter { at, bytes, .. } => {
                let old = event.parameter_bytes.iter().copied().chain(std::iter::repeat(0));
                let bytes = old.skip(*at).take(bytes.len()).collect();
                Self::Parameter { at: *at, bytes, length: event.parameter_bytes.len() }
            }
            Self::Bytes(_) => Self::Bytes(event.parameter_bytes.clone()),
            Self::Values(_) => Self::Values(EventValues::from(event)),
        }
    }

    fn put(&self, event: &mut Event) {
        match self {
            Self::Times { start, end } => (event.start_time, event.end_time) = (*start, *end),
            Self::Unk04(value) => event.unk04 = *value,
            Self::Parameter { at, bytes, length } => {
                let all = &mut event.parameter_bytes;
                all.resize(all.len().max(at + bytes.len()), 0);
                all[*at..at + bytes.len()].copy_from_slice(bytes);
                // The layout can be longer than the event was. Only the zeros that were added for it are taken off again
                if all.len() < *length || all[*length..].iter().all(|byte| *byte == 0) {
                    all.resize(*length, 0);
                }
            }
            Self::Bytes(bytes) => event.parameter_bytes.clone_from(bytes),
            Self::Values(values) => {
                (event.start_time, event.end_time) = (values.start, values.end);
                event.read_end_time_as_placeholder_value = values.is_real_end;
                event.unk04 = values.unk04;
                event.parameter_bytes.clone_from(&values.bytes);
            }
        }
    }
}

/// Changes events: their times and values, or puts them back as the game has them (`TimeActMoveEventAction`,
/// `TimeActSetParameterAction`, `TimeActSetParameterBytesAction`, `TimeActForceTemplateAction`, `TimeActRevertEventsAction`).
pub struct EditEvents {
    view: u32,
    /// By animation, in the order they were given. An undo goes through them from the end.
    edits: Vec<(u32, Vec<Edited>)>,
    description: Description,
}

struct Edited {
    edit: EventEdit,
    /// What the event had the first time. An undo gives it that, whatever another view did since.
    old: Option<EventChange>,
}

impl EditEvents {
    /// `None` without edits.
    pub fn new(project: &Project, view: u32, edits: Vec<EventEdit>, description: Description) -> Result<Option<Self>> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let mut groups: Vec<(u32, Vec<Edited>)> = Vec::new();
        let mut places = BTreeMap::new();
        for edit in edits {
            let animation = banks.find_event(edit.event)?.2.uid;
            let at = *places.entry(animation).or_insert_with(|| {
                groups.push((animation, Vec::new()));
                groups.len() - 1
            });
            groups[at].1.push(Edited { edit, old: None });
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
            let name = event_label(def, event.event_type);
            let name = words(project, "TAE_History_Force_Template", &[&layout.name, &name]);
            Ok((event.parameter_bytes != bytes).then_some((EventChange::Bytes(bytes), name)))
        })?;
        Self::named(project, view, edits)
    }

    /// Puts events back as the game has them: these are its events. Their place and group stay.
    pub fn revert(project: &Project, view: u32, events: &[(u32, &Event)]) -> Result<Option<Self>> {
        let name = match events {
            [] => return Ok(None),
            [(event, _)] => {
                let (source, entry, _, event) = project.parts.get::<TimeActBanks>()?.find_event(*event)?;
                let def = project.parts.get::<TimeActAssets>()?.def(&source.name).map(|def| &**def);
                words(project, "TAE_History_Revert_Event", &[&event_name(def, &event.data, entry.big_endian())])
            }
            _ => words(project, "TAE_History_Revert_Events", &[&events.len()]),
        };
        let edit = |(event, vanilla): &(u32, &Event)| EventEdit {
            event: *event,
            change: EventChange::Values(EventValues::from(*vanilla)),
        };
        let description = described(project, name, events.iter().map(|(event, _)| *event));
        Self::new(project, view, events.iter().map(edit).collect(), description)
    }

    /// How many changes there are.
    pub fn count(&self) -> usize {
        self.edits.iter().map(|(_, edits)| edits.len()).sum()
    }

    /// Goes to the first event when all are of one time act.
    fn done(&self, project: &Project, again: bool) -> Result<Changes> {
        let events = self.edits.iter().flat_map(|(_, edits)| edits).map(|edited| edited.edit.event);
        let mut ids: Vec<_> = events.collect();
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(*id));
        let first = ids[0];
        let animations = || self.edits.iter().map(|(animation, _)| *animation);
        let changes = changed(project, animations(), ids)?;
        let banks = project.parts.get::<TimeActBanks>()?;
        let entry = banks.entry_of(first)?;
        Ok(match animations().all(|animation| banks.entry_of(animation).is_ok_and(|other| other == entry)) {
            true => revealing_again(project, changes, self.view, vec![first], again),
            false => changes,
        })
    }
}

/// An edit for each event that `edit` gives one for, with its name. Events that are gone are left out.
fn edits_of(
    project: &Project,
    events: impl IntoIterator<Item = u32>,
    edit: impl Fn(Option<&TimeActDef>, &Event, bool, usize) -> Result<Option<(EventChange, String)>>,
) -> Result<Vec<(EventEdit, String)>> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let assets = project.parts.get::<TimeActAssets>()?;
    let mut edits = Vec::new();
    for (n, uid) in events.into_iter().enumerate() {
        let Ok((source, entry, _, event)) = banks.find_event(uid) else { continue };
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
                edits.iter_mut().try_for_each(|Edited { edit, old }| {
                    let event = &mut animation.event(edit.event)?.data;
                    old.get_or_insert_with(|| edit.change.before(event));
                    edit.change.put(event);
                    Ok(())
                })
            })?;
        }
        self.done(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (animation, edits) in self.edits.iter().rev() {
            banks.edit_animation(*animation, |animation| {
                edits.iter().rev().try_for_each(|Edited { edit, old }| {
                    let event = &mut animation.event(edit.event)?.data;
                    old.iter().for_each(|old| old.put(event));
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
