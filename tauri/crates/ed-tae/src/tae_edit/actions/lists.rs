use std::collections::{HashMap, HashSet};

use sb_contract::{Action, Changes, Description, Project, Result};
use sb_scripts::tae;

use super::{changed, described, revealing, revealing_again, revealing_new};
use crate::tae_data::{with_ids, Event, EventGroup, TimeActAssets, TimeActBanks};
use crate::tae_edit::{event_name, words, TimeActViews};

/// An event that is about to be added, for an animation.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEvent {
    pub animation: u32,
    pub event: tae::Event,
}

/// Events that are added to one animation.
struct Added {
    animation: u32,
    events: Vec<u32>,
    groups: Vec<EventGroup>,
}

/// Adds events at the end of animations (`TimeActAddEventAction`, `TimeActAddEventsAction`, `TimeActMassAddEventsAction`).
pub struct AddEvents {
    view: u32,
    added: Vec<Added>,
    /// Before the first time.
    new: Vec<(u32, Event)>,
    is_mass: bool,
    description: Description,
}

impl AddEvents {
    /// Selects the new events, in this order, when their animation is shown. Their groups are made here. `None` without events.
    pub fn new(project: &Project, view: u32, events: Vec<NewEvent>) -> Result<Option<Self>> {
        Self::make(project, view, events, false)
    }

    /// Leaves the selection as it is.
    pub fn mass(project: &Project, view: u32, events: Vec<NewEvent>) -> Result<Option<Self>> {
        Self::make(project, view, events, true)
    }

    fn make(project: &Project, view: u32, events: Vec<NewEvent>, is_mass: bool) -> Result<Option<Self>> {
        let Some(first) = events.first() else { return Ok(None) };
        let banks = project.parts.get::<TimeActBanks>()?;
        let assets = project.parts.get::<TimeActAssets>()?;
        let (source, entry, _) = banks.find_animation(first.animation)?;
        let first = event_name(assets.def(&source.name).map(|def| &**def), &first.event, entry.big_endian());
        let count = events.len();

        let mut added: Vec<Added> = Vec::new();
        let mut places = HashMap::new();
        let mut new = Vec::with_capacity(count);
        with_ids(project, 2 * count, |ids| -> Result<()> {
            for NewEvent { animation, event } in events {
                let (_, entry, of) = banks.find_animation(animation)?;
                let format = entry.time_act.as_ref().map(|time_act| time_act.data.format);
                let group = format.and_then(|format| of.new_group(event.event_type, &assets.groups, format));
                let group = group.map(|data| EventGroup { uid: ids.take(), data });
                let event = Event::new(ids.take(), group.as_ref().map(|group| group.uid), event);
                let at = *places.entry(animation).or_insert_with(|| {
                    added.push(Added { animation, events: Vec::new(), groups: Vec::new() });
                    added.len() - 1
                });
                added[at].events.push(event.uid);
                added[at].groups.extend(group);
                new.push((animation, event));
            }
            Ok(())
        })??;
        let name = match (is_mass, count) {
            (true, _) => words(project, "TAE_History_Mass_Add_Events", &[&count, &added.len()]),
            (false, 1) => words(project, "TAE_History_Add_Event", &[&first]),
            (false, _) => words(project, "TAE_History_Add_Events", &[&count]),
        };
        let description = described(project, name, added.iter().map(|added| added.animation));
        Ok(Some(Self { view, added, new, is_mass, description }))
    }

    fn ids(&self) -> Vec<u32> {
        self.added.iter().flat_map(|added| &added.events).copied().collect()
    }

    fn animations(&self) -> Vec<u32> {
        self.added.iter().map(|added| added.animation).collect()
    }

    pub fn events(&self) -> Vec<u32> {
        self.ids()
    }
}

impl Action for AddEvents {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (animation, event) in self.new.drain(..) {
            banks.hold_event(animation, event)?;
        }
        for Added { animation, events, groups } in &self.added {
            banks.edit_animation(*animation, |edit| {
                edit.animation.groups.extend(groups.iter().cloned());
                events.iter().for_each(|event| edit.place_event(*event, usize::MAX));
                Ok(())
            })?;
        }
        let (animations, ids) = (self.animations(), self.ids());
        let changes = changed(project, animations.clone(), ids.clone())?;
        Ok(match (&animations[..], self.is_mass) {
            ([_], true) => revealing_again(project, changes, self.view, animations, redo),
            (_, true) => changes,
            ([first, ..], false) => revealing_new(project, changes, self.view, *first, ids, redo),
            ([], false) => changes,
        })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for Added { animation, events, groups } in self.added.iter().rev() {
            banks.edit_animation(*animation, |edit| {
                for event in events.iter().rev() {
                    edit.take_event(*event);
                }
                edit.animation.groups.retain(|group| groups.iter().all(|added| added.uid != group.uid));
                Ok(())
            })?;
        }
        TimeActViews::prune(project)?;
        let animations = self.animations();
        let changes = changed(project, animations.clone(), self.ids())?;
        Ok(match animations.len() {
            1 => revealing(changes, self.view, animations),
            _ => changes,
        })
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Takes events out of animations. An undo puts each back where it was (`TimeActDeleteEventsAction`,
/// `TimeActMassDeleteEventsAction`). Their groups stay.
pub struct DeleteEvents {
    view: u32,
    /// By animation, with the places from the front.
    removed: Vec<(u32, Vec<(usize, u32)>)>,
    /// As they were given: the first is selected as the first again.
    events: Vec<u32>,
    is_mass: bool,
    /// What the view had selected before a mass delete.
    selected: Vec<u32>,
    description: Description,
}

impl DeleteEvents {
    /// The events of one animation. Those that are gone are left out. `None` without events.
    pub fn new(project: &Project, view: u32, events: &[u32]) -> Result<Option<Self>> {
        Self::make(project, view, events, false)
    }

    /// Those of many animations. An undo selects what was selected before.
    pub fn mass(project: &Project, view: u32, events: &[u32]) -> Result<Option<Self>> {
        Self::make(project, view, events, true)
    }

    fn make(project: &Project, view: u32, events: &[u32], is_mass: bool) -> Result<Option<Self>> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let assets = project.parts.get::<TimeActAssets>()?;
        let mut seen = HashSet::new();
        let is_there = |event: &u32| banks.find_event(*event).is_ok();
        let events: Vec<_> = events.iter().copied().filter(is_there).filter(|event| seen.insert(*event)).collect();
        let Some(first) = events.first() else { return Ok(None) };
        let (source, entry, _, event) = banks.find_event(*first)?;
        let def = assets.def(&source.name).map(|def| &**def);
        let first = event_name(def, &event.data, entry.big_endian());
        let mut known = HashSet::new();
        let animations = events.iter().filter_map(|event| banks.animation_of(*event));
        let animations: Vec<_> = animations.filter(|animation| known.insert(*animation)).collect();
        let mut removed = Vec::with_capacity(animations.len());
        for animation in animations {
            let all = banks.find_animation(animation)?.2.events.iter().map(|event| event.uid).enumerate();
            removed.push((animation, all.filter(|(_, event)| seen.contains(event)).collect()));
        }
        let name = match (is_mass, events.len()) {
            (true, count) => words(project, "TAE_History_Mass_Delete_Events", &[&count, &removed.len()]),
            (false, 1) => words(project, "TAE_History_Delete_Event", &[&first]),
            (false, count) => words(project, "TAE_History_Delete_Events", &[&count]),
        };
        let description = described(project, name, removed.iter().map(|(animation, _)| *animation));
        Ok(Some(Self { view, removed, events, is_mass, selected: Vec::new(), description }))
    }

    fn animations(&self) -> Vec<u32> {
        self.removed.iter().map(|(animation, _)| *animation).collect()
    }
}

impl Action for DeleteEvents {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let shown = project.parts.get::<TimeActViews>()?.get(self.view);
        self.selected = shown.map(|view| view.events().to_vec()).unwrap_or_default();
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (animation, removed) in &mut self.removed {
            banks.edit_animation(*animation, |edit| {
                for (at, event) in removed.iter_mut().rev() {
                    *at = edit.take_event(*event).unwrap_or(*at);
                }
                Ok(())
            })?;
        }
        TimeActViews::prune(project)?;
        let animations = self.animations();
        let changes = changed(project, animations.clone(), self.events.clone())?;
        Ok(match animations.len() {
            1 => revealing_again(project, changes, self.view, animations, redo),
            _ => changes,
        })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for (animation, removed) in &self.removed {
            banks.edit_animation(*animation, |edit| {
                removed.iter().for_each(|(at, event)| edit.place_event(*event, *at));
                Ok(())
            })?;
        }
        let animations = self.animations();
        let changes = changed(project, animations.clone(), self.events.clone())?;
        if !self.is_mass {
            return Ok(revealing(changes, self.view, self.events.clone()));
        }
        let [animation] = animations[..] else {
            TimeActViews::restore_events(project, self.view, self.selected.clone())?;
            return Ok(changes);
        };
        let banks = project.parts.get::<TimeActBanks>()?;
        let is_there = |event: &u32| banks.find_event(*event).is_ok_and(|(_, _, of, _)| of.uid == animation);
        let selected: Vec<_> = self.selected.iter().copied().filter(is_there).collect();
        Ok(revealing(changes, self.view, if selected.is_empty() { animations } else { selected }))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Puts the events of animations that are in no group into groups of their own (`TimeActGroupEventsAction`). Files that
/// Smithbox saved before 2026-12-22 can have them.
pub struct GroupEvents {
    view: u32,
    animation: u32,
    /// With the group that each had, which isn't there, and its new one.
    changes: Vec<(u32, Option<u32>, EventGroup)>,
    description: Description,
}

impl GroupEvents {
    /// `None` when all events are in groups, or the animation doesn't use them.
    pub fn new(project: &Project, view: u32, animation: u32) -> Result<Option<Self>> {
        let (_, entry, of) = project.parts.get::<TimeActBanks>()?.find_animation(animation)?;
        let Some(format) = entry.time_act.as_ref().map(|time_act| time_act.data.format) else { return Ok(None) };
        let lookup = &project.parts.get::<TimeActAssets>()?.groups;
        let events: Vec<_> = of.events.iter().filter(|event| of.is_ungrouped(event)).collect();
        let changes = with_ids(project, events.len(), |ids| {
            let change = |event: &&Event| {
                let data = of.new_group(event.data.event_type, lookup, format)?;
                Some((event.uid, event.group, EventGroup { uid: ids.take(), data }))
            };
            events.iter().filter_map(change).collect::<Vec<_>>()
        })?;
        let name = words(project, "TAE_History_Group_Events", &[&changes.len()]);
        let description = described(project, name, [animation]);
        Ok((!changes.is_empty()).then_some(Self { view, animation, changes, description }))
    }

    fn done(&self, project: &Project, again: bool) -> Result<Changes> {
        let changes = changed(project, [self.animation], self.changes.iter().map(|(event, ..)| *event).collect())?;
        Ok(revealing_again(project, changes, self.view, vec![self.animation], again))
    }
}

impl Action for GroupEvents {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.edit_animation(self.animation, |edit| {
            for (event, _, group) in &self.changes {
                edit.event(*event)?.group = Some(group.uid);
                edit.animation.groups.push(group.clone());
            }
            Ok(())
        })?;
        self.done(project, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.edit_animation(self.animation, |edit| {
            for (event, old, group) in &self.changes {
                edit.event(*event)?.group = *old;
                edit.animation.groups.retain(|other| other.uid != group.uid);
            }
            Ok(())
        })?;
        self.done(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
