//! The binders with time acts, and the time acts of those that are open (`TimeActBank.cs`, `TimeActContainerWrapper.cs`).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use sb_contract::{AppError, DocId, Part, Result, VanillaStatus};
use sb_edit::IdBlocks;
use sb_project::vfs::VfsPath;

use super::model::{Animation, Event, Ids, TimeAct, TimeActEntry};
use super::rules::{SourceKind, SourceRules};
use super::vanilla::{AnimationDiff, DiffCache, EntryDiff, VanillaSource};
use super::Text;

/// The sources of a project. A part of it, there as long as the editor is loaded.
#[derive(Debug, Default)]
pub struct TimeActBanks {
    sources: HashMap<u32, TimeActSource>,
    characters: Vec<u32>,
    assets: Vec<u32>,
    behaviors: Vec<u32>,
    /// The time act and animation that an id is in, by blocks. An id stays with its owner when the object is removed.
    owners: IdBlocks<Owner>,
    /// The source that each view shows.
    shown: HashMap<u32, u32>,
    pub scan: Scan,
}

impl Part for TimeActBanks {}

/// Which files have been searched for time acts. That can't be told from their names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scan {
    /// Tells the scan of an earlier load from this one.
    pub(super) number: u32,
    pub done: usize,
    pub total: usize,
}

impl Scan {
    pub fn is_running(self) -> bool {
        self.done < self.total
    }
}

/// A binder with time acts.
#[derive(Debug)]
pub struct TimeActSource {
    pub uid: u32,
    /// The name of the file without its extensions: `c0000`.
    pub name: String,
    pub path: VfsPath,
    pub rules: SourceRules,
    /// The binder with the model that it animates.
    pub model: Option<VfsPath>,
    open: Option<OpenSource>,
}

/// What is read when a source is selected.
#[derive(Debug)]
pub struct OpenSource {
    pub doc: DocId,
    /// By binder ID.
    entries: Vec<TimeActEntry>,
    /// Animation files that were imported, by their full IDs. The next save writes them.
    pending: BTreeMap<i64, Arc<PendingAnimationFile>>,
    /// Time acts were added, removed or renamed.
    structure: Mark,
    /// It was changed at some point, saved or not. The undo history needs its objects, so it stays open.
    was_edited: bool,
    /// `None` until it is read, or when it can't be.
    vanilla: Option<Arc<VanillaSource>>,
    diffs: DiffCache,
    /// See [`animation_files_version`](Self::animation_files_version).
    written_files: u32,
}

/// An animation file that was imported and isn't saved yet.
#[derive(Debug, PartialEq, Eq)]
pub struct PendingAnimationFile {
    /// The full ID of the animation.
    pub id: i64,
    pub bytes: Vec<u8>,
    /// The binders it goes into.
    pub binders: Vec<VfsPath>,
}

/// Whether something changed since it was saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Mark {
    changes: u64,
    saved: u64,
}

impl Mark {
    fn touch(&mut self) {
        self.changes += 1;
    }

    pub fn is_unsaved(self) -> bool {
        self.changes != self.saved
    }

    pub fn note_saved(&mut self, saved: Self) {
        self.saved = saved.changes;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Owner {
    source: u32,
    entry: u32,
    /// `None` for the time act itself.
    animation: Option<u32>,
}

/// Where an object is.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub source: &'a TimeActSource,
    pub entry: &'a TimeActEntry,
    /// `None` for a time act.
    pub animation: Option<&'a Arc<Animation>>,
    /// `None` for an animation.
    pub event: Option<&'a Event>,
}

impl TimeActSource {
    pub(super) fn new(uid: u32, name: String, path: VfsPath, rules: SourceRules, model: Option<VfsPath>) -> Self {
        Self { uid, name, path, rules, model, open: None }
    }

    /// `None` when it isn't open.
    pub fn open(&self) -> Option<&OpenSource> {
        self.open.as_ref()
    }

    /// The time acts. None when it isn't open.
    pub fn entries(&self) -> &[TimeActEntry] {
        self.open().map_or(&[], |open| &open.entries)
    }

    pub fn entry(&self, uid: u32) -> Option<&TimeActEntry> {
        self.entries().iter().find(|entry| entry.uid == uid)
    }

    /// The imported animation files that aren't saved yet.
    pub fn pending(&self) -> &BTreeMap<i64, Arc<PendingAnimationFile>> {
        static NONE: BTreeMap<i64, Arc<PendingAnimationFile>> = BTreeMap::new();
        self.open().map_or(&NONE, |open| &open.pending)
    }

    /// The name outside of the source list: a behbnd has that of the character's anibnd.
    pub fn display_name(&self, text: &Text) -> String {
        if self.rules.is_behavior() {
            text("TAE_SourceWindow_Action_Source_Name", &[&self.name])
        } else {
            self.name.clone()
        }
    }

    /// See [`OpenSource::is_unsaved`].
    pub fn is_unsaved(&self) -> bool {
        self.open().is_some_and(OpenSource::is_unsaved)
    }

    /// `a000_003000`
    pub fn animation_name(&self, entry: &TimeActEntry, animation: &Animation) -> String {
        entry.animation_name(self.rules, animation)
    }

    /// The animation with a full ID, as the animations name it that import another.
    pub fn find_animation(&self, id: i64) -> Option<(&TimeActEntry, &Arc<Animation>)> {
        self.entries().iter().find_map(|entry| {
            let animations = &entry.time_act.as_ref()?.animations;
            let found = animations.iter().find(|animation| entry.full_id(self.rules, animation) == id)?;
            Some((entry, found))
        })
    }

    /// The first free category after the time act, for a copy of it, or the last free one that the game loads if there is
    /// none after it. Empty placeholders in the binder aren't listed, so a copy takes their place.
    pub fn free_category(&self, entry: &TimeActEntry) -> i32 {
        let is_used = |category: i32| self.entries().iter().any(|other| other.file.category == category);
        let mut category = entry.file.category + 1;
        while is_used(category) {
            category += 1;
        }
        let before = self.rules.loaded_categories().filter(|count| category >= *count);
        before.and_then(|count| (0..count).rev().find(|category| !is_used(*category))).unwrap_or(category)
    }

    /// Why a time act can't be called that, for the user, or the category that the name stands for. A time act that is
    /// `renamed` may keep its own.
    pub fn check_name(&self, name: &str, renamed: Option<u32>, text: &Text) -> Result<i32, String> {
        let others = self.entries().iter().filter(|entry| Some(entry.uid) != renamed);
        self.rules.check_name(name, others.map(|entry| entry.file.category), text)
    }

    /// `None` while the game's time acts aren't known.
    pub fn entry_diff(&self, entry: &TimeActEntry, is_detailed: bool) -> Option<Arc<EntryDiff>> {
        let open = self.open()?;
        Some(open.diffs.entry(entry, open.vanilla.as_deref()?, is_detailed))
    }

    pub fn entry_status(&self, entry: &TimeActEntry) -> VanillaStatus {
        self.entry_diff(entry, false).map_or(VanillaStatus::None, |diff| diff.status)
    }

    /// `None` while the game's time act isn't known.
    pub fn animation_diff(&self, entry: &TimeActEntry, animation: &Arc<Animation>) -> Option<Arc<AnimationDiff>> {
        let open = self.open()?;
        open.diffs.animation(entry, animation, open.vanilla.as_deref()?)
    }

    pub fn animation_status(&self, entry: &TimeActEntry, animation: &Arc<Animation>) -> VanillaStatus {
        self.animation_diff(entry, animation).map_or(VanillaStatus::None, |diff| diff.status)
    }

    /// The game's version of an animation.
    pub fn vanilla_animation(
        &self,
        entry: &TimeActEntry,
        animation: &Animation,
    ) -> Option<&sb_scripts::tae::Animation> {
        self.open()?.vanilla.as_ref()?.entry(entry)?.time_act()?.animation(animation.data.id)
    }
}

impl OpenSource {
    pub(super) fn new(doc: DocId, entries: Vec<TimeActEntry>) -> Self {
        Self {
            doc,
            entries,
            pending: BTreeMap::new(),
            structure: Mark::default(),
            was_edited: false,
            vanilla: None,
            diffs: DiffCache::default(),
            written_files: 0,
        }
    }

    /// Whether its objects changed since they were saved, also when the change was only shown for a moment, such as while
    /// a value was dragged. Whether the user has to save it is what its document says.
    pub fn is_unsaved(&self) -> bool {
        self.has_changed_entries() || !self.pending.is_empty()
    }

    /// The time acts are the list that the binder gets, so an empty one would remove all.
    pub(super) fn can_save_unmodified(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Goes up when a save has written imported animation files: what was read from the binders before is old.
    pub fn animation_files_version(&self) -> u32 {
        self.written_files
    }

    /// The binder of the time acts has to be written.
    pub(super) fn has_changed_entries(&self) -> bool {
        self.structure.is_unsaved() || self.entries.iter().any(TimeActEntry::is_unsaved)
    }

    /// `None` until it is read, or when it can't be.
    pub fn vanilla(&self) -> Option<&Arc<VanillaSource>> {
        self.vanilla.as_ref()
    }

    pub(super) fn set_vanilla(&mut self, vanilla: Arc<VanillaSource>) {
        self.vanilla = Some(vanilla);
        self.diffs.clear();
    }

    pub(super) fn structure(&self) -> Mark {
        self.structure
    }

    pub(super) fn note_structure_saved(&mut self, saved: Mark) {
        self.structure.note_saved(saved);
    }

    /// Files that were imported again since stay.
    pub(super) fn note_pending_saved(&mut self, written: &[Arc<PendingAnimationFile>]) {
        self.written_files += u32::from(!written.is_empty());
        for file in written {
            if self.pending.get(&file.id).is_some_and(|pending| Arc::ptr_eq(pending, file)) {
                self.pending.remove(&file.id);
            }
        }
    }

    pub(super) fn entry_mut(&mut self, uid: u32) -> Option<&mut TimeActEntry> {
        self.entries.iter_mut().find(|entry| entry.uid == uid)
    }

    fn changed_structure(&mut self) {
        self.structure.touch();
        self.was_edited = true;
    }
}

impl TimeActBanks {
    pub(super) fn new(scan: Scan) -> Self {
        Self { scan, ..Self::default() }
    }

    pub fn is_scanning(&self) -> bool {
        self.scan.is_running()
    }

    fn list(&self, kind: SourceKind) -> &Vec<u32> {
        match kind {
            SourceKind::Character => &self.characters,
            SourceKind::Asset => &self.assets,
            SourceKind::Behavior => &self.behaviors,
        }
    }

    /// Those of one tab, in the order of the files.
    pub fn sources(&self, kind: SourceKind) -> impl DoubleEndedIterator<Item = &TimeActSource> {
        self.list(kind).iter().filter_map(|uid| self.sources.get(uid))
    }

    /// Those of every tab: the characters first, then the assets.
    pub fn all_sources(&self) -> impl Iterator<Item = &TimeActSource> {
        self.model_sources().chain(self.sources(SourceKind::Behavior))
    }

    /// Those with animations, which other editors name by the model.
    pub fn model_sources(&self) -> impl Iterator<Item = &TimeActSource> {
        self.sources(SourceKind::Character).chain(self.sources(SourceKind::Asset))
    }

    pub fn source(&self, uid: u32) -> Result<&TimeActSource> {
        self.sources.get(&uid).ok_or_else(gone)
    }

    /// Case doesn't count.
    pub fn source_at(&self, path: &VfsPath) -> Option<&TimeActSource> {
        self.all_sources().find(|source| source.path == *path)
    }

    pub(super) fn open_mut(&mut self, source: u32) -> Option<&mut OpenSource> {
        self.sources.get_mut(&source)?.open.as_mut()
    }

    pub(super) fn add(&mut self, source: TimeActSource, at: Option<usize>) {
        let list = match source.rules.kind {
            SourceKind::Character => &mut self.characters,
            SourceKind::Asset => &mut self.assets,
            SourceKind::Behavior => &mut self.behaviors,
        };
        list.insert(at.unwrap_or(list.len()), source.uid);
        self.sources.insert(source.uid, source);
    }

    pub(super) fn set_open(&mut self, source: u32, open: OpenSource) {
        for entry in &open.entries {
            self.own_entry(source, entry);
        }
        if let Some(source) = self.sources.get_mut(&source) {
            source.open = Some(open);
        }
    }

    pub(super) fn set_closed(&mut self, source: u32) -> Option<OpenSource> {
        let open = self.sources.get_mut(&source)?.open.take()?;
        self.owners.retain(|owner| owner.source != source);
        Some(open)
    }

    /// The source that a view shows. It may not be open yet.
    pub fn shown(&self, view: u32) -> Option<u32> {
        self.shown.get(&view).copied()
    }

    /// The views that show a source.
    pub fn views_of(&self, source: u32) -> impl Iterator<Item = u32> + '_ {
        self.shown.iter().filter(move |(_, shown)| **shown == source).map(|(view, _)| *view)
    }

    /// Notes what a view shows, for a save of the current file. Gives what it showed before.
    pub fn show(&mut self, view: u32, source: Option<u32>) -> Option<u32> {
        match source {
            Some(source) => self.shown.insert(view, source),
            None => self.shown.remove(&view),
        }
    }

    /// Everything open is written on the next save.
    pub(super) fn touch_all(&mut self) {
        let open = self.sources.values_mut().filter_map(|source| source.open.as_mut());
        for open in open.filter(|open| open.can_save_unmodified()) {
            open.entries.iter_mut().for_each(TimeActEntry::touch);
            open.changed_structure();
        }
    }

    /// No view shows it, and nothing else needs it.
    pub(super) fn can_close(&self, source: u32) -> bool {
        let open = self.sources.get(&source).and_then(TimeActSource::open);
        let is_shown = self.views_of(source).next().is_some();
        !is_shown && open.is_some_and(|open| !open.was_edited && !open.is_unsaved())
    }

    /// The time act, animation or event with this id. `None` when it is gone.
    pub fn find(&self, uid: u32) -> Option<Place<'_>> {
        let owner = self.owners.get(uid)?;
        let source = self.sources.get(&owner.source)?;
        let entry = source.entry(owner.entry)?;
        let mut place = Place { source, entry, animation: None, event: None };
        let Some(animation) = owner.animation else { return Some(place) };
        let animation = entry.time_act.as_ref()?.animation(animation)?;
        place.animation = Some(animation);
        if uid != animation.uid {
            place.event = Some(animation.event(uid)?);
        }
        Some(place)
    }

    pub fn find_entry(&self, uid: u32) -> Result<(&TimeActSource, &TimeActEntry)> {
        let place = self.find(uid).filter(|place| place.animation.is_none());
        place.map(|place| (place.source, place.entry)).ok_or_else(gone)
    }

    pub fn find_animation(&self, uid: u32) -> Result<(&TimeActSource, &TimeActEntry, &Arc<Animation>)> {
        let place = self.find(uid).filter(|place| place.event.is_none()).ok_or_else(gone)?;
        Ok((place.source, place.entry, place.animation.ok_or_else(gone)?))
    }

    pub fn find_event(&self, uid: u32) -> Result<(&TimeActSource, &TimeActEntry, &Arc<Animation>, &Event)> {
        let place = self.find(uid).ok_or_else(gone)?;
        Ok((place.source, place.entry, place.animation.ok_or_else(gone)?, place.event.ok_or_else(gone)?))
    }

    /// The source that a time act, animation or event is or was in. Also of one that isn't in it now.
    pub fn source_of(&self, uid: u32) -> Option<u32> {
        self.owners.get(uid).map(|owner| owner.source)
    }
}

/// For actions. Each of these counts as a change, also in an undo.
impl TimeActBanks {
    /// Makes the objects of a time act findable that is about to be added.
    pub fn own_entry(&mut self, source: u32, entry: &TimeActEntry) {
        self.owners.insert(entry.uid..entry.uid + 1, Owner { source, entry: entry.uid, animation: None });
        for animation in entry.time_act.iter().flat_map(|time_act| &time_act.animations) {
            self.own_animation(source, entry.uid, animation);
        }
    }

    /// Makes an animation findable that is about to be added, with its events.
    pub fn own_animation(&mut self, source: u32, entry: u32, animation: &Animation) {
        let owner = Owner { source, entry, animation: Some(animation.uid) };
        self.owners.insert(animation.uid..animation.uid + 1, owner);
        // The ids of its groups are in between
        let mut events = animation.events.iter().map(|event| event.uid);
        let Some(first) = events.next() else { return };
        let mut block = first..first + 1;
        for uid in events {
            if uid == block.end {
                block.end += 1;
            } else {
                self.owners.insert(std::mem::replace(&mut block, uid..uid + 1), owner);
            }
        }
        self.owners.insert(block, owner);
    }

    /// Makes an event findable that is about to be added to an animation.
    pub fn own_event(&mut self, animation: u32, event: u32) -> Result<()> {
        let owner = *self.owners.get(animation).ok_or_else(gone)?;
        self.owners.insert(event..event + 1, owner);
        Ok(())
    }

    pub fn doc_of(&self, uid: u32) -> Option<DocId> {
        let source = self.source_of(uid).unwrap_or(uid);
        self.sources.get(&source)?.open().map(|open| open.doc)
    }

    fn open_of(&mut self, source: u32) -> Result<&mut OpenSource> {
        self.open_mut(source).ok_or_else(gone)
    }

    /// Changes a time act that could be read.
    pub fn edit_time_act<R>(&mut self, entry: u32, edit: impl FnOnce(&mut TimeAct) -> Result<R>) -> Result<R> {
        let source = self.source_of(entry).ok_or_else(gone)?;
        let open = self.open_of(source)?;
        let entry = open.entry_mut(entry).ok_or_else(gone)?;
        let result = edit(entry.time_act.as_mut().ok_or_else(gone)?)?;
        entry.touch();
        open.was_edited = true;
        Ok(result)
    }

    /// Changes an animation, or its events and groups.
    pub fn edit_animation<R>(&mut self, uid: u32, edit: impl FnOnce(&mut Animation) -> Result<R>) -> Result<R> {
        let entry = self.owners.get(uid).map(|owner| owner.entry).ok_or_else(gone)?;
        self.edit_time_act(entry, |time_act| edit(time_act.animation_mut(uid).ok_or_else(gone)?))
    }

    pub fn edit_event<R>(&mut self, uid: u32, edit: impl FnOnce(&mut Event) -> Result<R>) -> Result<R> {
        let animation = self.owners.get(uid).and_then(|owner| owner.animation).ok_or_else(gone)?;
        self.edit_animation(animation, |animation| {
            let event = animation.events.iter_mut().find(|event| event.uid == uid);
            edit(event.ok_or_else(gone)?)
        })
    }

    /// Adds a time act at a place, or in the order of the binder IDs without one. Gives the place.
    pub fn insert_entry(&mut self, source: u32, entry: TimeActEntry, at: Option<usize>) -> Result<usize> {
        let open = self.open_of(source)?;
        let count = open.entries.len();
        let by_id = || open.entries.iter().position(|other| other.file.file_id > entry.file.file_id);
        let at = at.filter(|at| *at <= count).or_else(by_id).unwrap_or(count);
        open.entries.insert(at, entry);
        open.changed_structure();
        Ok(at)
    }

    /// Takes a time act out. Gives it with the place it was at.
    pub fn remove_entry(&mut self, uid: u32) -> Result<(TimeActEntry, usize)> {
        let source = self.source_of(uid).ok_or_else(gone)?;
        let open = self.open_of(source)?;
        let at = open.entries.iter().position(|entry| entry.uid == uid).ok_or_else(gone)?;
        open.changed_structure();
        Ok((open.entries.remove(at).taken_out(), at))
    }

    /// Puts a time act in the place of another, which it gives back. It is written again.
    pub fn replace_entry(&mut self, uid: u32, mut entry: TimeActEntry) -> Result<TimeActEntry> {
        let source = self.source_of(uid).ok_or_else(gone)?;
        let open = self.open_of(source)?;
        let old = open.entries.iter_mut().find(|entry| entry.uid == uid).ok_or_else(gone)?;
        entry.touch();
        let old = std::mem::replace(old, entry);
        open.changed_structure();
        Ok(old.taken_out())
    }

    /// Gives a time act another name and category, and puts it in order.
    pub fn rename_entry(&mut self, uid: u32, name: &str, category: i32) -> Result<()> {
        let source = self.source_of(uid).ok_or_else(gone)?;
        let (mut entry, _) = self.remove_entry(uid)?;
        entry.file = entry.file.sibling(name, category, entry.file.bytes.clone());
        // Under its new ID, because the file with the old one is removed
        entry.touch();
        self.insert_entry(source, entry, None).map(drop)
    }

    /// Adds an imported animation file, or removes the one with this full ID. Gives the one that was there.
    pub fn set_pending(
        &mut self,
        source: u32,
        id: i64,
        file: Option<Arc<PendingAnimationFile>>,
    ) -> Result<Option<Arc<PendingAnimationFile>>> {
        let open = self.open_of(source)?;
        open.was_edited = true;
        Ok(match file {
            Some(file) => open.pending.insert(id, file),
            None => open.pending.remove(&id),
        })
    }
}

/// What a new object needs of a project, in one step: `with_ids(project, count, |ids| ...)`.
pub fn with_ids<R>(project: &sb_contract::Project, count: usize, make: impl FnOnce(&mut Ids) -> R) -> Result<R> {
    let count = u32::try_from(count).map_err(|error| AppError::internal(error.to_string()))?;
    Ok(make(&mut Ids::new(project.ids(count))))
}

fn gone() -> AppError {
    AppError::not_found("It isn't there any more")
}
