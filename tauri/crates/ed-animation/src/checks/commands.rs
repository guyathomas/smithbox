use std::sync::Arc;

use sb_contract::{Project, Registry, Result, TaskContext};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{suggested_window, GravityCheck, GravityProblem, TimeActs};
use crate::bank::{opened, readable_clip, AnimationBank, OfClip, Source};
use crate::names::animation_name;

pub fn register(r: &mut Registry) {
    r.query("animation/clip/events", events);
    r.task("animation/clip/gravity", gravity);
    r.task("animation/time-acts/refresh", |cx, (): ()| refresh_time_acts(&cx));
}

/// Reads the time acts of the open character again, after the Time Act Editor saved some.
pub fn refresh_time_acts(cx: &TaskContext) -> Result<()> {
    let (source, character) = cx.read(|project| Ok((Source::of(project)?, opened(project)?.character.clone())))?;
    let mut binders = Vec::new();
    for path in &character.binders {
        if let Some(binder) = character.open_binder(source.files.fs(), path)? {
            binders.push((path, binder));
        }
        cx.check()?;
    }
    let binders = binders.iter().map(|(path, binder)| (*path, binder));
    let acts = TimeActs::read(source.format.game, binders, &source.format.options, &source.format.words);
    cx.edit(|project| {
        let open = project.parts.get_mut::<AnimationBank>()?.open_mut()?;
        // Another one can have been opened meanwhile
        if Arc::ptr_eq(&open.character, &character) {
            open.time_acts = Arc::new(acts);
            crate::bank::emit_refreshed(project);
        }
        Ok(())
    })
}

/// The events of a clip's time act.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationClipEvents")]
#[serde(rename_all = "camelCase")]
pub struct ClipEvents {
    /// The clip that the time act has its events from.
    pub imported_from: Option<String>,
    pub events: Vec<ClipEvent>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationClipEvent")]
#[serde(rename_all = "camelCase")]
pub struct ClipEvent {
    #[serde(rename = "type")]
    pub event_type: i32,
    pub name: Option<String>,
    /// In seconds.
    pub start: f32,
    pub end: f32,
    /// It has no end, and `end` is what is shown for it.
    pub open_ended: bool,
}

/// Null without a time act for the clip.
fn events(project: &Project, args: OfClip) -> Result<Option<ClipEvents>> {
    let open = opened(project)?;
    let (acts, animation) = (&open.time_acts, open.source(args.clip)?.animation_id);
    let game = open.character.game();
    Ok(acts.events(animation).map(|events| ClipEvents {
        imported_from: acts.imported_from(animation).map(|id| animation_name(game, id)),
        events: events
            .iter()
            .map(|event| ClipEvent {
                event_type: event.event_type,
                name: acts.event_name(event.event_type).map(str::to_owned),
                start: event.start,
                end: event.end,
                open_ended: event.is_open_ended,
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "GravityProblem")]
pub enum GravityProblemInfo {
    NoTimeAct,
    /// Gravity is never off on the way up.
    NotDisabled,
    PartlyDisabled,
}

/// Whether gravity is off while a clip lifts the character. All frames are of the clip as it plays.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GravityState {
    pub problem: GravityProblemInfo,
    /// In metres.
    pub height: f32,
    pub first: usize,
    pub peak: usize,
    /// The frames at which events disable gravity, from and to.
    pub windows: Vec<[i32; 2]>,
    /// An event that disables gravity should go from frame 0 to this one.
    pub suggested_end: Option<usize>,
    /// The link that adds that event in the Time Act Editor.
    pub add: Option<String>,
    /// The clip whose events it imports. Others may import them too, so an event shouldn't be added there.
    pub imported_from: Option<String>,
}

/// Null when there is nothing wrong.
fn gravity(cx: TaskContext, args: OfClip) -> Result<Option<GravityState>> {
    let clip = readable_clip(&cx, args.clip)?;
    let (check, acts, animation, game, set) = cx.read(|project| {
        let open = opened(project)?;
        let animation = open.source(args.clip)?.animation_id;
        let set = open.character.set.clone();
        Ok((open.gravity, open.time_acts.clone(), animation, open.character.game(), set))
    })?;
    let result = GravityCheck::check(&check, &acts, animation, &clip);
    let (Some(rise), Some(problem)) = (result.rise, result.problem) else { return Ok(None) };
    // .NET rounds halves to the even number
    let frame = |time: f32| (time / clip.frame_duration).round_ties_even() as i32;
    let windows = check.windows(&acts, animation).unwrap_or_default();
    let suggested_end = suggested_window(&clip);
    // There has to be a time act that it can be added to
    let event = check.flag.filter(|_| problem != GravityProblem::NoTimeAct);
    let add = event.zip(suggested_end).map(|((event, flag), last)| {
        let end = last as f32 * clip.frame_duration;
        format!("tae/addevent/{set}/{animation}/{event}/{flag}/0/{end}")
    });
    Ok(Some(GravityState {
        problem: match problem {
            GravityProblem::NoTimeAct => GravityProblemInfo::NoTimeAct,
            GravityProblem::NotDisabled => GravityProblemInfo::NotDisabled,
            GravityProblem::PartlyDisabled => GravityProblemInfo::PartlyDisabled,
        },
        height: rise.height,
        first: rise.first,
        peak: rise.peak,
        windows: windows.into_iter().map(|window| window.map(frame)).collect(),
        suggested_end,
        add,
        imported_from: acts.imported_from(animation).map(|id| animation_name(game, id)),
    }))
}
