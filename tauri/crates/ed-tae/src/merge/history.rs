//! The editor keeps events and animations by UID even while they are out of their lists.
//! Swap the affected objects through the bank so older actions, selections and other views
//! still address the same objects after a merge, an undo or a redo.
use std::collections::{BTreeMap, VecDeque};
use std::mem::swap;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_scripts::tae::{self, Tae};

use super::apply::Applied;
use crate::tae_data::{with_ids, Animation, Event, EventGroup, TimeActBanks, TimeActEntry};
use crate::tae_edit::{words, TimeActViews};

struct Patch {
    uid: u32,
    data: tae::Animation,
    groups: Option<Vec<EventGroup>>,
    order: Option<Vec<u32>>,
    events: Vec<Event>,
}

pub(super) struct MergeAction {
    entry: u32,
    doc: DocId,
    description: Description,
    header: Option<Tae>,
    order: Option<Vec<u32>>,
    patches: Vec<Patch>,
    animations: Vec<Animation>,
    events: Vec<(u32, Event)>,
}

impl MergeAction {
    pub fn new(
        project: &Project,
        doc: DocId,
        entry: &TimeActEntry,
        mut result: Tae,
        applied: &Applied,
    ) -> Result<Self> {
        let original = entry.time_act.as_ref().ok_or_else(|| AppError::invalid("Unreadable time act"))?;
        let description =
            Description::new(words(project, "TAE_History_Merge_TimeAct", &[&entry.file.name, &applied.count]));
        let animations = std::mem::take(&mut result.animations);
        let mut action = Self {
            entry: entry.uid,
            doc,
            description,
            header: applied.header.then_some(result),
            order: None,
            patches: vec![],
            animations: vec![],
            events: vec![],
        };
        let mut prior = BTreeMap::<_, VecDeque<_>>::new();
        for animation in &original.animations {
            prior.entry(animation.data.id).or_default().push_back(animation);
        }
        let mut order = Vec::with_capacity(animations.len());
        for data in animations {
            let id = data.id;
            let Some(before) = prior.get_mut(&id).and_then(VecDeque::pop_front) else {
                let new = with_ids(project, Animation::id_count(&data), |ids| Animation::new(data, ids))?;
                order.push(new.uid);
                action.animations.push(new);
                continue;
            };
            order.push(before.uid);
            if !applied.animations.contains(&id) {
                continue;
            }
            let mut patch =
                Patch { uid: before.uid, data: before.data.clone(), order: None, groups: None, events: vec![] };
            patch.data.mini_header.clone_from(&data.mini_header);
            patch.data.anim_file_name.clone_from(&data.anim_file_name);
            let origins = applied.origins.get(&id);
            if origins.is_some() || applied.replaced.contains(&id) {
                let kept = if origins.is_some() { before.groups.len() } else { 0 };
                let count = data.event_groups.len() - kept + data.events.len()
                    - origins.map_or(0, |from| from.iter().flatten().count());
                with_ids(project, count, |ids| {
                    let mut groups = before.groups[..kept].to_vec();
                    groups.extend(
                        data.event_groups.into_iter().skip(kept).map(|data| EventGroup { uid: ids.take(), data }),
                    );
                    let mut order = Vec::with_capacity(data.events.len());
                    for (at, event) in data.events.into_iter().enumerate() {
                        let group = event.group.and_then(|i| groups.get(i)).map(|g| g.uid);
                        if let Some(index) = origins.and_then(|from| from[at]) {
                            let old = &before.events[index];
                            order.push(old.uid);
                            let edited = Event::new(old.uid, group, event);
                            if old != &edited {
                                patch.events.push(edited);
                            }
                        } else {
                            let new = Event::new(ids.take(), group, event);
                            order.push(new.uid);
                            action.events.push((before.uid, new));
                        }
                    }
                    if groups != before.groups {
                        patch.groups = Some(groups)
                    }
                    if !order.iter().copied().eq(before.events.iter().map(|e| e.uid)) {
                        patch.order = Some(order)
                    }
                })?;
            }
            action.patches.push(patch);
        }
        if !order.iter().copied().eq(original.animations.iter().map(|a| a.uid)) {
            action.order = Some(order)
        }
        Ok(action)
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        for animation in self.animations.drain(..) {
            banks.hold_animation(self.entry, animation)?;
        }
        for (uid, event) in self.events.drain(..) {
            banks.hold_event(uid, event)?;
        }
        banks.edit_time_act(self.entry, |entry| {
            if let Some(header) = &mut self.header {
                swap(&mut entry.time_act.data, header);
            }
            if let Some(order) = &mut self.order {
                *order = entry.set_animations(order);
            }
            Ok(())
        })?;
        for patch in &mut self.patches {
            banks.edit_animation(patch.uid, |edit| {
                swap(&mut edit.animation.data, &mut patch.data);
                if let Some(groups) = &mut patch.groups {
                    swap(&mut edit.animation.groups, groups);
                }
                if let Some(order) = &mut patch.order {
                    *order = edit.set_events(order);
                }
                for value in &mut patch.events {
                    swap(edit.event(value.uid)?, value);
                }
                Ok(())
            })?;
        }
        TimeActViews::prune(project)?;
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None })
    }
}

impl Action for MergeAction {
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
