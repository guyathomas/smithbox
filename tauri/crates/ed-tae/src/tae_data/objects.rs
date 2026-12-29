//! Changing the time acts of an open source, for the actions.
//!
//! In C#, an action holds the objects that it changes, so it can change them back when they are in no list any more: an
//! edit in one view is undone after the event was deleted in another. Here the actions hold ids. What they take out of a
//! list, and what they haven't put in yet, is in [`Removed`], and is changed there. It goes with the source.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{DocId, Result};

use super::model::{Animation, Event, TimeAct, TimeActEntry};
use super::sources::{gone, OpenSource, Owner, PendingAnimationFile, TimeActBanks};

/// The objects of a source that are in none of its lists.
#[derive(Debug, Default)]
pub(super) struct Removed {
    entries: HashMap<u32, TimeActEntry>,
    animations: HashMap<u32, Arc<Animation>>,
    events: HashMap<u32, Event>,
}

/// An animation that is being changed, with its events that were taken out.
pub struct AnimationEdit<'a> {
    pub animation: &'a mut Animation,
    removed: &'a mut HashMap<u32, Event>,
}

impl AnimationEdit<'_> {
    /// Also one that was taken out.
    pub fn event(&mut self, uid: u32) -> Result<&mut Event> {
        match self.animation.event_index(uid) {
            Some(at) => Ok(&mut self.animation.events[at]),
            None => self.removed.get_mut(&uid).ok_or_else(gone),
        }
    }

    /// Puts an event at a place, or at the end when there aren't so many.
    pub fn place_event(&mut self, uid: u32, at: usize) {
        if let Some(event) = self.removed.remove(&uid) {
            let at = at.min(self.animation.events.len());
            self.animation.events.insert(at, event);
        }
    }

    /// Gives the place it was at. `None` when it wasn't there.
    pub fn take_event(&mut self, uid: u32) -> Option<usize> {
        let at = self.animation.event_index(uid)?;
        self.removed.insert(uid, self.animation.events.remove(at));
        Some(at)
    }

    /// Makes these the events of the animation. Gives those that were.
    pub fn set_events(&mut self, uids: &[u32]) -> Vec<u32> {
        let old = std::mem::take(&mut self.animation.events);
        let old_uids = old.iter().map(|event| event.uid).collect();
        self.removed.extend(old.into_iter().map(|event| (event.uid, event)));
        self.animation.events = uids.iter().filter_map(|uid| self.removed.remove(uid)).collect();
        old_uids
    }
}

/// A time act that is being changed, with its animations that were taken out.
pub struct TimeActEdit<'a> {
    pub time_act: &'a mut TimeAct,
    removed: &'a mut HashMap<u32, Arc<Animation>>,
}

impl TimeActEdit<'_> {
    /// Puts an animation at a place, or at the end when there aren't so many.
    pub fn place_animation(&mut self, uid: u32, at: usize) {
        if let Some(animation) = self.removed.remove(&uid) {
            let at = at.min(self.time_act.animations.len());
            self.time_act.animations.insert(at, animation);
        }
    }

    /// Puts an animation where its ID belongs.
    pub fn place_by_id(&mut self, uid: u32) {
        if let Some(id) = self.removed.get(&uid).map(|animation| animation.data.id) {
            self.place_animation(uid, self.time_act.place_for(id));
        }
    }

    /// Gives the place it was at. `None` when it wasn't there.
    pub fn take_animation(&mut self, uid: u32) -> Option<usize> {
        let at = self.time_act.animation_index(uid)?;
        self.removed.insert(uid, self.time_act.animations.remove(at));
        Some(at)
    }

    /// Makes these the animations of the time act. Gives those that were.
    pub fn set_animations(&mut self, uids: &[u32]) -> Vec<u32> {
        let old = std::mem::take(&mut self.time_act.animations);
        let old_uids = old.iter().map(|animation| animation.uid).collect();
        self.removed.extend(old.into_iter().map(|animation| (animation.uid, animation)));
        self.time_act.animations = uids.iter().filter_map(|uid| self.removed.remove(uid)).collect();
        old_uids
    }
}

/// Each of these counts as a change, also in an undo.
impl TimeActBanks {
    pub fn doc_of(&self, uid: u32) -> Option<DocId> {
        let source = self.source_of(uid).unwrap_or(uid);
        self.source(source).ok()?.open().map(|open| open.doc)
    }

    /// Makes the objects of a time act findable.
    pub(super) fn own_entry(&mut self, source: u32, entry: &TimeActEntry) {
        self.owners.insert(entry.uid..entry.uid + 1, Owner { source, entry: entry.uid, animation: None });
        for animation in entry.time_act.iter().flat_map(|time_act| &time_act.animations) {
            self.own_animation(source, entry.uid, animation);
        }
    }

    fn own_animation(&mut self, source: u32, entry: u32, animation: &Animation) {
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

    /// Takes a new time act of a source. It isn't in the list yet: [`place_entry`](Self::place_entry) puts it there.
    pub fn hold_entry(&mut self, source: u32, entry: TimeActEntry) -> Result<()> {
        self.own_entry(source, &entry);
        self.open_of(source)?.removed.entries.insert(entry.uid, entry);
        Ok(())
    }

    /// Takes a new animation of a time act. It isn't in the list yet.
    pub fn hold_animation(&mut self, entry: u32, animation: Animation) -> Result<()> {
        let source = self.source_of(entry).ok_or_else(gone)?;
        self.own_animation(source, entry, &animation);
        self.open_of(source)?.removed.animations.insert(animation.uid, Arc::new(animation));
        Ok(())
    }

    /// Takes a new event of an animation. It isn't in the list yet.
    pub fn hold_event(&mut self, animation: u32, event: Event) -> Result<()> {
        let owner = *self.owners.get(animation).ok_or_else(gone)?;
        self.owners.insert(event.uid..event.uid + 1, owner);
        self.open_of(owner.source)?.removed.events.insert(event.uid, event);
        Ok(())
    }

    fn open_of(&mut self, source: u32) -> Result<&mut OpenSource> {
        self.open_mut(source).ok_or_else(gone)
    }

    /// Changes a time act that could be read, or its list of animations.
    pub fn edit_time_act<R>(&mut self, entry: u32, edit: impl FnOnce(&mut TimeActEdit) -> Result<R>) -> Result<R> {
        let source = self.source_of(entry).ok_or_else(gone)?;
        let OpenSource { entries, removed, was_edited, .. } = self.open_of(source)?;
        let entry = find_entry(entries, &mut removed.entries, entry)?;
        let time_act = entry.time_act.as_mut().ok_or_else(gone)?;
        let result = edit(&mut TimeActEdit { time_act, removed: &mut removed.animations })?;
        entry.touch();
        *was_edited = true;
        Ok(result)
    }

    /// Changes an animation, or its events and groups.
    pub fn edit_animation<R>(&mut self, uid: u32, edit: impl FnOnce(&mut AnimationEdit) -> Result<R>) -> Result<R> {
        let owner = *self.owners.get(uid).ok_or_else(gone)?;
        let OpenSource { entries, removed, was_edited, .. } = self.open_of(owner.source)?;
        let entry = find_entry(entries, &mut removed.entries, owner.entry)?;
        let time_act = entry.time_act.as_mut().ok_or_else(gone)?;
        let animation = match time_act.animation_index(uid) {
            Some(at) => &mut time_act.animations[at],
            None => removed.animations.get_mut(&uid).ok_or_else(gone)?,
        };
        let animation = Arc::make_mut(animation);
        let result = edit(&mut AnimationEdit { animation, removed: &mut removed.events })?;
        entry.touch();
        *was_edited = true;
        Ok(result)
    }

    /// An animation that is there or was taken out.
    pub fn animation(&self, uid: u32) -> Option<&Animation> {
        let owner = self.owners.get(uid)?;
        let open = self.source(owner.source).ok()?.open()?;
        let entry = open.entries.iter().find(|entry| entry.uid == owner.entry);
        let entry = entry.or_else(|| open.removed.entries.get(&owner.entry))?;
        let listed = entry.time_act.as_ref()?.animation(uid);
        listed.or_else(|| open.removed.animations.get(&uid)).map(|animation| &**animation)
    }

    /// The animation that an event is or was in.
    pub fn animation_of(&self, event: u32) -> Option<u32> {
        self.owners.get(event)?.animation
    }

    /// The time act that an animation or event is or was in.
    pub fn entry_of(&self, uid: u32) -> Result<u32> {
        self.owners.get(uid).map(|owner| owner.entry).ok_or_else(gone)
    }

    pub fn edit_event<R>(&mut self, uid: u32, edit: impl FnOnce(&mut Event) -> Result<R>) -> Result<R> {
        let animation = self.animation_of(uid).ok_or_else(gone)?;
        self.edit_animation(animation, |animation| edit(animation.event(uid)?))
    }

    /// Puts a time act at a place, or in the order of the binder IDs without one. Gives the place.
    pub fn place_entry(&mut self, uid: u32, at: Option<usize>) -> Result<usize> {
        let source = self.source_of(uid).ok_or_else(gone)?;
        let open = self.open_of(source)?;
        let Some(entry) = open.removed.entries.remove(&uid) else {
            return open.entries.iter().position(|entry| entry.uid == uid).ok_or_else(gone);
        };
        let count = open.entries.len();
        let by_id = || open.entries.iter().position(|other| other.file.file_id > entry.file.file_id);
        let at = at.filter(|at| *at <= count).or_else(by_id).unwrap_or(count);
        open.entries.insert(at, entry);
        open.changed_structure();
        Ok(at)
    }

    /// Takes a time act out. Gives the place it was at. `None` when it wasn't there.
    pub fn take_entry(&mut self, uid: u32) -> Result<Option<usize>> {
        let source = self.source_of(uid).ok_or_else(gone)?;
        let open = self.open_of(source)?;
        let Some(at) = open.entries.iter().position(|entry| entry.uid == uid) else { return Ok(None) };
        open.removed.entries.insert(uid, open.entries.remove(at).taken_out());
        open.changed_structure();
        Ok(Some(at))
    }

    /// Puts a time act that isn't in the list in the place of another. It is written again.
    pub fn replace_entry(&mut self, old: u32, new: u32) -> Result<()> {
        let source = self.source_of(old).ok_or_else(gone)?;
        let open = self.open_of(source)?;
        let Some(entry) = open.entries.iter_mut().find(|entry| entry.uid == old) else { return Ok(()) };
        let mut replacement = open.removed.entries.remove(&new).ok_or_else(gone)?;
        replacement.touch();
        open.removed.entries.insert(old, std::mem::replace(entry, replacement).taken_out());
        open.changed_structure();
        Ok(())
    }

    /// Gives a time act another name and category, and puts it at a place, or in order without one. Gives the place that it
    /// was at.
    pub fn rename_entry(&mut self, uid: u32, name: &str, category: i32, at: Option<usize>) -> Result<Option<usize>> {
        let source = self.source_of(uid).ok_or_else(gone)?;
        let before = self.take_entry(uid)?;
        let entry = self.open_of(source)?.removed.entries.get_mut(&uid).ok_or_else(gone)?;
        entry.file = entry.file.sibling(name, category, entry.file.bytes.clone());
        // Under its new ID, because the file with the old one is removed
        entry.touch();
        if before.is_some() {
            self.place_entry(uid, at)?;
        }
        Ok(before)
    }

    /// Adds an imported animation file, or removes the one with this full ID. Gives the one that was there.
    pub fn set_pending(
        &mut self,
        source: u32,
        id: i64,
        file: Option<Arc<PendingAnimationFile>>,
    ) -> Result<Option<Arc<PendingAnimationFile>>> {
        self.put_pending(source, id, file, false)
    }

    pub(crate) fn put_pending(
        &mut self,
        source: u32,
        id: i64,
        file: Option<Arc<PendingAnimationFile>>,
        replay: bool,
    ) -> Result<Option<Arc<PendingAnimationFile>>> {
        let open = self.open_of(source)?;
        if let Some(file) = &file {
            if file.id != id {
                return Err(gone());
            }
            // An import over a pending clip only reviewed the pending data. Undo and redo
            // also keep the original review, including any successful partial writes.
            if !replay && !open.pending.contains_key(&id) {
                open.reviewed.insert(id, Default::default());
            }
            let mut reviewed = open.reviewed.entry(id).or_default().lock();
            for copy in file.reviewed.iter() {
                if !reviewed.iter().any(|old| old.binder == copy.binder) {
                    reviewed.push(copy.clone());
                }
            }
        }
        open.was_edited = true;
        Ok(match file {
            Some(file) => open.pending.insert(id, file),
            None => open.pending.remove(&id),
        })
    }
}

fn find_entry<'a>(
    entries: &'a mut [TimeActEntry],
    removed: &'a mut HashMap<u32, TimeActEntry>,
    uid: u32,
) -> Result<&'a mut TimeActEntry> {
    let listed = entries.iter_mut().find(|entry| entry.uid == uid);
    listed.or_else(|| removed.get_mut(&uid)).ok_or_else(gone)
}
