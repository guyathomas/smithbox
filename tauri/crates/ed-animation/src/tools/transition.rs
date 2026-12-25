//! How a clip looks when another one goes over into it: the end of that one before the start of the clip
//! (`AnimationTransitionTool.cs`).

use std::f32::consts::PI;

use sb_clip::editable::EditableClip;
use sb_contract::{Registry, Result, TaskContext};
use sb_resources::animation_data::SkeletonData;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{opened, readable_clip};
use crate::page::append_problem;

pub(super) fn register(r: &mut Registry) {
    r.task("animation/transition", transition);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfAnimationTransition")]
struct OfTransition {
    clip: u32,
    /// The clip that plays before it.
    before: u32,
    /// How many frames of its end.
    frames: usize,
    /// Over how many frames they go over into each other.
    blend: usize,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationTransition")]
struct Transition {
    /// Why the two can't be put together. Then there is nothing else.
    problem: Option<String>,
    /// The frame at which the clip starts, and how many both have together.
    lead: usize,
    /// Over how many frames they go over into each other, which a short clip limits.
    blend: usize,
    frames: usize,
    /// What the pose would do from one to the other without the blend.
    jump: Option<Jump>,
}

/// The bones that turn and move the most, in degrees and metres.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "AnimationJump")]
struct Jump {
    turn: f32,
    turned: Option<String>,
    r#move: f32,
    moved: Option<String>,
}

fn transition(cx: TaskContext, args: OfTransition) -> Result<Transition> {
    let (clip, before) = (readable_clip(&cx, args.clip)?, readable_clip(&cx, args.before)?);
    let character = cx.read(|project| Ok(opened(project)?.character.clone()))?;
    let words = &character.format.words;
    let without = |problem: String| Transition { problem: Some(problem), lead: 0, blend: 0, frames: 0, jump: None };
    if let Some(key) = append_problem(&before, &clip) {
        return Ok(without(words.get(key).to_owned()));
    }
    Ok(match compose(&before, &clip, args.frames, args.blend) {
        Err(error) => without(error.to_string()),
        Ok(LeadIn { clip: whole, lead, blend }) => Transition {
            problem: None,
            lead,
            blend,
            frames: whole.frame_count(),
            jump: Some(jump(&before, &clip, character.skeleton())),
        },
    })
}

/// A clip with the end of another one before it.
pub struct LeadIn {
    pub clip: EditableClip,
    /// The frame at which it starts itself.
    pub lead: usize,
    pub blend: usize,
}

/// Puts the last frames of a clip before another one, and lets them go over into each other.
pub fn compose(before: &EditableClip, clip: &EditableClip, frames: usize, blend: usize) -> sb_io::Result<LeadIn> {
    let last = before.frame_count() - 1;
    // At least two, as a clip has
    let first = (last + 1).saturating_sub(frames.max(2));
    let end = before.baked().trimmed(first, last)?;
    let blend = blend.min(end.frame_count() - 1).min(clip.frame_count() - 1);
    let lead = end.frame_count() - blend;
    Ok(LeadIn { clip: end.spliced(clip.baked(), blend)?, lead, blend })
}

fn jump(before: &EditableClip, clip: &EditableClip, skeleton: &SkeletonData) -> Jump {
    let from = before.model_pose(skeleton, (before.frame_count() - 1) as f32);
    let to = clip.model_pose(skeleton, 0.0);
    let tracks = clip.bone_tracks(skeleton.bones.len());
    let mut jump = Jump { turn: 0.0, turned: None, r#move: 0.0, moved: None };
    for (bone, (from, to)) in from.iter().zip(&to).enumerate().filter(|(bone, _)| tracks[*bone].is_some()) {
        let name = || Some(skeleton.bones[bone].name.to_string());
        let nearness = from.rotation.normalize().dot(to.rotation.normalize()).abs().min(1.0);
        let turn = 2.0 * nearness.acos() * 180.0 / PI;
        if turn > jump.turn {
            (jump.turn, jump.turned) = (turn, name());
        }
        let way = (from.translation - to.translation).length();
        if way > jump.r#move {
            (jump.r#move, jump.moved) = (way, name());
        }
    }
    jump
}
