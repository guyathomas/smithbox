//! A change of a clip's timing doesn't change its time act, which the Time Act Editor has. The page offers to send it there.

use std::sync::Arc;

use sb_clip::editable::{EditableClip, TimeMap};
use sb_contract::event::ViewChange;
use sb_contract::{Project, Registry, Result};
use sb_params::format_f32;
use serde::Serialize;
use ts_rs::TS;

use super::operations::rounded;
use super::AnimationPage;
use crate::bank::{emit, opened, OfClip, OpenCharacter};
use crate::names::animation_name;

pub(super) fn register(r: &mut Registry) {
    r.query("animation/clip/retime", offer);
    r.edit("animation/clip/retime/dismiss", |project, args: OfClip| {
        let page = AnimationPage::of_mut(project)?;
        page.retime.take_if(|retime| retime.clip == args.clip);
        emit(project, ViewChange::Filter);
        Ok(())
    });
}

#[derive(Debug)]
pub(super) struct EventRetime {
    clip: u32,
    /// It only counts as long as this is what the clip is, so not after an undo.
    after: Arc<EditableClip>,
    map: TimeMap,
}

/// Keeps where the events of a clip should go after a step. `before` is what the clip was. A later step is put on top, so that one
/// step in the Time Act Editor is enough for all.
pub(super) fn note_retime(project: &mut Project, clip: u32, before: &Arc<EditableClip>, map: TimeMap) -> Result<()> {
    let Some(after) = opened(project)?.edited(clip).cloned() else { return Ok(()) };
    let page = AnimationPage::of_mut(project)?;
    let last = page.retime.take().filter(|last| last.clip == clip && Arc::ptr_eq(&last.after, before));
    let map = last.map_or_else(|| map.clone(), |last| last.map.then(&map));
    page.retime = Some(EventRetime { clip, after, map });
    Ok(())
}

/// What still has to be done to the events of a clip.
pub(super) fn pending<'a>(project: &'a Project, open: &OpenCharacter, clip: u32) -> Option<&'a EventRetime> {
    let retime = AnimationPage::of(project, open)?.retime.as_ref()?;
    let is_same = open.edited(clip).is_some_and(|now| Arc::ptr_eq(now, &retime.after));
    (retime.clip == clip && is_same && !retime.map.is_identity()).then_some(retime)
}

/// The events of a clip still have the old timing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct RetimeOffer {
    pub text: String,
    /// The frames that move, when it isn't the same everywhere.
    pub tip: Option<String>,
    /// Where the page goes to do it.
    pub link: String,
    /// Why it can't be done.
    pub refusal: Option<String>,
}

fn offer(project: &Project, args: OfClip) -> Result<Option<RetimeOffer>> {
    let open = opened(project)?;
    let (source, words) = (open.source(args.clip)?, &open.character.format.words);
    let Some(EventRetime { after, map, .. }) = pending(project, open, args.clip) else { return Ok(None) };
    let (animation, frame) = (source.animation_id, after.frame_duration);
    let (text, tip) = match map.as_affine() {
        Some([scale, offset]) => {
            let shift = if frame > 0.0 { -offset / frame } else { 0.0 };
            (words.format("ANIM_Retime_Events_Offer", &[&rounded(scale, 3), &rounded(shift, 1)]), None)
        }
        None => {
            let point = |[old, new]: &[f32; 2]| format!("{} → {}", rounded(*old, 1), rounded(*new, 1));
            let points = if frame > 0.0 { map.in_frames(frame) } else { Vec::new() };
            let points = points.iter().map(point).collect::<Vec<_>>().join(", ");
            let tip = words.format("ANIM_Retime_Events_Offer_Map_TT", &[&points]);
            (words.get("ANIM_Retime_Events_Offer_Map").to_owned(), Some(tip))
        }
    };
    let refusal = match open.time_acts.imported_from(animation) {
        _ if open.time_acts.events(animation).is_none() => Some(words.get("ANIM_Retime_Events_No_Entry").to_owned()),
        Some(from) => {
            let from = animation_name(open.character.format.game, from);
            Some(words.format("ANIM_Retime_Events_Imported", &[&from]))
        }
        None => None,
    };
    let times = format!("{}/{}", format_f32(after.duration()), format_f32(frame));
    let link = format!("tae/retimemap/{}/{animation}/{}/{times}", open.character.set, map.to_command());
    Ok(Some(RetimeOffer { text, tip, link, refusal }))
}
