use std::collections::HashMap;

use sb_contract::{Action, AppError, Changes, Description, Project, Result, VanillaStatus};
use sb_scripts::tae::{AnimMiniHeader, Tae};

use super::{changed, described, revealing_again, AddAnimations, EditEvents};
use crate::tae_data::{with_ids, Animation, EventGroup, TimeActBanks, TimeActEntry, TimeActSource};
use crate::tae_edit::{words, TimeActViews};

/// Puts the animations of a time act in the order of their IDs, in which the games store them
/// (`TimeActSortAnimationsAction`).
pub struct ReorderAnimations {
    view: u32,
    entry: u32,
    /// The order it had.
    old: Vec<u32>,
    description: Description,
}

impl ReorderAnimations {
    /// `None` when they are in order.
    pub fn sorted(project: &Project, view: u32, entry: u32) -> Result<Option<Self>> {
        let (_, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
        let animations = found.time_act.iter().flat_map(|time_act| &time_act.animations);
        if animations.is_sorted_by_key(|animation| animation.data.id) {
            return Ok(None);
        }
        let description = described(project, words(project, "TAE_History_Sort_Animations", &[]), [entry]);
        Ok(Some(Self { view, entry, old: Vec::new(), description }))
    }

    fn done(&self, project: &Project, again: bool) -> Result<Changes> {
        let changes = changed(project, [self.entry], self.old.clone())?;
        Ok(revealing_again(project, changes, self.view, vec![self.entry], again))
    }
}

impl Action for ReorderAnimations {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.old = project.parts.get_mut::<TimeActBanks>()?.edit_time_act(self.entry, |edit| {
            let animations = &mut edit.time_act.animations;
            let old = animations.iter().map(|animation| animation.uid).collect();
            animations.sort_by_key(|animation| animation.data.id);
            Ok(old)
        })?;
        self.done(project, redo)
    }

    /// Those that another view added since keep their places.
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.edit_time_act(self.entry, |edit| {
            let animations = &mut edit.time_act.animations;
            let places: HashMap<_, _> = self.old.iter().enumerate().map(|(at, uid)| (*uid, at)).collect();
            let (at, mut sorted): (Vec<_>, Vec<_>) = animations
                .iter()
                .enumerate()
                .filter(|(_, animation)| places.contains_key(&animation.uid))
                .map(|(at, animation)| (at, animation.clone()))
                .unzip();
            sorted.sort_by_key(|animation| places[&animation.uid]);
            at.into_iter().zip(sorted).for_each(|(at, animation)| animations[at] = animation);
            Ok(())
        })?;
        self.done(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Puts an animation back as the game has it: its header, file name, events and groups (`TimeActRevertAnimationAction`).
pub struct RevertAnimation {
    view: u32,
    animation: u32,
    /// What it is about to get.
    header: AnimMiniHeader,
    file_name: String,
    events: Vec<u32>,
    groups: Vec<EventGroup>,
    /// Before the first time.
    new: Option<Animation>,
    description: Description,
}

impl RevertAnimation {
    /// `None` when the game doesn't have it, or it is the same.
    pub fn new(project: &Project, view: u32, animation: u32) -> Result<Option<Self>> {
        let (source, entry, of) = project.parts.get::<TimeActBanks>()?.find_animation(animation)?;
        let vanilla = source.vanilla_animation(entry, of);
        let is_modified = source.animation_status(entry, of) == VanillaStatus::Modified;
        let Some(vanilla) = vanilla.filter(|_| is_modified) else { return Ok(None) };
        let copy = vanilla.copy_as(of.data.id, vanilla.anim_file_name.clone());
        let new = with_ids(project, Animation::id_count(&copy), |ids| Animation::new(copy, ids))?;
        Ok(Some(Self {
            view,
            animation,
            header: new.data.mini_header.clone(),
            file_name: new.data.anim_file_name.clone(),
            events: new.events.iter().map(|event| event.uid).collect(),
            groups: new.groups.clone(),
            new: Some(new),
            description: described(project, words(project, "TAE_History_Revert_Animation", &[]), [animation]),
        }))
    }

    fn swap(&mut self, project: &mut Project, again: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for event in self.new.take().into_iter().flat_map(|new| new.events) {
            banks.hold_event(self.animation, event)?;
        }
        let mut ids = self.events.clone();
        banks.edit_animation(self.animation, |edit| {
            std::mem::swap(&mut self.header, &mut edit.animation.data.mini_header);
            std::mem::swap(&mut self.file_name, &mut edit.animation.data.anim_file_name);
            std::mem::swap(&mut self.groups, &mut edit.animation.groups);
            self.events = edit.set_events(&self.events);
            Ok(())
        })?;
        TimeActViews::prune(project)?;
        ids.extend(&self.events);
        ids.push(self.animation);
        let changes = changed(project, [self.animation], ids)?;
        Ok(revealing_again(project, changes, self.view, vec![self.animation], again))
    }
}

impl Action for RevertAnimation {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.swap(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Puts a time act back as the game has it (`TimeActRevertTimeActAction`). The animation with the ID of the selected one
/// stays selected.
pub struct RevertTimeAct {
    view: u32,
    entry: u32,
    /// What it is about to get: all but the animations.
    data: Tae,
    animations: Vec<u32>,
    /// Before the first time.
    new: Vec<Animation>,
    description: Description,
}

impl RevertTimeAct {
    /// `None` when the game doesn't have it, or it is the same, or one of them can't be read.
    pub fn new(project: &Project, view: u32, entry: u32) -> Result<Option<Self>> {
        let (source, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
        if source.entry_status(found) != VanillaStatus::Modified || found.time_act.is_none() {
            return Ok(None);
        }
        let vanilla = source.open().and_then(|open| open.vanilla()?.entry(found));
        let Some(vanilla) = vanilla.and_then(|vanilla| vanilla.time_act()) else {
            let message = words(project, "TAE_Vanilla_Revert_Failed", &[&found.file.name]);
            return Err(AppError::invalid(message));
        };
        let mut data = vanilla.data.clone();
        let animations = std::mem::take(&mut data.animations);
        let count = animations.iter().map(Animation::id_count).sum();
        let new: Vec<_> = with_ids(project, count, |ids| {
            animations.into_iter().map(|animation| Animation::new(animation, ids)).collect()
        })?;
        Ok(Some(Self {
            view,
            entry,
            data,
            animations: new.iter().map(|animation| animation.uid).collect(),
            new,
            description: described(project, words(project, "TAE_History_Revert_TimeAct", &[]), [entry]),
        }))
    }

    fn swap(&mut self, project: &mut Project, again: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for animation in self.new.drain(..) {
            banks.hold_animation(self.entry, animation)?;
        }
        let mut ids = self.animations.clone();
        let old_ids: HashMap<_, _> = banks.edit_time_act(self.entry, |edit| {
            std::mem::swap(&mut self.data, &mut edit.time_act.data);
            let ids = edit.time_act.animations.iter().map(|animation| (animation.uid, animation.data.id)).collect();
            self.animations = edit.set_animations(&self.animations);
            Ok(ids)
        })?;
        TimeActViews::animations_read_again(project, self.entry, |animation| old_ids.get(&animation).copied())?;
        ids.extend(&self.animations);
        ids.push(self.entry);
        let changes = changed(project, [self.entry], ids)?;
        Ok(revealing_again(project, changes, self.view, vec![self.entry], again))
    }
}

impl Action for RevertTimeAct {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.swap(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Adds the game's animations again that a time act lacks, in the order of the IDs. `None` when it has all of them.
pub fn restore_removed(project: &Project, view: u32, entry: u32) -> Result<Option<AddAnimations>> {
    let (source, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
    let Some(time_act) = &found.time_act else { return Ok(None) };
    let mut removed = removed_animations(source, found);
    if removed.is_empty() {
        return Ok(None);
    }
    removed.sort_by_key(|animation| animation.id);
    let mut ids: Vec<_> = time_act.animations.iter().map(|animation| animation.data.id).collect();
    ids.sort_unstable();
    // Those before it in this list have lower IDs, so they are all in front of it
    let animations = removed.iter().enumerate().map(|(n, vanilla)| {
        let at = ids.partition_point(|id| *id < vanilla.id) + n;
        (at, vanilla.copy_as(vanilla.id, vanilla.anim_file_name.clone()))
    });
    AddAnimations::restored(project, view, entry, animations.collect()).map(Some)
}

/// The game's animations that a time act no longer has (`TimeActRevert.GetRemovedAnimations`).
pub fn removed_animations<'a>(source: &'a TimeActSource, entry: &TimeActEntry) -> Vec<&'a sb_scripts::tae::Animation> {
    let diff = source.entry_diff(entry, true).filter(|diff| diff.status == VanillaStatus::Modified);
    let vanilla = source.open().and_then(|open| open.vanilla()?.entry(entry)?.time_act());
    let (Some(diff), Some(vanilla)) = (diff, vanilla) else { return Vec::new() };
    diff.removed_animations.iter().filter_map(|at| vanilla.data.animations.get(*at)).collect()
}

/// Puts those of these events back that the game has in another form. `None` when there are none. They are of one animation
/// (`TimeActRevert.RevertEvents`).
pub fn revert_events(project: &Project, view: u32, events: &[u32]) -> Result<Option<EditEvents>> {
    EditEvents::revert(project, view, &revertible_events(project.parts.get()?, events))
}

/// Those of these events of one animation that the game has in another form, with that.
pub fn revertible_events<'a>(banks: &'a TimeActBanks, events: &[u32]) -> Vec<(u32, &'a sb_scripts::tae::Event)> {
    let Some(first) = events.iter().find_map(|event| banks.find_event(*event).ok()) else { return Vec::new() };
    let (source, entry, animation, _) = first;
    let vanilla = source.vanilla_animation(entry, animation);
    let (Some(vanilla), Some(diff)) = (vanilla, source.animation_diff(entry, animation)) else { return Vec::new() };
    let matched = diff.events(animation, Some(vanilla));
    let revertible = events.iter().filter_map(|event| {
        let at = animation.event_index(*event)?;
        let pair = matched.pairs.get(at)?.as_ref().filter(|pair| !pair.is_same)?;
        Some((*event, vanilla.events.get(pair.other)?))
    });
    revertible.collect()
}
