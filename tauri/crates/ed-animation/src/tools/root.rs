//! How far a clip takes the character, and the ways to give it that (`AnimationRootMotionTool.cs`).

use std::f32::consts::PI;

use sb_clip::editable::{KeyTrack, RootPath};
use sb_contract::{AppError, Project, Registry, Result};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::done;
use crate::bank::{edit_clip, editable_clip, opened, OfClip};
use crate::keying::{edits::current, load, Ease};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/root-motion", |cx, args: OfClip| {
        load(&cx, args.clip)?;
        cx.read(|project| state(project, args.clip))
    });
    r.edit("animation/root-motion/edit", edit);
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationRootMotion")]
struct State {
    clip: u32,
    /// Another one after each step.
    version: u32,
    /// The keys of the active layer.
    keys: usize,
    /// Null when the clip has no root motion.
    travel: Option<Travel>,
    /// Without root motion, the bones that it can be taken from.
    sources: Vec<SourceBone>,
}

/// From the first frame to the last.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationTravel")]
struct Travel {
    /// In metres.
    ground: f32,
    /// In metres a second along the ground.
    speed: f32,
    up: f32,
    /// In degrees.
    turn: f32,
    /// Whether it goes up or down anywhere on the way.
    rises: bool,
    turns: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationRootSource")]
struct SourceBone {
    bone: usize,
    name: String,
}

fn state(project: &Project, id: u32) -> Result<State> {
    let open = opened(project)?;
    let edited = editable_clip(project, id)?;
    let clip = edited.baked_root();
    let skeleton = open.character.skeleton();
    let travel = clip.frames.root_motion().and_then(|motion| {
        let (up, end) = (clip.up_axis(), motion.last()?);
        let upward = end.xyz().dot(up);
        let ground = (end.xyz() - up * upward).length();
        Some(Travel {
            ground,
            speed: if clip.duration() > 0.0 { ground / clip.duration() } else { 0.0 },
            up: upward,
            turn: end.w * 180.0 / PI,
            rises: motion.iter().any(|sample| sample.xyz().dot(up).abs() > 1e-5),
            turns: motion.iter().any(|sample| sample.w.abs() > 1e-6),
        })
    });
    let sources = if travel.is_none() { clip.root_motion_sources(skeleton) } else { Vec::new() };
    let source = |bone: usize| SourceBone { bone, name: skeleton.bones[bone].name.to_string() };
    Ok(State {
        clip: id,
        version: project.documents().version(open.doc).unwrap_or_default(),
        keys: edited.active().keys.get(&KeyTrack::Root).map_or(0, Vec::len),
        travel,
        sources: sources.into_iter().map(source).collect(),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditAnimationRootMotion")]
struct EditRoot {
    clip: u32,
    edit: RootEdit,
}

/// All of them put the keys of the root motion into it first.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AnimationRootEdit")]
#[serde(tag = "kind")]
enum RootEdit {
    Scale {
        ground: f32,
        vertical: f32,
        turn: f32,
    },
    /// Stays at the same height.
    Flatten,
    RemoveTurn,
    /// Stands still.
    RemoveAll,
    /// Makes the way of a bone the root motion of a clip without any.
    FromBone {
        bone: usize,
        vertical: bool,
        turn: bool,
    },
    /// Gives a clip without root motion a path. In metres and degrees.
    Path {
        forward: f32,
        sideways: f32,
        upward: f32,
        turn: f32,
        ease: Ease,
    },
}

fn edit(project: &mut Project, args: EditRoot) -> Result<()> {
    let clip = current(project, args.clip)?.baked_root();
    let open = opened(project)?;
    let words = &open.character.format.words;
    let name = open.source(args.clip)?.name.as_str();
    let two = |value: f32| format!("{value:.2}");
    let (title, result) = match args.edit {
        RootEdit::Scale { ground, vertical, turn } => {
            let [along, up, turned] = [ground, vertical, turn].map(two);
            let title = words.format("ANIM_Action_Root_Scale", &[&name, &along, &up, &turned]);
            (title, clip.with_scaled_root_motion(ground, vertical, turn))
        }
        RootEdit::Flatten => {
            (words.format("ANIM_Action_Root_Flatten", &[&name]), clip.with_scaled_root_motion(1.0, 0.0, 1.0))
        }
        RootEdit::RemoveTurn => {
            (words.format("ANIM_Action_Root_Remove_Turn", &[&name]), clip.with_scaled_root_motion(1.0, 1.0, 0.0))
        }
        RootEdit::RemoveAll => {
            (words.format("ANIM_Action_Root_Remove_All", &[&name]), clip.with_scaled_root_motion(0.0, 0.0, 0.0))
        }
        RootEdit::FromBone { bone, vertical, turn } => {
            let skeleton = open.character.skeleton();
            let of = skeleton.bones.get(bone).ok_or_else(|| AppError::not_found("The skeleton has no such bone"))?;
            let title = words.format("ANIM_Action_Root_From_Bone", &[&name, &of.name.to_string()]);
            (title, clip.with_root_motion_of_bone(skeleton, bone, vertical, turn))
        }
        RootEdit::Path { forward, sideways, upward, turn, ease } => {
            let title = words.format("ANIM_Action_Root_Path", &[&name, &two(forward), &format!("{turn:.0}")]);
            (title, clip.with_root_path(&RootPath { forward, sideways, upward, turn, ease: ease.into() }))
        }
    };
    let result = done(words, &title, result)?;
    edit_clip(project, args.clip, result, title)?;
    Ok(())
}
