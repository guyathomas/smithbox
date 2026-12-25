//! How a bone turns and moves over the clip, and how a key is changed by its curve.

use std::f32::consts::PI;

use sb_clip::editable::{twist_angle, EditableClip, KeyTrack, OffsetKey};
use sb_contract::{Project, Registry, Result};
use sb_io::{Quaternion, Vector3, Vector4};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{from_degrees, key_at, to_degrees, Ease, Tracks};
use crate::bank::{decoded_clip, opened};

pub(super) const CHANNELS: [&str; 6] = [
    "ANIM_Curves_Turn_X",
    "ANIM_Curves_Turn_Y",
    "ANIM_Curves_Turn_Z",
    "ANIM_Curves_Move_X",
    "ANIM_Curves_Move_Y",
    "ANIM_Curves_Move_Z",
];

pub(super) fn register(r: &mut Registry) {
    r.query("animation/curves", curves);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OfCurves {
    clip: u32,
    /// What the keys of the active layer say, and not the motion as it plays.
    offset: bool,
}

/// The curves of the bone that is worked on.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationCurves")]
struct Curves {
    name: String,
    /// Which only turns about the axis that points up.
    root: bool,
    /// Turns about X, Y and Z in degrees and moves along them, each with a value for every frame.
    values: Vec<Vec<f32>>,
    /// Those of the active layer.
    keys: Vec<CurveKey>,
    /// Of the keys that have none of their own.
    ease: Ease,
    /// The active layer doesn't move the bone, so its keys can't be dragged.
    weightless: bool,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
struct CurveKey {
    frame: i32,
    /// Null for that of the clip.
    ease: Option<Ease>,
}

/// Where a curve should go through at a key.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct CurvePoint {
    pub frame: i32,
    /// 0 to 2 for turns, 3 to 5 for moves.
    pub channel: u8,
    pub value: f32,
    /// As in the question for the curves.
    pub offset: bool,
}

/// Null when no bone is worked on that the clip moves, and until the clip was decoded.
fn curves(project: &Project, args: OfCurves) -> Result<Option<Curves>> {
    let open = opened(project)?;
    let Some(clip) = decoded_clip(open, args.clip)? else { return Ok(None) };
    let tracks = Tracks::new(open, &clip);
    let Some(track) = tracks.selected(project).first().copied() else { return Ok(None) };
    let key = |key: &OffsetKey| CurveKey { frame: key.frame, ease: key.ease.map(Into::into) };
    let is_shown = |key: &&OffsetKey| usize::try_from(key.frame).is_ok_and(|frame| frame < clip.frame_count());
    let keys = clip.active().keys.get(&track).into_iter().flatten().filter(is_shown).map(key).collect();
    Ok(Some(Curves {
        name: tracks.name(track),
        root: track == KeyTrack::Root,
        values: channels(&clip, track, args.offset).into(),
        keys,
        ease: clip.ease.into(),
        weightless: clip.active_weight(track) < 1e-4,
    }))
}

/// The value of each channel in each frame. Turns go on beyond half a turn.
pub(super) fn channels(clip: &EditableClip, track: KeyTrack, offset: bool) -> [Vec<f32>; 6] {
    let count = clip.frame_count();
    let mut values: [Vec<f32>; 6] = std::array::from_fn(|_| Vec::with_capacity(count));
    for frame in 0..count {
        let (turn, r#move) = match (track, offset) {
            (KeyTrack::Root, true) => {
                let key = clip.offset_at(track, frame as f32);
                ([0.0, twist_angle(key.rotation, clip.up_axis()) * 180.0 / PI, 0.0], key.translation)
            }
            (KeyTrack::Root, false) => {
                let sample = clip.effective_root_motion().and_then(|motion| motion.get(frame)).copied();
                let sample = sample.unwrap_or(Vector4::ZERO);
                ([0.0, sample.w * 180.0 / PI, 0.0], sample.xyz())
            }
            (KeyTrack::Bone(_), true) => {
                let key = clip.offset_at(track, frame as f32);
                (to_degrees(key.rotation), key.translation)
            }
            (KeyTrack::Bone(track), false) => {
                let local = &clip.baked().frames.pose(frame)[track];
                (to_degrees(local.rotation), local.translation)
            }
        };
        let all = turn.into_iter().chain([r#move.x, r#move.y, r#move.z]);
        values.iter_mut().zip(all).for_each(|(channel, value)| channel.push(value));
    }
    for (index, channel) in values[..3].iter_mut().enumerate() {
        // The root's turn is added up already
        if track == KeyTrack::Root && index == 1 && !offset {
            continue;
        }
        for frame in 1..count {
            let step = channel[frame] - channel[frame - 1];
            channel[frame] -= (step / 360.0).round_ties_even() * 360.0;
        }
    }
    values
}

/// The key at the frame with one of its numbers changed: that of the key itself, or so that the motion as it plays gets there,
/// whatever the other layers do. `None` without a key there, or when the layer doesn't move the bone.
pub(super) fn curve_key(clip: &EditableClip, track: KeyTrack, point: &CurvePoint) -> Option<OffsetKey> {
    let CurvePoint { frame, channel, value, offset } = *point;
    let mut key = *key_at(clip, track, frame)?;
    if clip.active_weight(track) < 1e-4 {
        return None;
    }
    let axis = usize::from(channel % 3);
    let is_turn = match channel {
        0..=2 => true,
        3..=5 => false,
        _ => return None,
    };
    match (track, offset) {
        (KeyTrack::Root, _) if is_turn && axis != 1 => return None,
        (KeyTrack::Root, true) if is_turn => key.offset.rotation = about_up(clip, value),
        (KeyTrack::Root, false) => {
            let place = || with(clip.root_sample_at(frame as f32).xyz(), axis, value);
            let position = (!is_turn).then(place);
            let turn = is_turn.then_some(value * PI / 180.0);
            return key_at(&clip.keyed_root(frame, position, turn), track, frame).copied();
        }
        (_, true) if is_turn => {
            let mut turn = to_degrees(key.offset.rotation);
            turn[axis] = value;
            key.offset.rotation = from_degrees(turn);
        }
        (_, true) => key.offset.translation = with(key.offset.translation, axis, value),
        (KeyTrack::Bone(index), false) => {
            let local = clip.baked().frames.pose(usize::try_from(frame).ok()?).get(index)?;
            let rotation = is_turn.then(|| {
                let mut turn = to_degrees(local.rotation);
                turn[axis] = value;
                from_degrees(turn)
            });
            let translation = (!is_turn).then(|| with(local.translation, axis, value));
            return clip.key_for(index, frame, rotation, translation);
        }
    }
    Some(key)
}

/// A turn of the root in degrees.
pub(super) fn about_up(clip: &EditableClip, degrees: f32) -> Quaternion {
    Quaternion::from_axis_angle(clip.up_axis(), degrees * (PI / 180.0)).normalize()
}

fn with(mut place: Vector3, axis: usize, value: f32) -> Vector3 {
    *[&mut place.x, &mut place.y, &mut place.z][axis] = value;
    place
}
