//! The comparison of an open source with the game's own copy of it (`TimeActVanillaSource.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_containers::ReadOptions;
use sb_contract::{Result, VanillaStatus};
use sb_scripts::tae::{self, Tae};

use super::compare::{
    animations_equal, event_lists_equal, groups_equal, headers_equal, match_events, mini_headers_equal, EventMatch,
};
use super::model::{Animation, TimeActEntry, TimeActFile};
use super::reading::for_each;

/// The time acts of a source as the game has them.
#[derive(Debug, Default)]
pub struct VanillaSource {
    /// The game has this source at all.
    pub is_there: bool,
    /// By binder ID.
    entries: HashMap<i32, VanillaEntry>,
}

/// One time act of the game. It is parsed when the source is opened if the project's is another, and otherwise when it is
/// compared for the first time.
#[derive(Debug)]
pub struct VanillaEntry {
    pub file: TimeActFile,
    options: ReadOptions,
    time_act: OnceLock<Option<VanillaTimeAct>>,
}

#[derive(Debug)]
pub struct VanillaTimeAct {
    pub data: Tae,
    /// The places of the animations by ID, the first of each.
    by_id: HashMap<i64, usize>,
}

impl VanillaSource {
    pub(super) fn new(files: Vec<TimeActFile>, options: ReadOptions) -> Self {
        let mut entries = HashMap::with_capacity(files.len());
        for file in files {
            entries.entry(file.file_id).or_insert_with(|| VanillaEntry { file, options, time_act: OnceLock::new() });
        }
        Self { is_there: true, entries }
    }

    /// Parses those that the time acts of the project have to be compared with. The others are the same to the byte.
    pub(super) fn prepare(&self, files: &[TimeActFile], check: &(dyn Fn() -> Result<()> + Sync)) -> Result<()> {
        let changed = files.iter().filter_map(|file| {
            let entry = self.entries.get(&file.file_id)?;
            (entry.file.bytes != file.bytes).then_some(entry)
        });
        for_each(&changed.collect::<Vec<_>>(), check, |entry| {
            entry.time_act();
        })
    }

    /// The game's version of a time act, found by its binder ID.
    pub fn entry(&self, entry: &TimeActEntry) -> Option<&VanillaEntry> {
        self.entries.get(&entry.file.file_id)
    }
}

impl VanillaEntry {
    /// `None` when it can't be read.
    pub fn time_act(&self) -> Option<&VanillaTimeAct> {
        let read = || {
            let (data, _) = sb_containers::read_file_with::<Tae>(&self.file.bytes, &self.options)
                .inspect_err(|error| tracing::warn!("The game's {} can't be read: {error}", self.file.name))
                .ok()?;
            let mut by_id = HashMap::with_capacity(data.animations.len());
            for (at, animation) in data.animations.iter().enumerate() {
                by_id.entry(animation.id).or_insert(at);
            }
            Some(VanillaTimeAct { data, by_id })
        };
        self.time_act.get_or_init(read).as_ref()
    }
}

impl VanillaTimeAct {
    pub fn animation(&self, id: i64) -> Option<&tae::Animation> {
        self.data.animations.get(*self.by_id.get(&id)?)
    }
}

/// A time act compared with the game's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDiff {
    /// `None` while the game's isn't known.
    pub status: VanillaStatus,
    /// The animations were counted. Otherwise only the status is known.
    pub is_detailed: bool,
    pub header_changed: bool,
    pub modified_animations: usize,
    pub added_animations: usize,
    /// The places of the game's animations that are gone.
    pub removed_animations: Vec<usize>,
}

/// An animation compared with the game's of the same ID in the same time act.
#[derive(Debug)]
pub struct AnimationDiff {
    pub status: VanillaStatus,
    pub mini_header_changed: bool,
    pub file_name_changed: bool,
    pub events_changed: bool,
    /// Only when the events are the same.
    pub groups_changed: bool,
    events: OnceLock<EventMatch>,
}

/// Comparisons that were made already.
#[derive(Debug, Default)]
pub(super) struct DiffCache(Mutex<Diffs>);

#[derive(Debug, Default)]
struct Diffs {
    /// By time act, with the state it was in. One that was saved is compared again, now by the bytes.
    entries: HashMap<u32, ((u64, bool), Arc<EntryDiff>)>,
    /// By animation, with the very animation and the time act of the game it was compared with.
    animations: HashMap<u32, (Arc<Animation>, i32, Arc<AnimationDiff>)>,
}

impl EntryDiff {
    fn new(status: VanillaStatus) -> Self {
        Self {
            status,
            is_detailed: false,
            header_changed: false,
            modified_animations: 0,
            added_animations: 0,
            removed_animations: Vec::new(),
        }
    }

    fn compare(entry: &TimeActEntry, vanilla: &VanillaSource, is_detailed: bool) -> Self {
        let Some(vanilla) = vanilla.entry(entry) else { return Self::new(VanillaStatus::Added) };
        // The usual case: the project doesn't have its own copy
        if !entry.is_unsaved() && entry.file.bytes == vanilla.file.bytes {
            return Self { is_detailed: true, ..Self::new(VanillaStatus::Unchanged) };
        }
        let (Some(time_act), Some(vanilla)) = (&entry.time_act, vanilla.time_act()) else {
            return Self::new(VanillaStatus::Modified);
        };
        let mut diff = Self::new(VanillaStatus::Modified);
        diff.header_changed = !headers_equal(&time_act.data, &vanilla.data);
        let mut ids = HashSet::with_capacity(time_act.animations.len());
        for animation in &time_act.animations {
            ids.insert(animation.data.id);
            match vanilla.animation(animation.data.id) {
                None => diff.added_animations += 1,
                Some(other) if !animations_equal(&**animation, other) => diff.modified_animations += 1,
                Some(_) => {}
            }
            // A list only needs to know whether anything differs
            if !is_detailed && diff.added_animations + diff.modified_animations > 0 {
                return diff;
            }
        }
        let others = vanilla.data.animations.iter().enumerate();
        diff.removed_animations = others.filter(|(_, other)| !ids.contains(&other.id)).map(|(at, _)| at).collect();
        diff.is_detailed = true;
        let is_same = !diff.header_changed
            && diff.added_animations + diff.modified_animations == 0
            && diff.removed_animations.is_empty();
        if is_same {
            diff.status = VanillaStatus::Unchanged;
        }
        diff
    }
}

impl AnimationDiff {
    fn new(status: VanillaStatus) -> Self {
        Self {
            status,
            mini_header_changed: false,
            file_name_changed: false,
            events_changed: false,
            groups_changed: false,
            events: OnceLock::new(),
        }
    }

    fn compare(animation: &Animation, vanilla: &tae::Animation) -> Self {
        let mut diff = Self::new(VanillaStatus::Unchanged);
        diff.mini_header_changed = !mini_headers_equal(&animation.data.mini_header, &vanilla.mini_header);
        diff.file_name_changed = animation.data.anim_file_name != vanilla.anim_file_name;
        diff.events_changed = !event_lists_equal(&animation.events, &vanilla.events);
        diff.groups_changed = !diff.events_changed && !groups_equal(animation, vanilla);
        if diff.mini_header_changed || diff.file_name_changed || diff.events_changed || diff.groups_changed {
            diff.status = VanillaStatus::Modified;
        }
        diff
    }
}

impl DiffCache {
    pub fn entry(&self, entry: &TimeActEntry, vanilla: &VanillaSource, is_detailed: bool) -> Arc<EntryDiff> {
        let state = (entry.changes(), entry.is_unsaved());
        let known = self.0.lock().entries.get(&entry.uid).cloned();
        let is_enough = |diff: &EntryDiff| diff.is_detailed || !is_detailed;
        match known {
            Some((compared, diff)) if compared == state && is_enough(&diff) => diff,
            _ => {
                let diff = Arc::new(EntryDiff::compare(entry, vanilla, is_detailed));
                self.0.lock().entries.insert(entry.uid, (state, diff.clone()));
                diff
            }
        }
    }

    /// `None` when the game's time act can't be read.
    pub fn animation(
        &self,
        entry: &TimeActEntry,
        animation: &Arc<Animation>,
        vanilla: &VanillaSource,
    ) -> Option<Arc<AnimationDiff>> {
        let Some(vanilla) = vanilla.entry(entry) else {
            return Some(Arc::new(AnimationDiff::new(VanillaStatus::Added)));
        };
        if let Some((compared, file_id, diff)) = self.0.lock().animations.get(&animation.uid) {
            if Arc::ptr_eq(compared, animation) && *file_id == vanilla.file.file_id {
                return Some(diff.clone());
            }
        }
        let diff = match vanilla.time_act()?.animation(animation.data.id) {
            Some(other) => AnimationDiff::compare(animation, other),
            None => AnimationDiff::new(VanillaStatus::Added),
        };
        let diff = Arc::new(diff);
        let known = (animation.clone(), vanilla.file.file_id, diff.clone());
        self.0.lock().animations.insert(animation.uid, known);
        Some(diff)
    }

    /// When a time act went, or the game's was read.
    pub fn clear(&self) {
        *self.0.lock() = Diffs::default();
    }
}

impl AnimationDiff {
    /// The events matched with the game's, worked out when first asked for.
    pub fn events(&self, animation: &Animation, vanilla: Option<&tae::Animation>) -> &EventMatch {
        let others = vanilla.map_or(&[][..], |vanilla| &vanilla.events);
        self.events.get_or_init(|| match_events(&animation.events, others))
    }
}
