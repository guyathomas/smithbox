//! Bends an arm or a leg so that its hand or foot gets to a place.
//!
//! The elbow or knee stays on the side where it is. The two bones above the last one keep their twist, as each turns the shortest way to
//! where it has to point.

use sb_anim::QsTransform;
use sb_io::{Quaternion, Vector3};
use sb_resources::animation_data::SkeletonData;

use super::pose::{between, parent, parent_pose, rest_pose};
use super::{blend_weight, EditableClip, KeyTrack};

const EPSILON: f32 = 1e-5;

/// The bones of a limb: an upper arm or thigh, a forearm or calf, and a hand or foot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IkChain {
    pub bones: [usize; 3],
    /// Those of the clip that move them.
    pub tracks: [usize; 3],
}

/// The rotations of the bones of an [`IkChain`].
pub type LimbRotations = [Quaternion; 3];

impl IkChain {
    /// The limb that ends with a bone. `None` if the bone and the two above it aren't all moved by the clip, or have no length.
    pub fn new(clip: &EditableClip, skeleton: &SkeletonData, end: usize) -> Option<Self> {
        let tracks = clip.bone_tracks(skeleton.bones.len());
        let end_track = (*tracks.get(end)?)?;
        let lower = parent(skeleton, end)?;
        let upper = parent(skeleton, lower)?;
        let rest = rest_pose(skeleton);
        let has_length = |a: usize, b: usize| (rest[b].translation - rest[a].translation).length() >= 1e-3;
        (has_length(upper, lower) && has_length(lower, end))
            .then_some(Self { bones: [upper, lower, end], tracks: [tracks[upper]?, tracks[lower]?, end_track] })
    }

    /// The rotations in model space with which the last bone is at a place, or as near to it as the limb reaches. With
    /// `end_rotation` that bone is turned so, without it turns with the limb.
    pub fn solve(&self, pose: &[QsTransform], target: Vector3, end_rotation: Option<Quaternion>) -> LimbRotations {
        let [a, b, c] = self.bones.map(|bone| pose[bone].translation);
        let [upper, lower, end] = self.bones.map(|bone| pose[bone].rotation);
        let (upper_length, lower_length) = ((b - a).length(), (c - b).length());
        let to_target = target - a;
        if to_target.length() < EPSILON || upper_length < EPSILON || lower_length < EPSILON {
            return [upper, lower, end_rotation.unwrap_or(end)];
        }

        // Never quite straight, so that the side of the joint is known afterwards
        let (least, most) = ((upper_length - lower_length).abs() + EPSILON, (upper_length + lower_length) * 0.9999);
        let reach = to_target.length().max(least).min(most);
        let direction = to_target.normalize();
        let side = bend_side([a, b, c], direction);

        let cos =
            (upper_length * upper_length + reach * reach - lower_length * lower_length) / (2.0 * upper_length * reach);
        let cos = cos.clamp(-1.0, 1.0);
        let sin = (1.0 - cos * cos).sqrt();
        let joint = a + upper_length * (cos * direction + sin * side);
        let new_end = a + reach * direction;

        let turn_upper = turn_between(b - a, joint - a);
        let turn_lower = turn_between((c - b).rotate(turn_upper), new_end - joint);
        [
            (turn_upper * upper).normalize(),
            (turn_lower * turn_upper * lower).normalize(),
            end_rotation.unwrap_or_else(|| (turn_lower * turn_upper * end).normalize()),
        ]
    }

    /// Rotations in model space as ones relative to the parents.
    pub fn to_local(&self, skeleton: &SkeletonData, pose: &[QsTransform], model: LimbRotations) -> LimbRotations {
        let [upper, lower, end] = model;
        let parent = parent_pose(skeleton, pose, self.bones[0]).rotation;
        [
            (parent.inverse() * upper).normalize(),
            (upper.inverse() * lower).normalize(),
            (lower.inverse() * end).normalize(),
        ]
    }
}

/// Where the joint goes from the line of the reach: at right angles to it and to the hinge of the limb, on the side where it is now.
/// Its own way off the new line would do for small moves only, and bend an elbow backwards after large ones.
fn bend_side([a, b, c]: [Vector3; 3], direction: Vector3) -> Vector3 {
    let joint = b - a;
    let hinge = joint.cross(c - b);
    let side = hinge.cross(direction);
    if hinge.length_squared() > EPSILON * EPSILON && side.length_squared() > EPSILON * EPSILON {
        let now = hinge.cross(c - a);
        return if now.dot(joint) < 0.0 { -side } else { side }.normalize();
    }
    // The limb is straight, or reaches along its hinge
    let side = joint - joint.dot(direction) * direction;
    if side.length_squared() < EPSILON * EPSILON {
        let other = if direction.y.abs() < 0.9 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
        return direction.cross(other).normalize();
    }
    side.normalize()
}

impl EditableClip {
    /// The clip with keys that put the last bone of a limb at a place in model space. With `keep_end` that bone stays turned as it
    /// is.
    pub fn keyed_reach(
        &self,
        skeleton: &SkeletonData,
        limb: &IkChain,
        frame: i32,
        target: Vector3,
        keep_end: bool,
    ) -> Self {
        let pose = self.model_pose(skeleton, frame as f32);
        let end = keep_end.then(|| pose[limb.bones[2]].rotation);
        let local = limb.to_local(skeleton, &pose, limb.solve(&pose, target, end));
        let keys = limb.tracks.into_iter().zip(local);
        let keys =
            keys.filter_map(|(track, rotation)| Some((track, self.key_for(track, frame, Some(rotation), None)?)));
        keys.fold(self.clone(), |clip, (track, key)| clip.with_key(KeyTrack::Bone(track), key))
    }

    /// Keeps the last bone of a limb where it is in a frame until another one, for feet that slide. It is the place in the world, to
    /// which the root motion brings the character. It comes in and goes over `blend` frames before and after them. With
    /// `keep_rotation` the bone also stays turned as it is there. This changes the frames below the keys, so that the clip
    /// with its keys has this pose.
    pub fn planted(
        &self,
        skeleton: &SkeletonData,
        limb: &IkChain,
        [first, last]: [usize; 2],
        blend: usize,
        keep_rotation: bool,
    ) -> Self {
        let first = first.min(self.frames.last());
        let last = last.clamp(first, self.frames.last());
        let end = limb.bones[2];
        let (pin, pin_root) = (self.model_pose(skeleton, first as f32)[end], self.root_matrix(first as f32));
        let pin_place = pin.translation.transform(&pin_root);
        let pin_rotation = (Quaternion::from_rotation_matrix(&pin_root) * pin.rotation).normalize();

        let mut frames = self.frames_mut();
        for frame in first.saturating_sub(blend)..=last.saturating_add(blend).min(self.frames.last()) {
            let weight = blend_weight(frame, first, last, blend);
            if weight <= 0.0 {
                continue;
            }
            let time = frame as f32;
            let root = self.root_matrix(time);
            // Only turns and moves, so it can be inverted unless it has no numbers
            let Some(to_model) = root.invert() else { continue };
            let back = Quaternion::from_rotation_matrix(&root).inverse();
            let pose = self.model_pose(skeleton, time);
            let pinned = (pin_place.transform(&to_model), (back * pin_rotation).normalize());
            let (place, rotation) = between(&pose[end], pinned, weight);
            let solved = limb.solve(&pose, place, keep_rotation.then_some(rotation));
            for (track, rotation) in limb.tracks.into_iter().zip(limb.to_local(skeleton, &pose, solved)) {
                let keys = self.composite_offset(KeyTrack::Bone(track), time, ..).rotation;
                frames.pose_mut(frame)[track].rotation = (keys.inverse() * rotation).normalize();
            }
        }
        self.with_frames(frames)
    }

    /// The frames in which a bone stands on the ground: no higher than `height` above its lowest place in the clip, and slower than
    /// `speed` a second, for at least `min_frames`. They can be [`planted`](Self::planted).
    pub fn contacts(
        &self,
        skeleton: &SkeletonData,
        bone: usize,
        height: f32,
        speed: f32,
        min_frames: usize,
    ) -> Vec<[usize; 2]> {
        let count = self.frame_count();
        if count < 2 || bone >= skeleton.bones.len() || self.frame_duration <= 0.0 {
            return Vec::new();
        }
        let up = self.up_axis();
        let place = |frame: usize| {
            let frame = frame as f32;
            self.model_pose(skeleton, frame)[bone].translation.transform(&self.root_matrix(frame))
        };
        let places: Vec<_> = (0..count).map(place).collect();
        let floor = places.iter().map(|place| place.dot(up)).fold(f32::INFINITY, f32::min);
        let stands = |frame: usize| {
            let (before, after) = (frame.saturating_sub(1), (frame + 1).min(count - 1));
            let moved = (places[after] - places[before]).length();
            let velocity = moved / ((after - before) as f32 * self.frame_duration);
            places[frame].dot(up) - floor <= height && velocity <= speed
        };
        let mut contacts: Vec<[usize; 2]> = Vec::new();
        for frame in (0..count).filter(|&frame| stands(frame)) {
            match contacts.last_mut() {
                // No foot is lifted for as short as two frames
                Some([_, last]) if frame - *last <= 3 => *last = frame,
                _ => contacts.push([frame, frame]),
            }
        }
        contacts.retain(|[first, last]| last - first + 1 >= min_frames);
        contacts
    }

    /// [`planted`](Self::planted) for several ranges, which are in order. Between two of them each blends over half of the way at most.
    pub fn planted_at_all(
        &self,
        skeleton: &SkeletonData,
        limb: &IkChain,
        contacts: &[[usize; 2]],
        blend: usize,
        keep_rotation: bool,
    ) -> Self {
        let gap = |before: &[usize; 2], after: &[usize; 2]| after[0].saturating_sub(before[1] + 1) / 2;
        let mut clip = self.clone();
        for (index, &range) in contacts.iter().enumerate() {
            let before = index.checked_sub(1).map(|before| gap(&contacts[before], &range));
            let after = contacts.get(index + 1).map(|after| gap(&range, after));
            let blend = before.into_iter().chain(after).fold(blend, usize::min);
            clip = clip.planted(skeleton, limb, range, blend, keep_rotation);
        }
        clip
    }
}

/// The shortest turn from one direction to another.
pub fn turn_between(from: Vector3, to: Vector3) -> Quaternion {
    if from.length_squared() < EPSILON * EPSILON || to.length_squared() < EPSILON * EPSILON {
        return Quaternion::IDENTITY;
    }
    let (from, to) = (from.normalize(), to.normalize());
    let dot = from.dot(to);
    if dot > 1.0 - 1e-7 {
        return Quaternion::IDENTITY;
    }
    if dot < -1.0 + 1e-6 {
        // Half a turn about any axis at right angles
        let axis = from.cross(if from.x.abs() < 0.9 { Vector3::UNIT_X } else { Vector3::UNIT_Y });
        return Quaternion::from_axis_angle(axis.normalize(), std::f32::consts::PI);
    }
    Quaternion::from(from.cross(to).extend(1.0 + dot)).normalize()
}
