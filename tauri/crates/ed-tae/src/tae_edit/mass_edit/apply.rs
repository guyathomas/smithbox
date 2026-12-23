//! Carries out a plan, or deletes the matches, as one step of the view's history (`TimeActMassEditApplier.cs`). Each match is
//! looked up again. One that is gone or was changed since is left alone and counted.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{Action, Project, Result, TaskContext};
use sb_edit::Edit;
use serde::Serialize;
use ts_rs::TS;

use super::plan::{free_id, has_event, ids_of, not_ready, Placement, PlannedAnimation, PlannedEvent, Work};
use super::MassEditPlan;
use crate::tae_data::{open_source, release_source, replace_ignoring_case, TimeActAssets, TimeActBanks};
use crate::tae_edit::actions::{
    described, AddAnimations, AddEvents, AnimationChange, DeleteAnimations, DeleteEvents, EditAnimations, EditEvents,
    EventChange, EventEdit, NewEvent,
};
use crate::tae_edit::finds::{locate_all, Find, Finder, FoundMatch, Located, TimeActFinds};
use crate::tae_edit::{history, info, same_value, words};

/// What a mass edit did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub action: AppliedAction,
    /// How many events or animations were changed, deleted or added.
    pub count: usize,
    /// How many animations got new events.
    pub animations: usize,
    /// How many were left alone, because they were changed since.
    pub stale: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum AppliedAction {
    Edited,
    DeletedEvents,
    DeletedAnimations,
    Created,
    Copied,
}

/// What is to be done, with the matches it is for.
type Order = (Vec<Arc<FoundMatch>>, Option<Arc<MassEditPlan>>);

/// Does what the plan of the view says. Opens the sources that aren't open.
pub fn apply(cx: &TaskContext, view: u32) -> Result<Applied> {
    let (matches, plan) = cx.read(|project| {
        let find = ready(project, view)?;
        let plan = find.plan.clone().filter(|plan| plan.count() > 0).ok_or_else(|| not_ready(project))?;
        let matches = plan.work.found().map(|found| find.matches[found].clone()).collect();
        Ok((matches, Some(plan)))
    })?;
    run(cx, view, (matches, plan))
}

/// Deletes the matches.
pub fn delete(cx: &TaskContext, view: u32) -> Result<Applied> {
    let matches = cx.read(|project| {
        let find = ready(project, view)?;
        if find.matches.is_empty() {
            Err(not_ready(project))
        } else {
            Ok(find.matches.clone())
        }
    })?;
    run(cx, view, (matches, None))
}

/// What the view has found, if it can still be changed.
fn ready(project: &Project, view: u32) -> Result<&Find> {
    let find = TimeActFinds::get(project, view, Finder::MassEdit);
    let is_ready = |find: &&Find| !find.is_running && find.applied.is_none() && !find.is_stale(project, view);
    find.filter(is_ready).ok_or_else(|| not_ready(project))
}

fn run(cx: &TaskContext, view: u32, order: Order) -> Result<Applied> {
    let number = cx.read(|project| Ok(ready(project, view)?.number()))?;
    let mut sources: Vec<_> =
        order.0.iter().map(|found| (found.time_act.source, &found.time_act.source_name)).collect();
    sources.dedup();
    let mut opened = Vec::new();
    let result = open_all(cx, &sources, &mut opened).and_then(|()| {
        cx.edit(|project| {
            // Something else can have been selected or found while the sources were read
            if ready(project, view)?.number() != number {
                return Err(not_ready(project));
            }
            project.take_back()?;
            let applied = change(project, view, &order)?;
            if let Some(find) = TimeActFinds::get_mut(project, view, Finder::MassEdit) {
                (find.plan, find.applied) = (None, Some(applied));
            }
            Ok(applied)
        })
    });
    if !opened.is_empty() {
        // Those where nothing was changed after all
        cx.host().edit_project(cx.project()?, |project| {
            opened.iter().try_for_each(|source| release_source(project, *source).map(drop))
        })?;
    }
    result
}

fn open_all(cx: &TaskContext, sources: &[(u32, &String)], opened: &mut Vec<u32>) -> Result<()> {
    for (done, (source, name)) in sources.iter().enumerate() {
        cx.message(name.as_str());
        cx.progress(done, sources.len())?;
        let is_open = cx.read(|project| {
            let source = project.parts.get::<TimeActBanks>()?.source(*source);
            // One that isn't listed any more has nothing to open
            Ok(source.map_or(true, |source| source.open().is_some()))
        })?;
        if is_open {
            continue;
        }
        match open_source(cx, *source) {
            Ok(()) => opened.push(*source),
            Err(error) => {
                cx.check()?;
                // Its matches count as changed since
                tracing::error!("{error}");
            }
        }
    }
    Ok(())
}

impl Work {
    /// The matches that something is done to, in order.
    fn found(&self) -> Box<dyn Iterator<Item = usize> + '_> {
        match self {
            Self::Events(events) => Box::new(events.iter().map(|event| event.found)),
            Self::Animations(animations) => Box::new(animations.iter().map(|animation| animation.found)),
            Self::Create { events, .. } => Box::new(events.iter().map(|(found, _)| *found)),
            Self::Copies { copies, .. } => Box::new(copies.iter().map(|(found, _)| *found)),
        }
    }
}

fn change(project: &mut Project, view: u32, (matches, plan): &Order) -> Result<Applied> {
    let work = plan.as_ref().map(|plan| &plan.work);
    let banks = project.parts.get::<TimeActBanks>()?;
    let located = match work {
        // The events that were found don't matter then
        Some(Work::Create { placement: Placement::InEachAnimation, .. }) => {
            matches.iter().map(|found| found.locate_animation(banks)).collect()
        }
        _ => locate_all(banks, matches.iter().map(|found| &**found)),
    };
    let (action, applied): (Option<Box<dyn Action>>, _) = match work {
        None => delete_all(project, view, matches, &located)?,
        Some(Work::Events(events)) => edit_events(project, view, events, &located)?,
        Some(Work::Animations(animations)) => edit_animations(project, view, animations, &located)?,
        Some(Work::Create { events, placement, skips_existing }) => {
            let events = events.iter().map(|(_, event)| event);
            create(project, view, events.zip(located), *placement, *skips_existing)?
        }
        Some(Work::Copies { copies, takes_next_free }) => {
            copy(project, view, copies.iter().map(|(_, id)| *id).zip(located), *takes_next_free)?
        }
    };
    if let Some(action) = action {
        project.execute(history(view), action)?;
    }
    let Applied { action, count, animations, stale } = applied;
    match action {
        AppliedAction::Edited => info(project, "TAE_MassEditTool_Applied_Log", &[&count, &stale]),
        AppliedAction::DeletedEvents => info(project, "TAE_MassEditTool_Deleted_Events_Log", &[&count, &stale]),
        AppliedAction::DeletedAnimations => info(project, "TAE_MassEditTool_Deleted_Animations_Log", &[&count, &stale]),
        AppliedAction::Created => info(project, "TAE_MassEditTool_Created_Log", &[&count, &animations, &stale]),
        AppliedAction::Copied => info(project, "TAE_MassEditTool_Duplicated_Log", &[&count, &stale]),
    }
    Ok(applied)
}

type Done = (Option<Box<dyn Action>>, Applied);

fn done<A: Action + 'static>(action: Option<A>, applied: Applied) -> Done {
    (action.map(|action| Box::new(action) as Box<dyn Action>), applied)
}

fn edit_events(project: &Project, view: u32, planned: &[PlannedEvent], located: &[Option<Located>]) -> Result<Done> {
    let assets = project.parts.get::<TimeActAssets>()?;
    let mut edits = Vec::new();
    let mut edited = Vec::new();
    for (planned, located) in planned.iter().zip(located) {
        let Some(Located { source, entry, event: Some(event), .. }) = located else { continue };
        let (big_endian, uid, event) = (entry.big_endian(), event.uid, &event.data);
        if (event.start_time, event.end_time) != planned.old {
            continue;
        }
        let mut changes = Vec::new();
        if planned.old != planned.new {
            changes.push(EventChange::Times { start: planned.new.0, end: planned.new.1 });
        }
        if !planned.parameters.is_empty() {
            let Some(def) = assets.def(&source.name) else { continue };
            let Some((_, values)) = def.parameters(event, big_endian) else { continue };
            let has_old = |(key, old, _): &(String, _, _)| values.get(key).is_some_and(|value| same_value(value, old));
            if !planned.parameters.iter().all(has_old) {
                continue;
            }
            let change =
                |(key, _, new): &(String, _, _)| EventChange::parameter(def, event, big_endian, key, Clone::clone(new));
            let Some(new) = planned.parameters.iter().map(change).collect::<Option<Vec<_>>>() else { continue };
            changes.extend(new);
        }
        edits.extend(changes.into_iter().map(|change| EventEdit { event: uid, change }));
        edited.push((uid, planned));
    }
    let count = edited.len();
    let applied = Applied { action: AppliedAction::Edited, count, animations: 0, stale: planned.len() - count };
    let edit = match edited[..] {
        // One change is called by what it is
        [(event, PlannedEvent { new, parameters, .. })] if edits.len() == 1 => match &parameters[..] {
            [] => EditEvents::times(project, view, &[(event, new.0, new.1)])?,
            [(key, _, value), ..] => EditEvents::parameter(project, view, &[event], key, value)?,
        },
        _ => {
            let name = words(project, "TAE_History_Mass_Edit", &[&edits.len()]);
            let description = described(project, name, edits.iter().map(|edit| edit.event));
            EditEvents::new(project, view, edits, description)?
        }
    };
    Ok(done(edit, applied))
}

fn edit_animations(
    project: &Project,
    view: u32,
    planned: &[PlannedAnimation],
    located: &[Option<Located>],
) -> Result<Done> {
    let mut changes = Vec::new();
    let mut count = 0;
    for (planned, located) in planned.iter().zip(located) {
        let Some(Located { animation, .. }) = located else { continue };
        if planned.values.iter().any(|(field, old, _)| field.get(&animation.data).as_ref() != Some(old)) {
            continue;
        }
        let change = |(field, _, value): &(_, _, _)| AnimationChange {
            animation: animation.uid,
            field: *field,
            value: Clone::clone(value),
        };
        changes.extend(planned.values.iter().map(change));
        count += 1;
    }
    let applied = Applied { action: AppliedAction::Edited, count, animations: 0, stale: planned.len() - count };
    Ok(done(EditAnimations::checked(project, view, changes), applied))
}

fn delete_all(project: &Project, view: u32, matches: &[Arc<FoundMatch>], located: &[Option<Located>]) -> Result<Done> {
    let there = located.iter().flatten();
    // The matches of a find are all of one kind
    let is_about_events = matches.iter().any(|found| found.event.is_some());
    let uids: Vec<_> = match is_about_events {
        true => there.filter_map(|located| Some(located.event?.uid)).collect(),
        false => there.map(|located| located.animation.uid).collect(),
    };
    let (count, stale) = (uids.len(), matches.len() - uids.len());
    let applied = |action| Applied { action, count, animations: 0, stale };
    Ok(match is_about_events {
        true => done(DeleteEvents::mass(project, view, &uids)?, applied(AppliedAction::DeletedEvents)),
        false => done(DeleteAnimations::mass(project, view, &uids)?, applied(AppliedAction::DeletedAnimations)),
    })
}

fn create<'a>(
    project: &Project,
    view: u32,
    planned: impl Iterator<Item = (&'a sb_scripts::tae::Event, Option<Located<'a>>)>,
    placement: Placement,
    skips_existing: bool,
) -> Result<Done> {
    let mut events = Vec::new();
    let mut animations = HashSet::new();
    let mut stale = 0;
    for (event, located) in planned {
        let times = (event.start_time, event.end_time);
        let is_free =
            |located: &Located| !(skips_existing && has_event(located.animation, event.event_type, placement, times));
        match located.filter(is_free) {
            Some(Located { animation, .. }) => {
                animations.insert(animation.uid);
                events.push(NewEvent { animation: animation.uid, event: event.clone() });
            }
            None => stale += 1,
        }
    }
    let (count, animations) = (events.len(), animations.len());
    let applied = Applied { action: AppliedAction::Created, count, animations, stale };
    Ok(done(AddEvents::mass(project, view, events)?, applied))
}

fn copy<'a>(
    project: &Project,
    view: u32,
    planned: impl Iterator<Item = (i64, Option<Located<'a>>)>,
    takes_next_free: bool,
) -> Result<Done> {
    let mut used = HashMap::new();
    let mut copies: Vec<(u32, Vec<_>)> = Vec::new();
    let (mut count, mut stale) = (0, 0);
    for (id, located) in planned {
        let Some((Located { source, entry, animation, .. }, time_act)) =
            located.and_then(|located| Some((located, located.entry.time_act.as_ref()?)))
        else {
            stale += 1;
            continue;
        };
        // Animations can have been added since
        let ids = used.entry(entry.uid).or_insert_with(|| ids_of(time_act));
        if ids.contains(&id) && !takes_next_free {
            stale += 1;
            continue;
        }
        let id = free_id(ids, id);
        let new_name = source.rules.animation_name(source.rules.full_id(entry.file.category, id));
        let old_name = source.animation_name(entry, animation);
        let copy = animation.copy_as(id, replace_ignoring_case(&animation.data.anim_file_name, &old_name, &new_name));
        match copies.iter_mut().find(|(of, _)| *of == entry.uid) {
            Some((_, copies)) => copies.push(copy),
            None => copies.push((entry.uid, vec![copy])),
        }
        count += 1;
    }
    let applied = Applied { action: AppliedAction::Copied, count, animations: 0, stale };
    let add = (count > 0).then(|| AddAnimations::mass(project, view, copies)).transpose()?;
    Ok(done(add, applied))
}
