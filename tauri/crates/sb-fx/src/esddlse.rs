//! The state machines of Demon's Souls. Extension: .esd. Other games' ESDs are `sb_scripts::Esd`.
//!
//! The file is a stream of objects, big-endian. A pointer is the number of a class and an object ID, 0 for none. The
//! object itself follows where its ID appears first. What transitions and host events lead to comes after everything
//! else, in the order of the IDs.
//!
//! The older versions 2.0 and 2.1, which only files the game doesn't load have, aren't supported. Neither are files where
//! a list has a pointer to nothing, or that use a map twice.

use crate::ffxdlse::{count, stored_count};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::ops::Bound::{Excluded, Unbounded};

/// The most arguments a command can have.
pub const MAX_EVENT_ARGS: usize = 6;

/// Objects can be used in several places, so they refer to each other by their place in the lists here. Only those a
/// map leads to are written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EsdDlse {
    /// Unknown; about 1.27 times the file size, so perhaps the size in memory.
    pub header_a: u32,
    /// Unknown. Not a hash: files that are otherwise the same have different ones.
    pub tail_value: [u8; 8],
    /// The state machines.
    pub maps: Vec<Map>,
    pub states: Vec<MapState>,
    pub transitions: Vec<Transition>,
    pub events: Vec<Event>,
}

/// The place of a state in `EsdDlse::states`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StateId(pub usize);

/// The place of a transition in `EsdDlse::transitions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TransitionId(pub usize);

/// The place of an event in `EsdDlse::events`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventId(pub usize);

/// A state machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Map {
    pub id: i32,
    /// The state it starts in. In the original files, it is the first of `states`.
    pub initial: Option<StateId>,
    pub states: Vec<StateId>,
    /// Every transition: first those of the states, then the subconditions.
    pub transitions: Vec<TransitionId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapState {
    pub id: i32,
    /// In the order they are checked.
    pub transitions: Vec<TransitionId>,
    /// Commands to be run when the state is entered.
    pub entry_events: Vec<EventId>,
    /// Commands to be run when the state is left.
    pub exit_events: Vec<EventId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transition {
    /// Bytecode that determines whether the transition is taken.
    pub evaluator: Vec<u8>,
    /// Commands to be run when the transition is taken, or the host events that list its subconditions.
    pub pass_events: Vec<EventId>,
    /// The state to enter, or the first subcondition.
    pub target: Option<Target>,
}

/// What a transition or host event leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    State(StateId),
    /// A subcondition.
    Transition(TransitionId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    External(ExternalEvent),
    Host(HostEvent),
}

/// A command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalEvent {
    pub command_id: i32,
    /// Bytecode for each argument, of which there can be `MAX_EVENT_ARGS`.
    pub args: Vec<Vec<u8>>,
}

/// Links subconditions. A transition's own target is the first one, and each of its host events leads to the next.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostEvent {
    /// None ends the list.
    pub target: Option<Target>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Project,
    Vector,
    Map,
    State,
    Transition,
    Buffer,
    HostEvent,
    Event,
}

/// In the order files list them.
const CLASSES: [Class; 8] = [
    Class::Project,
    Class::Vector,
    Class::Map,
    Class::State,
    Class::Transition,
    Class::Buffer,
    Class::HostEvent,
    Class::Event,
];

impl Class {
    fn name(self) -> &'static str {
        match self {
            Self::Project => "EzStateProject",
            Self::Vector => "DLVector",
            Self::Map => "EzStateMap",
            Self::State => "EzStateMapState",
            Self::Transition => "EzStateTransition",
            Self::Buffer => "buffer",
            Self::HostEvent => "EzStateTransitionHostEvent",
            Self::Event => "EzStateExternalEventT<ES_EVENT_PARAM_NUM_6>",
        }
    }

    /// Vectors and buffers have none in the file.
    fn version(self) -> i32 {
        match self {
            Self::Transition => 3,
            Self::HostEvent => 1,
            _ => 2,
        }
    }
}

/// An object that has an ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Object {
    Map,
    State(StateId),
    Transition(TransitionId),
    Event(EventId),
}

/// An object whose target is listed at the end.
#[derive(Debug, Clone, Copy)]
enum Owner {
    Transition(TransitionId),
    HostEvent(EventId),
}

impl SoulsFile for EsdDlse {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.get_ascii_len(0, 4)? == "DLSE" && br.get_bytes(4, 4)? == [0, 2, 0, 3])
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = true;
        br.assert_ascii(&["DLSE"])?;
        br.assert_u16(&[2])?;
        let minor = br.read_u16()?;
        if minor != 3 {
            return Err(Error::unsupported(format!("DLSE ESD version 2.{minor} isn't supported, only 2.3")));
        }
        let header_a = br.read_u32()?;
        // The numbers of owners and IDs, which are counted again when writing
        br.read_u32()?;
        br.read_u32()?;
        let class_count = br.read_u16()?;
        let mut classes = Vec::new();
        for _ in 0..class_count {
            let length = count(br.read_i32()?)?;
            let name = br.read_ascii_len(length)?;
            // Others can be listed, but not used
            classes.push(CLASSES.into_iter().find(|c| c.name() == name));
        }

        let mut objects = ObjectReader {
            br,
            classes,
            objects: HashMap::new(),
            owners: BTreeMap::new(),
            esd: Self { header_a, ..Self::default() },
        };
        objects.expect_object(Class::Project)?;
        objects.esd.maps = objects.read_vector(ObjectReader::read_map)?;
        objects.esd.tail_value.copy_from_slice(objects.br.read_bytes(8)?);
        objects.read_targets()?;

        let left_over = objects.br.length() - objects.br.position();
        if left_over != 0 {
            return Err(objects.error(format!("{left_over} bytes left over")));
        }
        Ok(objects.esd)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        // The class of host events is only listed in files that have one, which shows once the objects are written
        let mut objects = ObjectWriter::new(self, false);
        objects.write_all()?;
        let has_host_events = objects.found_host_event;
        if has_host_events {
            objects = ObjectWriter::new(self, true);
            objects.write_all()?;
        }

        bw.big_endian = true;
        bw.write_ascii("DLSE", false);
        bw.write_u16(2);
        bw.write_u16(3);
        bw.write_u32(self.header_a);
        bw.write_i32(stored_count(objects.owners.len())?);
        // The highest ID + 1, and one more in files that have host events
        bw.write_u32(objects.next_id + u32::from(has_host_events));
        bw.write_u16(objects.classes.len() as u16);
        for class in &objects.classes {
            bw.write_i32(class.name().len() as i32);
            bw.write_ascii(class.name(), false);
        }
        bw.write_bytes(&objects.bw.finish()?);
        Ok(())
    }
}

struct ObjectReader<'r, 'a> {
    br: &'r mut Reader<'a>,
    classes: Vec<Option<Class>>,
    objects: HashMap<u32, Object>,
    owners: BTreeMap<u32, Owner>,
    esd: EsdDlse,
}

impl ObjectReader<'_, '_> {
    fn error(&self, problem: impl std::fmt::Display) -> Error {
        Error::invalid_data(format!("DLSE ESD: {problem} at 0x{:X}", self.br.position()))
    }

    fn read_class(&mut self) -> Result<Class> {
        let number = usize::from(self.br.read_u16()?);
        let class = number.checked_sub(1).and_then(|i| self.classes.get(i).copied().flatten());
        class.ok_or_else(|| self.error(format!("unknown class {number}")))
    }

    fn expect(&mut self, expected: Class) -> Result<()> {
        let class = self.read_class()?;
        if class != expected {
            return Err(self.error(format!("expected {}, found {}", expected.name(), class.name())));
        }
        Ok(())
    }

    fn expect_object(&mut self, class: Class) -> Result<()> {
        self.expect(class)?;
        let version = self.br.read_i32()?;
        if version != class.version() {
            return Err(self.error(format!("{} has version {version}, not {}", class.name(), class.version())));
        }
        Ok(())
    }

    fn read_vector<T>(&mut self, read: impl Fn(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        self.expect(Class::Vector)?;
        let length = self.br.read_u32()?;
        let mut items = Vec::new();
        for _ in 0..length {
            items.push(read(self)?);
        }
        Ok(items)
    }

    fn read_buffer(&mut self) -> Result<Vec<u8>> {
        self.expect(Class::Buffer)?;
        let length = count(self.br.read_i32()?)?;
        Ok(self.br.read_bytes(length)?.to_vec())
    }

    /// Reads a pointer, and the object if it isn't known yet.
    fn read_pointer(&mut self, allowed: &[Class]) -> Result<Option<Object>> {
        let class = self.read_class()?;
        if !allowed.contains(&class) {
            return Err(self.error(format!("unexpected pointer to {}", class.name())));
        }
        let id = self.br.read_u32()?;
        if id == 0 {
            return Ok(None);
        }
        if let Some(&object) = self.objects.get(&id) {
            return Ok(Some(object));
        }
        self.expect_object(class)?;
        self.read_object(class, id).map(Some)
    }

    fn read_object(&mut self, class: Class, id: u32) -> Result<Object> {
        match class {
            Class::State => {
                let state = StateId(self.esd.states.len());
                self.objects.insert(id, Object::State(state));
                self.esd.states.push(MapState::default());
                self.esd.states[state.0] = MapState {
                    id: self.br.read_i32()?,
                    transitions: self.read_vector(Self::read_transition)?,
                    entry_events: self.read_vector(Self::read_event)?,
                    exit_events: self.read_vector(Self::read_event)?,
                };
                Ok(Object::State(state))
            }
            Class::Transition => {
                let transition = TransitionId(self.esd.transitions.len());
                self.objects.insert(id, Object::Transition(transition));
                self.owners.insert(id, Owner::Transition(transition));
                self.esd.transitions.push(Transition::default());
                self.esd.transitions[transition.0].evaluator = self.read_buffer()?;
                self.esd.transitions[transition.0].pass_events = self.read_vector(Self::read_event)?;
                Ok(Object::Transition(transition))
            }
            Class::HostEvent => {
                let event = EventId(self.esd.events.len());
                self.objects.insert(id, Object::Event(event));
                self.owners.insert(id, Owner::HostEvent(event));
                self.esd.events.push(Event::Host(HostEvent::default()));
                Ok(Object::Event(event))
            }
            Class::Event => {
                let command_id = self.br.read_i32()?;
                let count_plus_one = self.br.read_i32()?;
                if !(1..=MAX_EVENT_ARGS as i32 + 1).contains(&count_plus_one) {
                    return Err(self.error(format!("{} arguments", i64::from(count_plus_one) - 1)));
                }
                let args = (1..count_plus_one).map(|_| self.read_buffer()).collect::<Result<_>>()?;
                let event = EventId(self.esd.events.len());
                self.objects.insert(id, Object::Event(event));
                self.esd.events.push(Event::External(ExternalEvent { command_id, args }));
                Ok(Object::Event(event))
            }
            _ => Err(self.error(format!("unexpected {}", class.name()))),
        }
    }

    fn unexpected(&self, object: Option<Object>, expected: &str) -> Error {
        self.error(format!("{} instead of a {expected}", object.map_or("nothing".to_owned(), |o| format!("{o:?}"))))
    }

    fn read_map(&mut self) -> Result<Map> {
        self.expect(Class::Map)?;
        let id = self.br.read_u32()?;
        if id == 0 || self.objects.insert(id, Object::Map).is_some() {
            return Err(self.error("a map that is missing or already used"));
        }
        self.expect_object(Class::Map)?;
        Ok(Map {
            id: self.br.read_i32()?,
            initial: match self.read_pointer(&[Class::State])? {
                None => None,
                Some(Object::State(state)) => Some(state),
                other => return Err(self.unexpected(other, "state")),
            },
            states: self.read_vector(Self::read_state)?,
            transitions: self.read_vector(Self::read_transition)?,
        })
    }

    fn read_state(&mut self) -> Result<StateId> {
        match self.read_pointer(&[Class::State])? {
            Some(Object::State(state)) => Ok(state),
            other => Err(self.unexpected(other, "state")),
        }
    }

    fn read_transition(&mut self) -> Result<TransitionId> {
        match self.read_pointer(&[Class::Transition])? {
            Some(Object::Transition(transition)) => Ok(transition),
            other => Err(self.unexpected(other, "transition")),
        }
    }

    fn read_event(&mut self) -> Result<EventId> {
        match self.read_pointer(&[Class::Event, Class::HostEvent])? {
            Some(Object::Event(event)) => Ok(event),
            other => Err(self.unexpected(other, "event")),
        }
    }

    /// A target can be an object that is new, and has a target itself.
    fn read_targets(&mut self) -> Result<()> {
        let mut last = 0;
        while let Some((&id, &owner)) = self.owners.range((Excluded(last), Unbounded)).next() {
            last = id;
            let target = match self.read_pointer(&[Class::State, Class::Transition])? {
                None => None,
                Some(Object::State(state)) => Some(Target::State(state)),
                Some(Object::Transition(transition)) => Some(Target::Transition(transition)),
                other => return Err(self.unexpected(other, "state or transition")),
            };
            match owner {
                Owner::Transition(transition) => self.esd.transitions[transition.0].target = target,
                Owner::HostEvent(event) => self.esd.events[event.0] = Event::Host(HostEvent { target }),
            }
        }
        Ok(())
    }
}

struct ObjectWriter<'a> {
    esd: &'a EsdDlse,
    bw: Writer,
    classes: Vec<Class>,
    ids: HashMap<Object, u32>,
    owners: Vec<Owner>,
    next_id: u32,
    found_host_event: bool,
}

/// The object a place refers to.
fn item<T>(items: &[T], index: usize) -> Result<&T> {
    items.get(index).ok_or_else(|| Error::invalid_operation(format!("DLSE ESD: there is no object {index}")))
}

impl<'a> ObjectWriter<'a> {
    fn new(esd: &'a EsdDlse, has_host_events: bool) -> Self {
        Self {
            esd,
            bw: Writer::new(true),
            classes: CLASSES.into_iter().filter(|&c| has_host_events || c != Class::HostEvent).collect(),
            ids: HashMap::new(),
            owners: Vec::new(),
            next_id: 1,
            found_host_event: false,
        }
    }

    fn write_all(&mut self) -> Result<()> {
        self.write_header(Class::Project);
        self.write_vector(&self.esd.maps, |s, map| {
            s.write_class(Class::Map);
            let id = s.take_id();
            s.bw.write_u32(id);
            s.write_map(map)
        })?;
        self.bw.write_bytes(&self.esd.tail_value);

        // Writing a target can add another object with a target
        let mut index = 0;
        while let Some(&owner) = self.owners.get(index) {
            index += 1;
            let target = match owner {
                Owner::Transition(transition) => item(&self.esd.transitions, transition.0)?.target,
                Owner::HostEvent(event) => match item(&self.esd.events, event.0)? {
                    Event::Host(event) => event.target,
                    Event::External(_) => None,
                },
            };
            match target {
                // As in the original files
                None => {
                    self.write_class(Class::State);
                    self.bw.write_u32(0);
                }
                Some(Target::State(state)) => self.write_state(&state)?,
                Some(Target::Transition(transition)) => self.write_transition(&transition)?,
            }
        }
        Ok(())
    }

    fn write_class(&mut self, class: Class) {
        let number = self.classes.iter().position(|&c| c == class).map_or(0, |i| i + 1);
        self.bw.write_u16(number as u16);
    }

    fn write_header(&mut self, class: Class) {
        self.write_class(class);
        self.bw.write_i32(class.version());
    }

    fn write_vector<T>(&mut self, items: &[T], write: impl Fn(&mut Self, &T) -> Result<()>) -> Result<()> {
        self.write_class(Class::Vector);
        self.bw.write_i32(stored_count(items.len())?);
        items.iter().try_for_each(|item| write(self, item))
    }

    fn write_buffer(&mut self, bytes: &[u8]) -> Result<()> {
        self.write_class(Class::Buffer);
        self.bw.write_i32(stored_count(bytes.len())?);
        self.bw.write_bytes(bytes);
        Ok(())
    }

    fn take_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// Writes a pointer. True if the object is new and must follow.
    fn write_pointer(&mut self, class: Class, object: Object) -> bool {
        self.write_class(class);
        if let Some(&id) = self.ids.get(&object) {
            self.bw.write_u32(id);
            return false;
        }
        let id = self.take_id();
        self.ids.insert(object, id);
        self.bw.write_u32(id);
        self.write_header(class);
        true
    }

    fn write_map(&mut self, map: &Map) -> Result<()> {
        self.write_header(Class::Map);
        self.bw.write_i32(map.id);
        match map.initial {
            Some(state) => self.write_state(&state)?,
            None => {
                self.write_class(Class::State);
                self.bw.write_u32(0);
            }
        }
        self.write_vector(&map.states, Self::write_state)?;
        self.write_vector(&map.transitions, Self::write_transition)
    }

    fn write_state(&mut self, &id: &StateId) -> Result<()> {
        if self.write_pointer(Class::State, Object::State(id)) {
            let state = item(&self.esd.states, id.0)?;
            self.bw.write_i32(state.id);
            self.write_vector(&state.transitions, Self::write_transition)?;
            self.write_vector(&state.entry_events, Self::write_event)?;
            self.write_vector(&state.exit_events, Self::write_event)?;
        }
        Ok(())
    }

    fn write_transition(&mut self, &id: &TransitionId) -> Result<()> {
        if self.write_pointer(Class::Transition, Object::Transition(id)) {
            self.owners.push(Owner::Transition(id));
            let transition = item(&self.esd.transitions, id.0)?;
            self.write_buffer(&transition.evaluator)?;
            self.write_vector(&transition.pass_events, Self::write_event)?;
        }
        Ok(())
    }

    fn write_event(&mut self, &id: &EventId) -> Result<()> {
        match item(&self.esd.events, id.0)? {
            Event::Host(_) => {
                self.found_host_event = true;
                if self.write_pointer(Class::HostEvent, Object::Event(id)) {
                    self.owners.push(Owner::HostEvent(id));
                }
            }
            Event::External(event) => {
                if event.args.len() > MAX_EVENT_ARGS {
                    return Err(Error::invalid_operation(format!(
                        "DLSE ESD: command {} has {} arguments, but only {MAX_EVENT_ARGS} fit",
                        event.command_id,
                        event.args.len()
                    )));
                }
                if self.write_pointer(Class::Event, Object::Event(id)) {
                    self.bw.write_i32(event.command_id);
                    self.bw.write_i32(event.args.len() as i32 + 1);
                    event.args.iter().try_for_each(|arg| self.write_buffer(arg))?;
                }
            }
        }
        Ok(())
    }
}
