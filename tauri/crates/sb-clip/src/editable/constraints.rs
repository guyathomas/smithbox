//! Ties a bone to another one or lets it point somewhere, as keys on a layer of its own. So it can be muted, weighted or removed with
//! that layer, and made again when the clip below has changed.

use std::sync::Arc;

use sb_anim::QsTransform;
use sb_io::{Quaternion, Vector3};
use sb_resources::animation_data::SkeletonData;

use super::pose::{between, parent_pose, to_parent};
use super::{
    blend_weight, slerp, turn_between, BoneOffset, EditableClip, IkChain, KeyEase, KeyTrack, OffsetKey, TrackKeys,
};

/// The frames that a constraint holds for, and over how many before and after them it comes in and goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub first: usize,
    pub last: usize,
    pub blend: usize,
}

/// A clip with a constraint on a layer on top. The active layer is the one that was it before.
#[derive(Debug, Clone, PartialEq)]
pub struct Constrained {
    pub clip: EditableClip,
    pub layer: usize,
    /// How many frames have keys.
    pub frames: usize,
}

/// Keeps a bone where it is relative to another one in a frame, such as a hand on a weapon. If the bone ends a
/// [limb](IkChain), that bends, otherwise the bone itself moves. With `keep_rotation` it also turns with the other one.
pub fn child_of(
    clip: &EditableClip,
    skeleton: &SkeletonData,
    [bone, other]: [usize; 2],
    reference: usize,
    span: Span,
    keep_rotation: bool,
    layer_name: &str,
) -> Constrained {
    let pose = clip.model_pose(skeleton, reference.min(clip.frames.last()) as f32);
    let back = pose[other].rotation.inverse();
    let place = (pose[bone].translation - pose[other].translation).rotate(back);
    let rotation = (back * pose[bone].rotation).normalize();
    let limb = IkChain::new(clip, skeleton, bone);
    let track = clip.bone_tracks(skeleton.bones.len())[bone];

    bake(clip, skeleton, span, layer_name, |pose, weight, key| {
        let other = &pose[other];
        let target = (other.translation + place.rotate(other.rotation), (other.rotation * rotation).normalize());
        let (place, rotation) = between(&pose[bone], target, weight);
        let rotation = keep_rotation.then_some(rotation);
        if let Some(limb) = &limb {
            let local = limb.to_local(skeleton, pose, limb.solve(pose, place, rotation));
            for (track, rotation) in limb.tracks.into_iter().zip(local) {
                key(track, Some(rotation), None);
            }
        } else if let Some(track) = track {
            let parent = parent_pose(skeleton, pose, bone);
            let rotation = rotation.map(|rotation| (parent.rotation.inverse() * rotation).normalize());
            key(track, rotation, Some(to_parent(&parent, place)));
        }
    })
}

/// Turns a bone so that its [axis](aim_axis) points at a place: `offset` from another bone, or from the origin without one.
pub fn aim(
    clip: &EditableClip,
    skeleton: &SkeletonData,
    bone: usize,
    target: Option<usize>,
    offset: Vector3,
    span: Span,
    layer_name: &str,
) -> Constrained {
    let track = clip.bone_tracks(skeleton.bones.len())[bone];
    let axis = aim_axis(clip, skeleton, bone, target, offset, span.first);
    bake(clip, skeleton, span, layer_name, |pose, weight, key| {
        let (Some(track), Some(to)) = (track, way_to(pose, bone, target, offset)) else { return };
        let own = pose[bone].rotation;
        let turn = slerp(Quaternion::IDENTITY, turn_between(axis.rotate(own), to), weight);
        let parent = parent_pose(skeleton, pose, bone).rotation;
        key(track, Some((parent.inverse() * (turn * own).normalize()).normalize()), None);
    })
}

/// The axis of a bone that points nearest to the target in a frame, which is the one that [`aim`] uses.
pub fn aim_axis(
    clip: &EditableClip,
    skeleton: &SkeletonData,
    bone: usize,
    target: Option<usize>,
    offset: Vector3,
    frame: usize,
) -> Vector3 {
    let pose = clip.model_pose(skeleton, frame.min(clip.frames.last()) as f32);
    let Some(to) = way_to(&pose, bone, target, offset) else { return Vector3::UNIT_Z };
    let mut best = (Vector3::UNIT_X, f32::NEG_INFINITY);
    for axis in [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z].into_iter().flat_map(|axis| [axis, -axis]) {
        let nearness = axis.rotate(pose[bone].rotation).dot(to);
        if nearness > best.1 {
            best = (axis, nearness);
        }
    }
    best.0
}

/// The direction from a bone to its target. `None` if it is there.
fn way_to(pose: &[QsTransform], bone: usize, target: Option<usize>, offset: Vector3) -> Option<Vector3> {
    let to = target.map_or(Vector3::ZERO, |target| pose[target].translation) + offset - pose[bone].translation;
    (to.length_squared() >= 1e-10).then(|| to.normalize())
}

/// Sets a key on a track so that it has a rotation or a place relative to its parent.
type SetKey<'a> = dyn FnMut(usize, Option<Quaternion>, Option<Vector3>) + 'a;

/// `solve` gets the pose of each frame, how much the constraint does there, and what sets the keys. Keys without an offset right
/// before and after them keep the layer from doing anything elsewhere.
fn bake(
    clip: &EditableClip,
    skeleton: &SkeletonData,
    Span { first, last, blend }: Span,
    layer_name: &str,
    solve: impl Fn(&[QsTransform], f32, &mut SetKey),
) -> Constrained {
    let end = clip.frames.last();
    let first = first.min(end);
    let last = last.clamp(first, end);
    let from = first.saturating_sub(blend);
    let to = last.saturating_add(blend).min(end);

    let layered = clip.with_new_layer(layer_name);
    let mut keys = TrackKeys::new();
    for frame in from..=to {
        let mut set = |track: usize, rotation: Option<Quaternion>, place: Option<Vector3>| {
            if let Some(key) = layered.key_for(track, frame as i32, rotation, place) {
                let key = OffsetKey { ease: Some(KeyEase::Linear), ..key };
                keys.entry(KeyTrack::Bone(track)).or_default().push(key);
            }
        };
        solve(&clip.model_pose(skeleton, frame as f32), blend_weight(frame, first, last, blend), &mut set);
    }
    let nothing = |frame: usize| OffsetKey { frame: frame as i32, offset: BoneOffset::IDENTITY, ease: None };
    for keys in keys.values_mut() {
        if first > blend {
            keys.insert(0, nothing(from - 1));
        }
        if to < end && to == last + blend {
            keys.push(nothing(to + 1));
        }
    }

    let layer = layered.active_layer;
    let clip = layered.edited(|new| {
        Arc::make_mut(&mut new.layers[layer]).keys = keys;
        new.active_layer = clip.active_layer;
    });
    Constrained { clip, layer, frames: to - from + 1 }
}
