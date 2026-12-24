//! The time acts of an open source, with an id for each object (tauri/docs/architecture/backend.md §4.6).
//!
//! The data is that of `sb_scripts::tae`, but the objects are apart: an event names its group by id, as in C#, where a group
//! can be gone while an event still has it. [`TimeAct::to_file`] puts them together again.

use std::sync::Arc;

use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, DcxType};
use sb_io::Result;
use sb_scripts::tae::{self, AnimMiniHeader, Tae, TaeFormat};

use super::assets::GroupLookup;
use super::binders::folder_of;
use super::reading::ParsedTimeAct;
use super::rules::SourceRules;

/// Gives new objects their ids: a block from `Project::ids`.
pub struct Ids(std::ops::Range<u32>);

impl Ids {
    pub fn new(ids: std::ops::Range<u32>) -> Self {
        Self(ids)
    }

    /// The caller took as many as there are objects.
    pub fn take(&mut self) -> u32 {
        self.0.next().expect("too few ids were taken for the new objects")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub uid: u32,
    /// The id of its group. It is ungrouped when the animation doesn't have that one.
    pub group: Option<u32>,
    /// Without the group.
    pub data: tae::Event,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventGroup {
    pub uid: u32,
    pub data: tae::EventGroup,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    pub uid: u32,
    /// Without the events and groups.
    pub data: tae::Animation,
    pub events: Vec<Event>,
    pub groups: Vec<EventGroup>,
}

impl Event {
    pub fn new(uid: u32, group: Option<u32>, mut data: tae::Event) -> Self {
        data.group = None;
        Self { uid, group, data }
    }
}

impl Animation {
    pub fn new(mut data: tae::Animation, ids: &mut Ids) -> Self {
        let uid = ids.take();
        let events = std::mem::take(&mut data.events);
        let groups = std::mem::take(&mut data.event_groups);
        let groups: Vec<_> = groups.into_iter().map(|data| EventGroup { uid: ids.take(), data }).collect();
        let events = events.into_iter().map(|data| {
            let group = data.group.and_then(|group| groups.get(group)).map(|group| group.uid);
            Event::new(ids.take(), group, data)
        });
        Self { uid, events: events.collect(), groups, data }
    }

    /// How many ids an animation needs.
    pub fn id_count(data: &tae::Animation) -> usize {
        1 + data.events.len() + data.event_groups.len()
    }

    /// As it goes into a file. An event whose group is gone has none.
    pub fn to_file(&self) -> tae::Animation {
        let mut data = self.data.clone();
        data.event_groups = self.groups.iter().map(|group| group.data.clone()).collect();
        let event = |event: &Event| tae::Event { group: self.group_index(event), ..event.data.clone() };
        data.events = self.events.iter().map(event).collect();
        data
    }

    /// A copy for this or another time act, with its groups. Events that are in none of them get none.
    ///
    /// It keeps two things that the C# program loses: that a group of Demon's Souls has no data, and that an end is the
    /// very time that stands for an infinite one elsewhere.
    pub fn copy_as(&self, id: i64, anim_file_name: impl Into<String>) -> tae::Animation {
        self.to_file().copy_as(id, anim_file_name)
    }

    pub fn event(&self, uid: u32) -> Option<&Event> {
        self.events.iter().find(|event| event.uid == uid)
    }

    pub fn event_index(&self, uid: u32) -> Option<usize> {
        self.events.iter().position(|event| event.uid == uid)
    }

    /// The place of the event's group among those of the animation.
    pub fn group_index(&self, event: &Event) -> Option<usize> {
        let group = event.group?;
        self.groups.iter().position(|other| other.uid == group)
    }

    /// In the games that run events through their groups, such an event never runs.
    pub fn is_ungrouped(&self, event: &Event) -> bool {
        self.group_index(event).is_none()
    }

    /// Whether its events have to be in groups.
    pub fn uses_groups(&self, lookup: &GroupLookup) -> bool {
        !self.groups.is_empty() || lookup.events_need_groups
    }

    /// A group for an event that is added, as the game's own files have them: most hold a single event, so each new one
    /// gets a group of its own. `None` when the animation doesn't use groups. `format` is that of the time act.
    pub fn new_group(&self, event_type: i32, lookup: &GroupLookup, format: TaeFormat) -> Option<tae::EventGroup> {
        if !self.uses_groups(lookup) {
            return None;
        }
        let mut group = tae::EventGroup::new(lookup.group_type(event_type));
        // The others don't store it, and a type that the game never groups gets no data
        let has_data = matches!(format, TaeFormat::DES | TaeFormat::DS1 | TaeFormat::DESR);
        if !has_data || lookup.find(event_type).is_none() {
            group.cutscene_entity = None;
        }
        Some(group)
    }

    /// The full ID of the animation whose motion this one plays, if it isn't its own.
    pub fn import(&self) -> Option<Import> {
        Self::import_of(&self.data.mini_header)
    }

    pub fn import_of(mini_header: &AnimMiniHeader) -> Option<Import> {
        match mini_header {
            AnimMiniHeader::Standard(header) if header.imports_hkx => {
                Some(Import { id: i64::from(header.import_hkx_source_anim_id), with_events: false })
            }
            AnimMiniHeader::Standard(_) => None,
            AnimMiniHeader::ImportOtherAnim { import_from_anim_id, .. } => {
                Some(Import { id: i64::from(*import_from_anim_id), with_events: true })
            }
        }
    }
}

/// Where an animation takes its motion from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Import {
    /// A full animation ID.
    pub id: i64,
    /// It takes the events of the other one too.
    pub with_events: bool,
}

/// The contents of a `.tae` file. The animations are shared with the copies that background work reads.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeAct {
    /// Without the animations.
    pub data: Tae,
    pub(crate) compression: DcxType,
    pub animations: Vec<Arc<Animation>>,
}

impl TimeAct {
    pub fn new(parsed: ParsedTimeAct, ids: &mut Ids) -> Self {
        let ParsedTimeAct { mut data, compression } = parsed;
        let animations = std::mem::take(&mut data.animations);
        let animations = animations.into_iter().map(|data| Arc::new(Animation::new(data, ids))).collect();
        Self { data, compression, animations }
    }

    /// How many ids a time act needs.
    pub fn id_count(data: &Tae) -> usize {
        data.animations.iter().map(Animation::id_count).sum()
    }

    pub fn to_file(&self) -> Tae {
        Tae { animations: self.animations.iter().map(|animation| animation.to_file()).collect(), ..self.data.clone() }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        sb_containers::write_file(&self.to_file(), self.compression)
    }

    pub fn animation(&self, uid: u32) -> Option<&Arc<Animation>> {
        self.animations.iter().find(|animation| animation.uid == uid)
    }

    pub fn animation_mut(&mut self, uid: u32) -> Option<&mut Animation> {
        self.animations.iter_mut().find(|animation| animation.uid == uid).map(Arc::make_mut)
    }

    pub fn animation_index(&self, uid: u32) -> Option<usize> {
        self.animations.iter().position(|animation| animation.uid == uid)
    }

    /// Where an animation goes so that the list stays in the order of the IDs, as the games store them.
    pub fn place_for(&self, id: i64) -> usize {
        self.animations.iter().position(|other| other.data.id > id).unwrap_or(self.animations.len())
    }

    /// The first ID from `start` on that no animation has.
    pub fn free_animation_id(&self, start: i64) -> i64 {
        let used: std::collections::HashSet<_> = self.animations.iter().map(|animation| animation.data.id).collect();
        let mut id = start.max(0);
        while used.contains(&id) {
            id += 1;
        }
        id
    }
}

/// A `.tae` file in a binder as it was last read or saved, or as it is added on the next save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeActFile {
    /// Without folder and extension: `a000`.
    pub name: String,
    pub file_id: i32,
    /// The category of its animations.
    pub category: i32,
    /// As in the binder, with the folder.
    pub path: Option<String>,
    pub flags: FileFlags,
    pub compression: DcxType,
    pub bytes: Arc<[u8]>,
}

impl TimeActFile {
    /// A file beside this one, with its folder, flags and compression.
    pub fn sibling(&self, name: &str, category: i32, bytes: Arc<[u8]>) -> Self {
        Self {
            name: name.to_owned(),
            file_id: self.file_id.wrapping_sub(self.category).wrapping_add(category),
            category,
            path: Some(self.path_for(name)),
            flags: self.flags,
            compression: self.compression,
            bytes,
        }
    }

    pub fn path_for(&self, name: &str) -> String {
        let Some(path) = &self.path else { return format!("{name}.tae") };
        let folder = folder_of(path);
        let file = &path[folder.len()..];
        let extension = file.rfind('.').map_or("", |at| &file[at..]);
        // .NET has no extension for a name that ends with the dot
        let extension = if extension == "." { "" } else { extension };
        format!("{folder}{name}{extension}")
    }

    pub(super) fn to_binder(&self, bytes: Vec<u8>) -> BinderFile {
        let mut file = BinderFile::new(self.flags, self.file_id, self.path.clone(), bytes);
        file.compression_type = self.compression;
        file
    }
}

/// A time act of an open source.
#[derive(Debug, Clone)]
pub struct TimeActEntry {
    pub uid: u32,
    pub file: TimeActFile,
    /// `None` when it couldn't be read. It is then saved as it is.
    pub time_act: Option<TimeAct>,
    /// Goes up with every change.
    changes: u64,
    /// `changes` when `file.bytes` were read or saved.
    saved: u64,
    /// The binder has it. Not so once it was taken out of the list: by the time that is undone, a save may have given its
    /// binder ID to another.
    is_stored: bool,
}

impl TimeActEntry {
    pub fn new(uid: u32, file: TimeActFile, time_act: Option<TimeAct>) -> Self {
        Self { uid, file, time_act, changes: 0, saved: 0, is_stored: true }
    }

    /// One that isn't in the binder yet.
    pub fn added(uid: u32, file: TimeActFile, time_act: Option<TimeAct>) -> Self {
        Self { changes: 1, is_stored: false, ..Self::new(uid, file, time_act) }
    }

    /// Not what `file.bytes` are any more. An undone edit counts too, as in C#.
    pub fn is_unsaved(&self) -> bool {
        self.changes != self.saved
    }

    /// Every action that changes the time act calls it, also when it is undone.
    pub fn touch(&mut self) {
        self.changes += 1;
    }

    /// The same number means the same contents.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    pub(super) fn note_saved(&mut self, changes: u64, bytes: Arc<[u8]>) {
        self.file.bytes = bytes;
        self.saved = changes;
        self.is_stored = true;
    }

    pub(super) fn is_stored(&self) -> bool {
        self.is_stored
    }

    pub(super) fn taken_out(mut self) -> Self {
        self.is_stored = false;
        self
    }

    /// The file with all changes. One that is as it was read keeps its very bytes.
    pub fn bytes(&self) -> Result<Arc<[u8]>> {
        match &self.time_act {
            Some(time_act) if self.is_unsaved() => Ok(time_act.to_bytes()?.into()),
            _ => Ok(self.file.bytes.clone()),
        }
    }

    pub fn big_endian(&self) -> bool {
        self.time_act.as_ref().is_some_and(|time_act| time_act.data.big_endian)
    }

    pub fn full_id(&self, rules: SourceRules, animation: &Animation) -> i64 {
        rules.full_id(self.file.category, animation.data.id)
    }

    /// `a000_003000`
    pub fn animation_name(&self, rules: SourceRules, animation: &Animation) -> String {
        rules.animation_name(self.full_id(rules, animation))
    }
}
