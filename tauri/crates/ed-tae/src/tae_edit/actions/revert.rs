use std::collections::HashMap;

use sb_contract::{Action, AppError, Changes, Description, Project, Result, VanillaStatus};
use sb_scripts::tae::{AnimMiniHeader, Tae};

use super::{changed, described, revealing, AddAnimations, EditEvents};
use crate::tae_data::{with_ids, Animation, EventGroup, TimeActBanks, TimeActEntry, TimeActSource};
use crate::tae_edit::{words, TimeActViews};

/// Puts the animations of a time act in the order of their IDs, in which the games store them
/// (`TimeActSortAnimationsAction`).
pub struct ReorderAnimations {
    view: u32,
    entry: u32,
    /// The order it is about to get.
    order: Vec<u32>,
    description: Description,
}

impl ReorderAnimations {
    /// `None` when they are in order.
    pub fn sorted(project: &Project, view: u32, entry: u32) -> Result<Option<Self>> {
        let (_, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
        let mut animations: Vec<_> = found.time_act.iter().flat_map(|time_act| &time_act.animations).collect();
        if animations.is_sorted_by_key(|animation| animation.data.id) {
            return Ok(None);
        }
        animations.sort_by_key(|animation| animation.data.id);
        let order = animations.iter().map(|animation| animation.uid).collect();
        let description = described(project, words(project, "TAE_History_Sort_Animations", &[]), [entry]);
        Ok(Some(Self { view, entry, order, description }))
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        self.order = banks.edit_time_act(self.entry, |edit| Ok(edit.set_animations(&self.order)))?;
        TimeActViews::prune(project)?;
        Ok(revealing(changed(project, [self.entry], self.order.clone())?, self.view, vec![self.entry]))
    }
}

impl Action for ReorderAnimations {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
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

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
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
        Ok(revealing(changed(project, [self.animation], ids)?, self.view, vec![self.animation]))
    }
}

impl Action for RevertAnimation {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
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

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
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
        Ok(revealing(changed(project, [self.entry], ids)?, self.view, vec![self.entry]))
    }
}

impl Action for RevertTimeAct {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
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
    let Some(first) = events.first() else { return Ok(None) };
    let banks = project.parts.get::<TimeActBanks>()?;
    let (source, entry, animation, _) = banks.find_event(*first)?;
    let vanilla = source.vanilla_animation(entry, animation);
    let (Some(vanilla), Some(diff)) = (vanilla, source.animation_diff(entry, animation)) else { return Ok(None) };
    let matched = diff.events(animation, Some(vanilla));
    let revertible = events.iter().filter_map(|event| {
        let at = animation.event_index(*event)?;
        let pair = matched.pairs.get(at)?.as_ref().filter(|pair| !pair.is_same)?;
        Some((*event, vanilla.events.get(pair.other)?))
    });
    EditEvents::revert(project, view, &revertible.collect::<Vec<_>>())
}
