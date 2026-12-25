//! The operations of the Clip tool, each a step (`AnimationClipView.cs`).

use std::sync::Arc;

use sb_clip::editable::{EditableClip, Retimed, TimeMap};
use sb_contract::{AppError, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_resources::animation_data::BlendMode;
use sb_settings::localization::Argument;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::retime::note_retime;
use crate::bank::{edit_clip, opened, readable_clip, OfClip};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/clip/details", details);
    r.task("animation/clip/append-problem", |cx, args: AppendArgs| {
        let (clip, other) = (readable_clip(&cx, args.clip)?, readable_clip(&cx, args.with)?);
        let problem = append_problem(&clip, &other);
        Ok(problem.map(|key| cx.shared().get::<sb_settings::Localization>().get(key).to_owned()))
    });
    r.task("animation/clip/operate", |cx, args: OperateOnClip| operate(&cx, args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AppendAnimationClip")]
struct AppendArgs {
    clip: u32,
    with: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
struct OperateOnClip {
    clip: u32,
    operation: ClipOperation,
}

/// Frames are those of the clip as it plays, from 0.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum ClipOperation {
    /// Keeps the frames from one to another.
    Trim {
        first: usize,
        last: usize,
    },
    /// Plays all of it in another number of frames.
    Retime {
        frames: usize,
    },
    Reverse,
    Mirror,
    /// Puts another clip behind it, and goes over into that within some frames.
    Append {
        with: u32,
        blend: usize,
    },
    /// Plays the part between two frames in another number of steps.
    RetimeRange {
        first: usize,
        last: usize,
        length: usize,
    },
    RemoveFrames {
        first: usize,
        last: usize,
    },
    /// Stays at a frame for some more.
    HoldFrame {
        at: usize,
        count: usize,
    },
    Smooth {
        first: usize,
        last: usize,
        radius: usize,
        root: bool,
        /// Null for all.
        bones: Option<Vec<usize>>,
    },
}

/// What a clip is as it plays, and what the operations would do to it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationClipDetails")]
#[serde(rename_all = "camelCase")]
struct ClipDetails {
    /// Another one after each step.
    version: u32,
    frames: usize,
    /// In seconds.
    duration: f32,
    frame_duration: f32,
    tracks: usize,
    additive: bool,
    /// Whether the root moves, by the clip itself or its keys.
    root_motion: bool,
    /// Whether there is root motion to smooth.
    root_frames: bool,
    /// The keys of all layers.
    keys: usize,
    /// The bones with keys.
    key_bones: usize,
    layers: usize,
    active_layer: String,
    /// The most that a bone turns from one frame to the next, in degrees. At a speed at which that gets above 180, it turns the
    /// other way round.
    largest_step: f32,
    /// The bones whose motion is lost when the clip is mirrored.
    unpaired: Vec<String>,
}

fn details(cx: TaskContext, args: OfClip) -> Result<ClipDetails> {
    let clip = readable_clip(&cx, args.clip)?;
    let (character, version) = cx.read(|project| {
        let open = opened(project)?;
        Ok((open.character.clone(), project.documents().version(open.doc).unwrap_or_default()))
    })?;
    let unpaired = match clip.blend_mode {
        BlendMode::Normal => clip.unpaired_bones(character.skeleton()).into_iter().map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    let tracks: std::collections::BTreeSet<_> = clip.layers.iter().flat_map(|layer| layer.keys.keys()).collect();
    Ok(ClipDetails {
        version,
        frames: clip.frame_count(),
        duration: clip.duration(),
        frame_duration: clip.frame_duration,
        tracks: clip.track_count(),
        additive: clip.blend_mode != BlendMode::Normal,
        root_motion: clip.effective_root_motion().is_some(),
        root_frames: clip.frames.root_motion().is_some(),
        keys: clip.key_count(),
        key_bones: tracks.len(),
        layers: clip.layers.len(),
        active_layer: clip.active().name.clone(),
        largest_step: clip.largest_rotation_step(),
        unpaired,
    })
}

/// The key of a text that says why a clip can't be put behind another one.
pub(crate) fn append_problem(clip: &EditableClip, other: &EditableClip) -> Option<&'static str> {
    if clip.track_count() != other.track_count() || clip.track_to_bone != other.track_to_bone {
        return Some("ANIM_Op_Splice_Different_Bones");
    }
    if clip.frames.float_track_count() != other.frames.float_track_count() {
        return Some("ANIM_Op_Splice_Different_Floats");
    }
    (clip.blend_mode != other.blend_mode).then_some("ANIM_Op_Splice_Different_Additive")
}

/// A number with at most so many places, as the texts have it: `1.5`, `2`.
pub(crate) fn rounded(value: f32, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0" } else { text }.to_owned()
}

/// What an operation gives.
struct Done {
    clip: EditableClip,
    /// Where the events of the clip go, if its timing is another.
    events: Option<TimeMap>,
    /// For the user, beside the name of the step.
    note: Option<String>,
}

impl From<EditableClip> for Done {
    fn from(clip: EditableClip) -> Self {
        Self { clip, events: None, note: None }
    }
}

fn operate(cx: &TaskContext, args: OperateOnClip) -> Result<()> {
    let id = args.clip;
    let clip = readable_clip(cx, id)?;
    let (character, name, other) = cx.read(|project| {
        let open = opened(project)?;
        let other = match args.operation {
            ClipOperation::Append { with, .. } => open.source(with)?.name.clone(),
            _ => String::new(),
        };
        Ok((open.character.clone(), open.source(id)?.name.clone(), other))
    })?;
    let words = character.format.words.clone();

    let speed = |span: usize, length: usize| rounded(span as f32 / length.max(1) as f32, 2);
    type Given<'a> = &'a dyn Argument;
    let step = |key: &str, more: &[Given<'_>]| {
        let mut arguments: Vec<&dyn Argument> = vec![&name];
        arguments.extend_from_slice(more);
        words.format(key, &arguments)
    };
    let title = match &args.operation {
        ClipOperation::Trim { first, last } => step("ANIM_Action_Trim", &[first, last]),
        ClipOperation::Retime { frames } => {
            let speed = speed(clip.frame_count() - 1, frames.saturating_sub(1));
            step("ANIM_Action_Retime", &[frames as Given, &speed])
        }
        ClipOperation::Reverse => step("ANIM_Action_Reverse", &[]),
        ClipOperation::Mirror => step("ANIM_Action_Mirror", &[]),
        ClipOperation::Append { blend, .. } => step("ANIM_Action_Splice", &[&other as Given, blend]),
        ClipOperation::RetimeRange { first, last, length } => step("ANIM_Action_Range_Retime", &[first, last, length]),
        ClipOperation::RemoveFrames { first, last } => step("ANIM_Action_Range_Remove", &[first, last]),
        ClipOperation::HoldFrame { at, count } => step("ANIM_Action_Range_Hold", &[at, count]),
        ClipOperation::Smooth { first, last, bones, .. } => {
            let count = bones.as_ref().map(|bones| bones.len().to_string());
            let count = count.unwrap_or_else(|| words.get("ANIM_Smooth_All").to_owned());
            step("ANIM_Action_Smooth", &[first as Given, last, &count])
        }
    };
    cx.title(title.clone());

    let part = |done: Retimed| {
        let lost = done.merged_keys + done.dropped_keys > 0;
        let note = || words.format("ANIM_Range_Keys_Lost", &[&title.as_str(), &done.merged_keys, &done.dropped_keys]);
        Done { note: lost.then(note), clip: done.clip, events: Some(done.events) }
    };
    // Those of the whole clip fold the keys into the frames, because the keys would be at other ones after it
    let run = || -> sb_io::Result<Done> {
        Ok(match &args.operation {
            ClipOperation::Trim { first, last } => {
                let events = TimeMap::affine(1.0, -(*first as f32) * clip.frame_duration);
                Done { clip: clip.baked().trimmed(*first, *last)?, events: Some(events), note: None }
            }
            ClipOperation::Retime { frames } => {
                let done = clip.baked().retimed(*frames)?;
                let scale = if clip.duration() > 0.0 { done.duration() / clip.duration() } else { 1.0 };
                Done { clip: done, events: Some(TimeMap::affine(scale, 0.0)), note: None }
            }
            ClipOperation::Reverse => clip.baked().reversed().into(),
            ClipOperation::Mirror => clip.baked().mirrored(character.skeleton())?.into(),
            ClipOperation::Append { with, blend } => {
                let next = readable_clip(cx, *with).map_err(|error| sb_io::Error::invalid_operation(error.message))?;
                clip.baked().spliced(next.baked(), *blend)?.into()
            }
            ClipOperation::RetimeRange { first, last, length } => {
                part(clip.with_range_retimed(*first, *last, *length)?)
            }
            ClipOperation::RemoveFrames { first, last } => part(clip.without_frames(*first, *last)?),
            ClipOperation::HoldFrame { at, count } => part(clip.with_frame_held(*at, *count)?),
            ClipOperation::Smooth { first, last, radius, root, bones } => {
                let of_bones = clip.bone_tracks(character.skeleton().bones.len());
                let tracks = bones.as_ref().map(|bones| {
                    let tracks = bones.iter().filter_map(|bone| of_bones.get(*bone).copied().flatten());
                    tracks.collect::<Vec<_>>()
                });
                if tracks.as_ref().is_some_and(Vec::is_empty) && !root {
                    return Err(sb_io::Error::invalid_operation(words.get("ANIM_Smooth_Nothing_TT")));
                }
                let done = clip.smoothed(tracks.as_deref(), *first, *last, *radius, *root);
                let (turn, way) = (rounded(done.largest_turn, 2), rounded(done.largest_move, 4));
                let note = words.format("ANIM_Smooth_Done", &[&title.as_str(), &turn, &way]);
                Done { note: Some(note), ..done.clip.into() }
            }
        })
    };
    let done = run().map_err(|error| {
        let reason = error.to_string();
        AppError::invalid(words.format("ANIM_Op_Failed", &[&title.as_str(), &reason]))
    })?;

    cx.edit(|project| {
        // It was made of what the clip was before
        let now = opened(project)?.edited(id).cloned();
        if now.is_some_and(|now| !Arc::ptr_eq(&now, &clip)) {
            return Err(AppError::conflict("The clip was changed meanwhile"));
        }
        edit_clip(project, id, done.clip, title.clone())?;
        if let Some(events) = done.events {
            note_retime(project, id, &clip, events)?;
        }
        Ok(())
    })?;
    if let Some(note) = done.note {
        tracing::info!("{note}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::rounded;

    #[test]
    fn numbers_are_as_short_as_they_can_be() {
        let numbers = [(1.5, 2), (2.0, 2), (0.123_45, 4), (-0.001, 2), (100.0, 0)];
        assert_eq!(numbers.map(|(value, places)| rounded(value, places)), ["1.5", "2", "0.1235", "0", "100"]);
    }
}
