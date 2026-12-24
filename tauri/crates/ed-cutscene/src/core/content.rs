//! A cutscene as it is edited.
//!
//! In the file events, resources and timelines point at each other by index. Here they do by id, so that adding and
//! removing some doesn't touch the others. All parts are shared with the copies made of a [`Content`], so that an undo step
//! can keep the content from before and after it.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::DcxType;
use sb_scripts::mqb;

use super::camera::CameraKeys;
use super::resource_types;

/// Gives a new id each time. The ids of a project come from one counter.
pub type NewId<'a> = &'a mut dyn FnMut() -> u32;

/// What one of the indices of the file points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Link {
    /// The id of a resource, or of a timeline of the same cut.
    To(u32),
    /// Nothing, by an index that nothing has. It is -1 in files of the games.
    Index(i32),
}

impl Link {
    pub const NONE: Self = Self::Index(-1);

    pub fn id(self) -> Option<u32> {
        match self {
            Self::To(id) => Some(id),
            Self::Index(_) => None,
        }
    }

    fn new(index: i32, ids: &[u32]) -> Self {
        usize::try_from(index).ok().and_then(|index| ids.get(index)).map_or(Self::Index(index), |id| Self::To(*id))
    }

    fn index(self, places: &HashMap<u32, i32>) -> i32 {
        match self {
            Self::To(id) => places.get(&id).copied().unwrap_or(-1),
            Self::Index(index) => index,
        }
    }
}

/// Everything of a cutscene that can be edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    pub header: Arc<Header>,
    pub resources: Vec<Arc<Resource>>,
    pub cuts: Vec<Arc<Cut>>,
    /// The cuts' Havok files by their [`havok_key`](super::paths::havok_key).
    pub havok: Arc<IndexMap<String, HavokFile>>,
    pub cameras: Arc<Cameras>,
}

/// What the MQB says of the whole cutscene.
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub big_endian: bool,
    pub version: mqb::MqbVersion,
    pub name: String,
    pub framerate: f32,
    pub resource_directory: String,
    unused_timeline_slots: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resource {
    pub id: u32,
    pub parent: Link,
    /// Without its parent's index.
    pub data: mqb::Resource,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub id: u32,
    pub name: String,
    pub unk44: i32,
    /// The last frame of the cut. It plays the frames 0 to `duration`, and an event over all of it is one frame longer.
    pub duration: i32,
    pub timelines: Vec<Arc<Timeline>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    pub id: u32,
    pub parent: Link,
    pub parameters: Vec<mqb::Parameter>,
    pub events: Vec<Arc<Event>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub id: u32,
    pub resource: Link,
    /// Without its resource's index. `data.id` is the number that the game knows the event by.
    pub data: mqb::Event,
}

/// A Havok file of a cut: the skeletons and clips of its actors and cameras. The bytes aren't compressed.
#[derive(Debug, Clone, PartialEq)]
pub struct HavokFile {
    /// As it was read, with the edits since, but without the camera keys.
    pub working: Arc<[u8]>,
    /// What camera keys apply to: the game's own file with the same edits, or the project's if the game has none.
    pub base: Arc<[u8]>,
    /// Whether `base` is more than the file of the project as it was read.
    pub has_own_base: bool,
    /// How it is compressed in the binder.
    pub compression: DcxType,
}

/// The keys of the cameras by `cutNNNN/aNNNN/camNNNN`: the Havok file they are in, and their name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cameras {
    keys: Vec<(String, Arc<CameraKeys>)>,
    /// Those whose clip in the project's file may be made from keys, in lower case. Without keys they get the game's clip back.
    pub baked: BTreeSet<String>,
}

impl Cameras {
    pub fn get(&self, id: &str) -> Option<&Arc<CameraKeys>> {
        self.keys.iter().find(|(other, _)| other.eq_ignore_ascii_case(id)).map(|(_, keys)| keys)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Arc<CameraKeys>)> {
        self.keys.iter().map(|(id, keys)| (&**id, keys))
    }

    /// Gives a camera new keys, or takes them away.
    pub fn set(&mut self, id: &str, keys: Option<Arc<CameraKeys>>) {
        let place = self.keys.iter().position(|(other, _)| other.eq_ignore_ascii_case(id));
        match (place, keys) {
            (Some(place), Some(keys)) => self.keys[place].1 = keys,
            (Some(place), None) => drop(self.keys.remove(place)),
            (None, Some(keys)) => self.keys.push((id.to_owned(), keys)),
            (None, None) => {}
        }
    }

    /// The keys of a folder's cameras.
    pub fn in_folder<'a>(&'a self, folder: &'a str) -> impl Iterator<Item = (&'a str, &'a Arc<CameraKeys>)> {
        self.iter().filter(move |(id, _)| is_in_folder(id, folder))
    }
}

/// Whether the key of a Havok file or a camera is in a folder such as `cut0010`.
pub fn is_in_folder(key: &str, folder: &str) -> bool {
    key.as_bytes().get(folder.len()) == Some(&b'/')
        && key.get(..folder.len()).is_some_and(|start| start.eq_ignore_ascii_case(folder))
}

impl Resource {
    pub fn kind(&self) -> i32 {
        self.data.r#type
    }
}

impl Cut {
    pub fn events(&self) -> impl Iterator<Item = &Arc<Event>> {
        self.timelines.iter().flat_map(|timeline| &timeline.events)
    }

    pub fn event(&self, id: u32) -> Option<&Arc<Event>> {
        self.events().find(|event| event.id == id)
    }

    pub fn timeline(&self, id: u32) -> Option<&Arc<Timeline>> {
        self.timelines.iter().find(|timeline| timeline.id == id)
    }

    /// The timeline an event is in.
    pub fn timeline_of(&self, event: u32) -> Option<&Arc<Timeline>> {
        self.timelines.iter().find(|timeline| timeline.events.iter().any(|other| other.id == event))
    }

    pub fn parent_of(&self, timeline: &Timeline) -> Option<&Arc<Timeline>> {
        self.timeline(timeline.parent.id()?)
    }

    pub fn frame_count(&self) -> i32 {
        self.duration.saturating_add(1).max(1)
    }
}

impl Content {
    /// `havok` and `cameras` are what else the files of the cutscene have.
    pub fn new(mqb: mqb::Mqb, new_id: NewId) -> Self {
        let resource_ids: Vec<_> = mqb.resources.iter().map(|_| new_id()).collect();
        let resources = mqb.resources.into_iter().zip(&resource_ids).map(|(mut data, &id)| {
            let parent = Link::new(std::mem::replace(&mut data.parent_index, -1), &resource_ids);
            Arc::new(Resource { id, parent, data })
        });
        let resources = resources.collect();
        let mut cuts = Vec::new();
        for cut in mqb.cuts {
            let id = new_id();
            let timeline_ids: Vec<_> = cut.timelines.iter().map(|_| new_id()).collect();
            let mut timelines = Vec::new();
            for (timeline, &id) in cut.timelines.into_iter().zip(&timeline_ids) {
                let events = timeline.events.into_iter().map(|mut data| {
                    let resource = Link::new(std::mem::replace(&mut data.resource_index, -1), &resource_ids);
                    Arc::new(Event { id: new_id(), resource, data })
                });
                let events = events.collect();
                let parent = Link::new(timeline.parent_index, &timeline_ids);
                timelines.push(Arc::new(Timeline { id, parent, parameters: timeline.parameters, events }));
            }
            let mqb::Cut { name, unk44, duration, .. } = cut;
            cuts.push(Arc::new(Cut { id, name, unk44, duration, timelines }));
        }
        let header = Header {
            big_endian: mqb.big_endian,
            version: mqb.version,
            name: mqb.name,
            framerate: mqb.framerate,
            resource_directory: mqb.resource_directory,
            unused_timeline_slots: mqb.unused_timeline_slots,
        };
        Self { header: Arc::new(header), resources, cuts, havok: Default::default(), cameras: Default::default() }
    }

    pub fn to_mqb(&self) -> mqb::Mqb {
        let places = places(self.resources.iter().map(|resource| resource.id));
        let resource = |resource: &Arc<Resource>| mqb::Resource {
            parent_index: resource.parent.index(&places),
            ..resource.data.clone()
        };
        let event =
            |event: &Arc<Event>| mqb::Event { resource_index: event.resource.index(&places), ..event.data.clone() };
        let cut = |cut: &Arc<Cut>| {
            let timelines = self::places(cut.timelines.iter().map(|timeline| timeline.id));
            let timeline = |timeline: &Arc<Timeline>| mqb::Timeline {
                events: timeline.events.iter().map(event).collect(),
                parameters: timeline.parameters.clone(),
                parent_index: timeline.parent.index(&timelines),
            };
            mqb::Cut {
                name: cut.name.clone(),
                unk44: cut.unk44,
                duration: cut.duration,
                timelines: cut.timelines.iter().map(timeline).collect(),
            }
        };
        mqb::Mqb {
            big_endian: self.header.big_endian,
            version: self.header.version,
            name: self.header.name.clone(),
            framerate: self.header.framerate,
            resources: self.resources.iter().map(resource).collect(),
            cuts: self.cuts.iter().map(cut).collect(),
            resource_directory: self.header.resource_directory.clone(),
            unused_timeline_slots: self.header.unused_timeline_slots,
        }
    }

    /// Frames a second. Files without a rate play at 30.
    pub fn framerate(&self) -> f32 {
        if self.header.framerate > 0.0 {
            self.header.framerate
        } else {
            30.0
        }
    }

    pub fn resource(&self, id: u32) -> Option<&Arc<Resource>> {
        self.resources.iter().find(|resource| resource.id == id)
    }

    pub fn resource_of(&self, event: &Event) -> Option<&Arc<Resource>> {
        self.resource(event.resource.id()?)
    }

    /// Whether an event is of a resource of this kind.
    pub fn is_kind(&self, event: &Event, kind: i32) -> bool {
        self.resource_of(event).is_some_and(|resource| resource.kind() == kind)
    }

    pub fn cut(&self, id: u32) -> Option<&Arc<Cut>> {
        self.cuts.iter().find(|cut| cut.id == id)
    }

    pub fn cut_mut(&mut self, id: u32) -> Option<&mut Cut> {
        self.cuts.iter_mut().find(|cut| cut.id == id).map(Arc::make_mut)
    }

    pub fn resource_mut(&mut self, id: u32) -> Option<&mut Resource> {
        self.resources.iter_mut().find(|resource| resource.id == id).map(Arc::make_mut)
    }

    /// The timeline with this id, or the one with this event.
    pub fn timeline_mut(&mut self, id: u32) -> Option<&mut Timeline> {
        let is_it = |timeline: &Timeline| timeline.id == id || timeline.events.iter().any(|event| event.id == id);
        let cut = self.cuts.iter_mut().find(|cut| cut.timelines.iter().any(|timeline| is_it(timeline)))?;
        Arc::make_mut(cut).timelines.iter_mut().find(|timeline| is_it(timeline)).map(Arc::make_mut)
    }

    pub fn event_mut(&mut self, id: u32) -> Option<&mut Event> {
        self.timeline_mut(id)?.events.iter_mut().find(|event| event.id == id).map(Arc::make_mut)
    }

    /// The cut that a timeline or an event is in.
    pub fn cut_of(&self, id: u32) -> Option<&Arc<Cut>> {
        self.cuts.iter().find(|cut| cut.timeline(id).is_some() || cut.event(id).is_some())
    }

    /// A resource and what it is under, one after another. A loop of parents ends where it would start again.
    pub fn chain(&self, resource: Link) -> Vec<&Arc<Resource>> {
        let mut chain: Vec<&Arc<Resource>> = Vec::new();
        let mut next = resource;
        while let Some(resource) = next.id().and_then(|id| self.resource(id)) {
            if chain.iter().any(|other| other.id == resource.id) {
                break;
            }
            next = resource.parent;
            chain.push(resource);
        }
        chain
    }

    /// The resources that the events of a cut use and what those are under.
    pub fn used_resources(&self, cut: &Cut) -> HashSet<u32> {
        let mut used = HashSet::new();
        for event in cut.events() {
            for resource in self.chain(event.resource) {
                if !used.insert(resource.id) {
                    break;
                }
            }
        }
        used
    }

    /// The Havok file of an animation resource, if the binder has it.
    pub fn havok_of(&self, animation: &Resource) -> Option<(&str, &HavokFile)> {
        let key = super::paths::havok_key(animation.data.path.as_deref()?)?;
        self.havok.get_key_value(&key).map(|(key, file)| (&**key, file))
    }

    /// The first animation resource of a Havok file.
    pub fn animation_of(&self, key: &str) -> Option<&Arc<Resource>> {
        let is_it = |resource: &&Arc<Resource>| {
            let path = resource.data.path.as_deref();
            resource.kind() == resource_types::ANIMATION
                && path.and_then(super::paths::havok_key).is_some_and(|other| other.eq_ignore_ascii_case(key))
        };
        self.resources.iter().find(is_it)
    }

    pub fn has_folder(&self, folder: &str) -> bool {
        self.havok.keys().any(|key| is_in_folder(key, folder))
    }

    /// A number no event has yet.
    pub fn next_event_number(&self) -> i32 {
        let numbers = self.cuts.iter().flat_map(|cut| cut.events()).map(|event| event.data.id);
        numbers.max().unwrap_or(0).max(0).saturating_add(1)
    }
}

fn places(ids: impl Iterator<Item = u32>) -> HashMap<u32, i32> {
    ids.zip(0..).collect()
}
