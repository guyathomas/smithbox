use std::collections::HashSet;

use sb_contract::{Action, Changes, Description, Project, Result};
use sb_scripts::tae;

use super::{changed, described, revealing, revealing_again, revealing_new};
use crate::tae_data::{with_ids, Animation, TimeActBanks};
use crate::tae_edit::{words, TimeActViews};

/// Where a new animation goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationPlace {
    At(usize),
    /// In the order of the IDs, as the games store them.
    ById,
}

/// Animations of one time act that are added or removed, each with its place.
#[derive(Debug, Clone)]
struct Group {
    entry: u32,
    animations: Vec<(usize, u32)>,
}

fn ids_of(groups: &[Group]) -> Vec<u32> {
    groups.iter().flat_map(|group| &group.animations).map(|(_, animation)| *animation).collect()
}

fn entries_of(groups: &[Group]) -> Vec<u32> {
    groups.iter().map(|group| group.entry).collect()
}

/// Adds animations to time acts (`TimeActAddAnimationAction`, `TimeActMassAddAnimationsAction`).
pub struct AddAnimations {
    view: u32,
    groups: Vec<Group>,
    by_id: bool,
    /// Before the first time.
    new: Vec<(u32, Animation)>,
    is_mass: bool,
    description: Description,
}

impl AddAnimations {
    /// Selects the new animation when its time act is shown.
    pub fn new(project: &Project, view: u32, entry: u32, new: tae::Animation, place: AnimationPlace) -> Result<Self> {
        let (at, by_id) = match place {
            AnimationPlace::At(at) => (at, false),
            AnimationPlace::ById => (0, true),
        };
        let name = words(project, "TAE_History_Add_Animation", &[]);
        Self::make(project, view, vec![(entry, vec![(at, new)])], by_id, false, |_, _| name)
    }

    /// Adds many, each in the order of the IDs, and leaves the selection as it is.
    pub fn mass(project: &Project, view: u32, new: Vec<(u32, Vec<tae::Animation>)>) -> Result<Self> {
        let new = new.into_iter().filter(|(_, animations)| !animations.is_empty());
        let new = new.map(|(entry, animations)| (entry, animations.into_iter().map(|new| (0, new)).collect()));
        let name = |count, entries| words(project, "TAE_History_Mass_Add_Animations", &[&count, &entries]);
        Self::make(project, view, new.collect(), true, true, name)
    }

    /// Adds the game's animations that a time act lacks, which go to these places one after another, and selects the last.
    pub(super) fn restored(
        project: &Project,
        view: u32,
        entry: u32,
        animations: Vec<(usize, tae::Animation)>,
    ) -> Result<Self> {
        let name = |count, _| words(project, "TAE_History_Restore_Animations", &[&count]);
        Self::make(project, view, vec![(entry, animations)], false, false, name)
    }

    fn make(
        project: &Project,
        view: u32,
        animations: Vec<(u32, Vec<(usize, tae::Animation)>)>,
        by_id: bool,
        is_mass: bool,
        name: impl FnOnce(usize, usize) -> String,
    ) -> Result<Self> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let mut groups = Vec::new();
        let mut new = Vec::new();
        for (entry, animations) in animations {
            banks.find_entry(entry)?;
            let count = animations.iter().map(|(_, animation)| Animation::id_count(animation)).sum();
            let mut group = Group { entry, animations: Vec::new() };
            with_ids(project, count, |ids| {
                for (at, animation) in animations {
                    let animation = Animation::new(animation, ids);
                    group.animations.push((at, animation.uid));
                    new.push((entry, animation));
                }
            })?;
            groups.push(group);
        }
        let description = described(project, name(new.len(), groups.len()), entries_of(&groups));
        Ok(Self { view, groups, by_id, new, is_mass, description })
    }

    /// The new animations.
    pub fn animations(&self) -> Vec<u32> {
        ids_of(&self.groups)
    }
}

impl Action for AddAnimations {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (entry, animation) in self.new.drain(..) {
            banks.hold_animation(entry, animation)?;
        }
        for group in &self.groups {
            banks.edit_time_act(group.entry, |edit| {
                for (at, animation) in &group.animations {
                    match self.by_id {
                        true => edit.place_by_id(*animation),
                        false => edit.place_animation(*animation, *at),
                    }
                }
                Ok(())
            })?;
        }
        let (entries, ids) = (entries_of(&self.groups), ids_of(&self.groups));
        let last = ids.last().copied();
        let changes = changed(project, entries.clone(), ids)?;
        Ok(match (&entries[..], self.is_mass) {
            ([_], true) => revealing_again(project, changes, self.view, entries, redo),
            ([entry], false) => revealing_new(project, changes, self.view, *entry, last.into_iter().collect(), redo),
            _ => changes,
        })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let mut objects = entries_of(&self.groups);
        for group in self.groups.iter().rev() {
            let removed = take(project, group.entry, group.animations.iter().map(|(_, animation)| *animation))?;
            if !self.is_mass {
                TimeActViews::animations_went(project, group.entry, &removed)?;
                objects = successor(project, group.entry, &removed)?;
            }
        }
        TimeActViews::prune(project)?;
        let changes = changed(project, entries_of(&self.groups), ids_of(&self.groups))?;
        Ok(match self.groups.len() {
            1 => revealing(changes, self.view, objects),
            _ => changes,
        })
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Takes animations out of a time act. Gives them with their places, from the front.
fn take(project: &mut Project, entry: u32, animations: impl Iterator<Item = u32>) -> Result<Vec<(usize, u32)>> {
    let animations: HashSet<_> = animations.collect();
    project.parts.get_mut::<TimeActBanks>()?.edit_time_act(entry, |edit| {
        let all = edit.time_act.animations.iter().map(|animation| animation.uid).enumerate();
        let removed: Vec<_> = all.filter(|(_, animation)| animations.contains(animation)).collect();
        for (_, animation) in removed.iter().rev() {
            edit.take_animation(*animation);
        }
        Ok(removed)
    })
}

/// What is gone to after an animation was taken out: the one that took its place, or else the time act.
fn successor(project: &Project, entry: u32, removed: &[(usize, u32)]) -> Result<Vec<u32>> {
    let (_, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
    let next = match (removed, &found.time_act) {
        ([(at, _)], Some(time_act)) => time_act.animations.get(*at).or_else(|| time_act.animations.last()),
        _ => None,
    };
    Ok(vec![next.map_or(entry, |animation| animation.uid)])
}

/// Takes animations out of time acts. An undo puts each back where it was (`TimeActAddAnimationAction`,
/// `TimeActMassDeleteAnimationsAction`). When the selected one goes, the one that took its place is selected, so that one
/// after another can be deleted.
pub struct DeleteAnimations {
    view: u32,
    groups: Vec<Group>,
    is_mass: bool,
    /// What the view had selected, if it was one of these: the animation and its events.
    selected: Option<(u32, Vec<u32>)>,
    description: Description,
}

impl DeleteAnimations {
    pub fn new(project: &Project, view: u32, animation: u32) -> Result<Self> {
        let entry = project.parts.get::<TimeActBanks>()?.find_animation(animation)?.1.uid;
        let groups = vec![Group { entry, animations: vec![(0, animation)] }];
        let description = described(project, words(project, "TAE_History_Delete_Animation", &[]), [animation]);
        Ok(Self { view, groups, is_mass: false, selected: None, description })
    }

    /// `None` without animations.
    pub fn mass(project: &Project, view: u32, animations: &[u32]) -> Result<Option<Self>> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let mut groups: Vec<Group> = Vec::new();
        let mut seen = HashSet::new();
        for animation in animations.iter().filter(|animation| seen.insert(**animation)) {
            let entry = banks.find_animation(*animation)?.1.uid;
            match groups.iter_mut().find(|group| group.entry == entry) {
                Some(group) => group.animations.push((0, *animation)),
                None => groups.push(Group { entry, animations: vec![(0, *animation)] }),
            }
        }
        if groups.is_empty() {
            return Ok(None);
        }
        let name = words(project, "TAE_History_Mass_Delete_Animations", &[&seen.len(), &groups.len()]);
        let description = described(project, name, seen);
        Ok(Some(Self { view, groups, is_mass: true, selected: None, description }))
    }
}

impl Action for DeleteAnimations {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let ids = ids_of(&self.groups);
        self.selected = project.parts.get::<TimeActViews>()?.get(self.view).ok().and_then(|view| {
            let animation = view.animation().filter(|animation| ids.contains(animation))?;
            Some((animation, view.events().to_vec()))
        });
        for group in &mut self.groups {
            group.animations = take(project, group.entry, group.animations.iter().map(|(_, animation)| *animation))?;
            TimeActViews::animations_went(project, group.entry, &group.animations)?;
        }
        TimeActViews::prune(project)?;
        let changes = changed(project, entries_of(&self.groups), ids)?;
        let [Group { entry, animations }] = &self.groups[..] else { return Ok(changes) };
        let objects = if self.is_mass { vec![*entry] } else { successor(project, *entry, animations)? };
        Ok(revealing_again(project, changes, self.view, objects, redo))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for group in &self.groups {
            banks.edit_time_act(group.entry, |edit| {
                group.animations.iter().for_each(|(at, animation)| edit.place_animation(*animation, *at));
                Ok(())
            })?;
        }
        let ids = ids_of(&self.groups);
        let changes = changed(project, entries_of(&self.groups), ids.clone())?;
        let banks = project.parts.get::<TimeActBanks>()?;
        let shown = project.parts.get::<TimeActViews>()?.get(self.view).ok().and_then(|view| view.entry());
        // In a mass edit it is only selected again when its time act is still shown
        let selected = self.selected.as_ref().filter(|(animation, _)| {
            let entry = banks.find_animation(*animation).ok().map(|(_, entry, _)| entry.uid);
            !self.is_mass || self.groups.len() == 1 || entry == shown
        });
        let objects = match selected {
            Some((_, events)) if !events.is_empty() => events.clone(),
            Some((animation, _)) => vec![*animation],
            None if !self.is_mass => ids,
            None if self.groups.len() == 1 => entries_of(&self.groups),
            None => return Ok(changes),
        };
        Ok(revealing(changes, self.view, objects))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
