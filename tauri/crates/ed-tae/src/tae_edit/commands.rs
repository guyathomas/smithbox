//! What the page can ask for. The edits that need a window of their own, such as a new event, come with its package.

use sb_contract::list::SelectMode;
use sb_contract::{Action, AppError, Changes, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::{
    restore_removed, revert_events, AnimationField, DeleteAnimations, DeleteEvents, DeleteTimeAct, EditAnimations,
    EditEvents, EditTimeAct, GroupEvents, RenameTimeAct, ReorderAnimations, RevertAnimation, RevertTimeAct,
    TimeActField,
};
use super::{history, info, mass_edit, navigate, save_fixes, TimeActFinds, TimeActViews};
use crate::tae_data::{text_of, TimeActBanks};

pub fn register(r: &mut Registry) {
    r.query("tae/views", views);
    r.query("tae/view/state", state);
    r.edit("tae/view/open", |project, (): ()| TimeActViews::open(project));
    r.edit("tae/view/restore", |project, (): ()| TimeActViews::restore(project));
    r.edit("tae/view/close", |project, args: OfView| {
        TimeActViews::close(project, args.view)?;
        TimeActFinds::close(project, args.view);
        Ok(())
    });
    r.edit("tae/view/activate", |project, args: OfView| TimeActViews::activate(project, args.view));
    r.edit("tae/view/select-source", |project, args: SelectSource| {
        TimeActViews::select_source(project, args.view, args.source)
    });
    r.task("tae/view/read", |cx, args: OfView| navigate::read(&cx, args.view));
    r.edit("tae/view/select-time-act", |project, args: SelectTimeAct| {
        TimeActViews::select_time_act(project, args.view, args.time_act)
    });
    r.edit("tae/view/select-animation", |project, args: SelectAnimation| {
        TimeActViews::select_animation(project, args.view, args.animation)
    });
    r.edit("tae/view/select-events", |project, args: SelectEvents| {
        TimeActViews::select_events(project, args.view, &args.events, args.mode)
    });
    r.edit("tae/view/filter-events", |project, args: FilterEvents| {
        TimeActViews::set_event_filter(project, args.view, &args.text)
    });

    r.edit("tae/time-act/set", |project, args: SetTimeAct| {
        run(project, args.view, |project| EditTimeAct::new(project, args.view, args.time_act, args.field, &args.text))
    });
    r.edit("tae/time-act/rename", rename);
    r.edit("tae/time-act/delete", |project, args: OfTimeAct| {
        run(project, args.view, |project| DeleteTimeAct::new(project, args.view, args.time_act).map(Some))
    });
    r.edit("tae/time-act/revert", |project, args: OfTimeAct| {
        let done = run(project, args.view, |project| RevertTimeAct::new(project, args.view, args.time_act))?;
        said(project, done, "TAE_Vanilla_Reverted_TimeAct", &[&time_act_name(project, args.time_act)?])
    });
    r.edit("tae/time-act/sort-animations", |project, args: OfTimeAct| {
        let done = run(project, args.view, |project| ReorderAnimations::sorted(project, args.view, args.time_act))?;
        said(project, done, "TAE_AnimationWindow_Sorted", &[&time_act_name(project, args.time_act)?])
    });
    r.edit("tae/time-act/restore-animations", |project, args: OfTimeAct| {
        let mut count = 0;
        let done = run(project, args.view, |project| {
            let add = restore_removed(project, args.view, args.time_act)?;
            count = add.as_ref().map_or(0, |add| add.animations().len());
            Ok(add)
        })?;
        said(project, done, "TAE_Vanilla_Restored_Animations", &[&count, &time_act_name(project, args.time_act)?])
    });

    r.edit("tae/animation/set", |project, args: SetAnimation| {
        let SetAnimation { view, animation, field, ref text } = args;
        let old = animation_name(project, animation)?;
        let done = run(project, view, |project| EditAnimations::new(project, view, animation, field, text))?;
        match field {
            AnimationField::Id => {
                said(project, done, "TAE_AnimationWindow_Changed_ID", &[&old, &animation_name(project, animation)?])
            }
            _ => Ok(done),
        }
    });
    r.edit("tae/animation/delete", |project, args: OfAnimation| {
        let name = animation_name(project, args.animation)?;
        let done =
            run(project, args.view, |project| DeleteAnimations::new(project, args.view, args.animation).map(Some))?;
        said(project, done, "TAE_AnimationWindow_Deleted", &[&name])
    });
    r.edit("tae/animation/revert", |project, args: OfAnimation| {
        let done = run(project, args.view, |project| RevertAnimation::new(project, args.view, args.animation))?;
        said(project, done, "TAE_Vanilla_Reverted_Animation", &[&animation_name(project, args.animation)?])
    });
    r.edit("tae/animation/group-events", |project, args: OfAnimation| {
        run(project, args.view, |project| GroupEvents::new(project, args.view, args.animation))
    });

    r.edit("tae/event/delete", |project, args: OfEvents| {
        run(project, args.view, |project| DeleteEvents::new(project, args.view, &args.events_in(project)?))
    });
    r.edit("tae/event/revert", revert);
    r.edit("tae/event/force-layout", |project, args: OfEvent| {
        run(project, args.view, |project| EditEvents::force_layout(project, args.view, args.event))
    });

    r.query("tae/save-check", save_fixes::problems);
    r.edit("tae/save-check/fix", save_fixes::fix);
    mass_edit::commands::register(r);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectSource {
    pub view: u32,
    pub source: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SelectTimeAct {
    pub view: u32,
    pub time_act: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectAnimation {
    pub view: u32,
    pub animation: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SelectEvents {
    pub view: u32,
    /// Of the animation that the view shows.
    pub events: Vec<u32>,
    pub mode: SelectMode,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct FilterEvents {
    pub view: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OfTimeAct {
    pub view: u32,
    pub time_act: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetTimeAct {
    pub view: u32,
    pub time_act: u32,
    pub field: TimeActField,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RenameArgs {
    pub view: u32,
    pub time_act: u32,
    /// `a` and three digits.
    pub name: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfAnimation {
    pub view: u32,
    pub animation: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetAnimation {
    pub view: u32,
    pub animation: u32,
    pub field: AnimationField,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfEvent {
    pub view: u32,
    pub event: u32,
}

/// These events, or without them those that the view has selected.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfEvents {
    pub view: u32,
    pub events: Option<Vec<u32>>,
}

impl OfEvents {
    fn events_in(&self, project: &Project) -> Result<Vec<u32>> {
        match &self.events {
            Some(events) => Ok(events.clone()),
            None => Ok(project.parts.get::<TimeActViews>()?.get(self.view)?.events().to_vec()),
        }
    }
}

/// An open view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TimeActViewInfo {
    pub view: u32,
    /// The one that links use.
    pub active: bool,
    /// The name of the source it shows.
    pub shown: Option<String>,
}

/// What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TimeActViewState {
    pub view: u32,
    pub source: Option<u32>,
    pub source_name: Option<String>,
    /// The one time act of a behavior file. It can't be renamed or deleted, and no other can be added.
    pub is_action_source: bool,
    /// Call `tae/view/read`: the source isn't read yet, or a link waits to be followed.
    pub is_waiting: bool,
    pub time_act: Option<u32>,
    pub animation: Option<u32>,
    /// In the order they were selected. The first is the one whose values are shown.
    pub events: Vec<u32>,
    pub event_filter: String,
    pub version: u32,
    pub docs: Vec<DocId>,
}

fn views(project: &Project, (): ()) -> Result<Vec<TimeActViewInfo>> {
    let views = project.parts.get::<TimeActViews>()?;
    let banks = project.parts.get::<TimeActBanks>()?;
    let info = |(number, view): (u32, &super::TimeActView)| TimeActViewInfo {
        view: number,
        active: number == views.active(),
        shown: view.source().and_then(|source| Some(banks.source(source).ok()?.name.clone())),
    };
    Ok(views.open_views().map(info).collect())
}

fn state(project: &Project, args: OfView) -> Result<TimeActViewState> {
    let views = project.parts.get::<TimeActViews>()?;
    let view = views.get(args.view)?;
    let banks = project.parts.get::<TimeActBanks>()?;
    let source = view.source().and_then(|source| banks.source(source).ok());
    let open = source.and_then(|source| source.open());
    Ok(TimeActViewState {
        view: args.view,
        source: view.source(),
        source_name: source.map(|source| source.name.clone()),
        is_action_source: source.is_some_and(|source| source.rules.is_behavior()),
        is_waiting: views.is_waiting(args.view, banks),
        time_act: view.entry(),
        animation: view.animation(),
        events: view.events().to_vec(),
        event_filter: view.event_filter().to_owned(),
        version: project.version(),
        docs: open.map(|open| open.doc).into_iter().collect(),
    })
}

/// Makes an action and executes it in the history of the view. `None` when there is nothing to do.
pub(crate) fn run<A: Action + 'static>(
    project: &mut Project,
    view: u32,
    make: impl FnOnce(&Project) -> Result<Option<A>>,
) -> Result<Option<Changes>> {
    // A value that is only shown while it is dragged isn't what the action starts from
    project.take_back()?;
    project.parts.get::<TimeActViews>()?.get(view)?;
    let action = make(project)?;
    action.map(|action| project.execute(history(view), Box::new(action))).transpose()
}

/// Says in the log what an edit did, if there was something to do.
fn said(project: &Project, done: Option<Changes>, key: &str, arguments: &[&dyn Argument]) -> Result<Option<Changes>> {
    if done.is_some() {
        info(project, key, arguments);
    }
    Ok(done)
}

fn time_act_name(project: &Project, time_act: u32) -> Result<String> {
    Ok(project.parts.get::<TimeActBanks>()?.find_entry(time_act)?.1.file.name.clone())
}

fn animation_name(project: &Project, animation: u32) -> Result<String> {
    let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(animation)?;
    Ok(source.animation_name(entry, animation))
}

fn revert(project: &mut Project, args: OfEvents) -> Result<Option<Changes>> {
    let events = args.events_in(project)?;
    let mut count = 0;
    let done = run(project, args.view, |project| {
        let edit = revert_events(project, args.view, &events)?;
        count = edit.as_ref().map_or(0, EditEvents::count);
        Ok(edit)
    })?;
    let animation = events.iter().find_map(|event| project.parts.get::<TimeActBanks>().ok()?.animation_of(*event));
    let Some(animation) = animation else { return Ok(done) };
    said(project, done, "TAE_Vanilla_Reverted_Events", &[&count, &animation_name(project, animation)?])
}

fn rename(project: &mut Project, args: RenameArgs) -> Result<Option<Changes>> {
    let old = time_act_name(project, args.time_act)?;
    let done = run(project, args.view, |project| {
        let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(args.time_act)?;
        let name = args.name.trim();
        if entry.file.name == name {
            return Ok(None);
        }
        let text = text_of(project.shared.get::<Localization>());
        let category = source.check_name(name, Some(entry.uid), &text).map_err(AppError::invalid)?;
        RenameTimeAct::new(project, args.view, entry.uid, name, category).map(Some)
    })?;
    said(project, done, "TAE_SelectionWindow_Renamed", &[&old, &time_act_name(project, args.time_act)?])
}
