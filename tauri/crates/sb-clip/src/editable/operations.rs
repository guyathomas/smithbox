//! Changes to a whole clip: smoothing, joining two and mirroring.

use std::collections::{BTreeSet, HashMap};

use sb_anim::QsTransform;
use sb_io::{Error, Quaternion, Result, Vector3, Vector4};
use sb_resources::animation_data::{BlendMode, SkeletonData};

use super::pose::{parent_pose, rest_pose, to_parent};
use super::root::{compose, relative};
use super::{blend, model_space, smooth, BoneOffset, ClipFrames, EditableClip, KeyEase, KeyTrack, OffsetKey};

/// A way for the root of a clip, from its start to its end. Characters face -Z.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RootPath {
    pub forward: f32,
    /// To the character's right.
    pub sideways: f32,
    pub upward: f32,
    /// In degrees, to the right.
    pub turn: f32,
    /// [`Hold`](KeyEase::Hold) is as [`Linear`](KeyEase::Linear).
    pub ease: KeyEase,
}

/// A smoothed clip and the most that changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Smoothed {
    pub clip: EditableClip,
    /// In degrees.
    pub largest_turn: f32,
    pub largest_move: f32,
}

impl EditableClip {
    /// Smooths the frames from one to another, each with those up to `radius` frames (1 to 60) before and after it. If the range
    /// doesn't reach an end of the clip, it comes in and goes over that many frames there. `tracks` is `None` for all. Scales
    /// and keys stay, the root motion too unless `root` is set.
    pub fn smoothed(&self, tracks: Option<&[usize]>, first: usize, last: usize, radius: usize, root: bool) -> Smoothed {
        let end = self.frames.last();
        let first = first.min(end);
        let last = last.clamp(first, end);
        let radius = radius.clamp(1, 60) as isize;
        let sigma = radius as f32 / 2.0;
        let kernel: Vec<_> =
            (-radius..=radius).map(|step| (step, (-(step * step) as f32 / (2.0 * sigma * sigma)).exp())).collect();

        let amount = |frame: usize| {
            let edge = |steps: usize| (steps + 1) as f32 / (radius + 1) as f32;
            let mut amount = 1.0f32;
            if first > 0 {
                amount = amount.min(edge(frame - first));
            }
            if last < end {
                amount = amount.min(edge(last - frame));
            }
            smooth(amount)
        };

        let mut frames = self.frames_mut();
        let (mut largest_turn, mut largest_move) = (0.0f32, 0.0f32);
        let all: Vec<_> = (0..self.track_count()).collect();
        for &track in tracks.unwrap_or(&all).iter().filter(|&&track| track < self.track_count()) {
            for frame in first..=last {
                let own = self.frames.pose(frame)[track];
                let mut rotation = Vector4::ZERO;
                let mut translation = Vector3::ZERO;
                let mut total = 0.0;
                for &(step, weight) in &kernel {
                    let (near, place) = self.frames.reflected(track, frame as isize + step);
                    let near = if near.dot(own.rotation) < 0.0 { -near } else { near };
                    rotation += Vector4::from(near) * weight;
                    translation += place * weight;
                    total += weight;
                }
                let average = QsTransform {
                    rotation: Quaternion::from(rotation).normalize(),
                    translation: translation / total,
                    scale: own.scale,
                };
                let new = QsTransform { scale: own.scale, ..blend(&own, &average, amount(frame)) };
                frames.pose_mut(frame)[track] = new;
                largest_turn = largest_turn.max(angle_between(own.rotation, new.rotation));
                largest_move = largest_move.max((own.translation - new.translation).length());
            }
        }

        if let (true, Some(motion), Some(new)) = (root, self.frames.root_motion(), &mut frames.root_motion) {
            let at = |frame: isize| match usize::try_from(frame) {
                Err(_) => 2.0 * motion[0] - motion[frame.unsigned_abs().min(end)],
                Ok(frame) if frame > end => 2.0 * motion[end] - motion[(2 * end).saturating_sub(frame)],
                Ok(frame) => motion[frame],
            };
            for frame in first..=last {
                let mut sum = Vector4::ZERO;
                let mut total = 0.0;
                for &(step, weight) in &kernel {
                    sum += at(frame as isize + step) * weight;
                    total += weight;
                }
                new[frame] = motion[frame].lerp(sum / total, amount(frame));
                largest_move = largest_move.max((new[frame] - motion[frame]).xyz().length());
            }
        }
        Smoothed { clip: self.with_frames(frames), largest_turn, largest_move }
    }

    /// Another clip after this one. The last frames of this one go over into the first of the other, `blend_frames` of them. The root
    /// goes on from where this one left it. Both need the same tracks. The keys of the other one are lost and those of this one
    /// stay, so both should be [baked](Self::baked) first.
    pub fn spliced(&self, next: &Self, blend_frames: usize) -> Result<Self> {
        let fail = |message| Err(Error::invalid_operation(message));
        if self.track_count() != next.track_count() || self.track_to_bone != next.track_to_bone {
            return fail("The clips don't animate the same bones in the same order.");
        }
        if self.frames.float_tracks != next.frames.float_tracks {
            return fail("The clips don't have the same float tracks.");
        }
        if self.blend_mode != next.blend_mode {
            return fail("One clip is additive and the other isn't.");
        }
        let (a, b) = (&*self.frames, &*next.frames);
        let overlap = blend_frames.min(a.count.min(b.count) - 1);
        // Where the other one starts
        let offset = a.count - overlap;
        let count = offset + b.count;
        let weight = |frame: usize| (frame - offset + 1) as f32 / (overlap + 1) as f32;

        let mut transforms = Vec::with_capacity(count * a.tracks);
        let mut floats = Vec::with_capacity(count * a.float_tracks);
        for frame in 0..count {
            if frame < offset {
                transforms.extend_from_slice(a.pose(frame));
                floats.extend_from_slice(a.floats(frame));
            } else if frame >= a.count {
                transforms.extend_from_slice(b.pose(frame - offset));
                floats.extend_from_slice(b.floats(frame - offset));
            } else {
                let (weight, other) = (weight(frame), frame - offset);
                transforms.extend(a.pose(frame).iter().zip(b.pose(other)).map(|(a, b)| blend(a, b, weight)));
                floats.extend(a.floats(frame).iter().zip(b.floats(other)).map(|(a, b)| a + (b - a) * weight));
            }
        }

        // The steps are blended rather than the places, which would pull the root to the way of the other clip
        let root_motion = (a.root_motion.is_some() || b.root_motion.is_some()).then(|| {
            let up = self.up_axis();
            let step = |frames: &ClipFrames, frame: usize| relative(frames.root(frame - 1), frames.root(frame), up);
            let mut root = vec![a.root(0)];
            for frame in 1..count {
                let own = (frame < a.count).then(|| step(a, frame));
                // The other one has no step to its first frame
                let other = (frame > offset).then(|| step(b, frame - offset));
                let step = match (own, other) {
                    (Some(own), Some(other)) => own.lerp(other, weight(frame)),
                    (own, other) => own.or(other).unwrap_or(Vector4::ZERO),
                };
                root.push(compose(root[frame - 1], step, up));
            }
            root
        });
        let shape = [a.tracks, a.float_tracks];
        Ok(self.with_frames(ClipFrames::new(count, shape, transforms, floats, root_motion)?))
    }

    /// The clip as in a mirror between left and right. Each bone does what the [bone of the other side](mirror_bone_name) does:
    /// as far as that is turned away from its reference pose in model space, it is turned from its own. That holds for every
    /// reference pose, as long as the skeleton is the same on both sides. The keys aren't mirrored, so they should be
    /// [baked](Self::baked) first.
    pub fn mirrored(&self, skeleton: &SkeletonData) -> Result<Self> {
        if self.blend_mode != BlendMode::Normal {
            return Err(Error::invalid_operation("An additive clip can't be mirrored."));
        }
        let side = self.side_axis();
        let mirror = mirror_bones(skeleton);
        let tracks = self.bone_tracks(skeleton.bones.len());
        let rest = rest_pose(skeleton);
        let mut frames = self.frames_mut();
        for frame in 0..frames.count {
            let old = self.frames.pose(frame);
            let local = |bone: usize| match tracks[bone] {
                Some(track) => old[track],
                None => skeleton.bones[bone].reference_pose,
            };
            let pose = model_space(skeleton, local);
            let mirrored = |bone: usize| {
                let other = &pose[mirror[bone]];
                let turned = other.rotation * rest[mirror[bone]].rotation.inverse();
                QsTransform {
                    translation: reflect(other.translation, side),
                    rotation: (reflect_rotation(turned, side) * rest[bone].rotation).normalize(),
                    scale: other.scale,
                }
            };
            let mirrored: Vec<_> = (0..pose.len()).map(mirrored).collect();
            for (track, new) in frames.pose_mut(frame).iter_mut().enumerate() {
                let Some(bone) = self.bone_of(track).filter(|&bone| bone < pose.len()) else { continue };
                let scale = local(mirror[bone]).scale;
                let own = &mirrored[bone];
                *new = if skeleton.bones[bone].parent.is_none() {
                    QsTransform { scale, ..*own }
                } else {
                    let parent = parent_pose(skeleton, &mirrored, bone);
                    QsTransform {
                        translation: to_parent(&parent, own.translation),
                        rotation: (parent.rotation.inverse() * own.rotation).normalize(),
                        scale,
                    }
                };
            }
        }
        for sample in frames.root_motion.iter_mut().flatten() {
            *sample = reflect(sample.xyz(), side).extend(-sample.w);
        }
        Ok(self.with_frames(frames))
    }

    /// The bones whose motion [`mirrored`](Self::mirrored) loses, by name: the clip has no track for the bone of the other side.
    pub fn unpaired_bones<'a>(&self, skeleton: &'a SkeletonData) -> Vec<&'a str> {
        let mirror = mirror_bones(skeleton);
        let tracks = (0..self.track_count()).filter_map(|track| self.bone_of(track));
        let tracked: BTreeSet<_> = tracks.filter(|&bone| bone < mirror.len()).collect();
        let unpaired = tracked.iter().filter(|&&bone| !tracked.contains(&mirror[bone]));
        unpaired.map(|&bone| &*skeleton.bones[bone].name).collect()
    }

    /// Mirrors the active layer's keys of a bone onto another one, usually that of the other side, in place of what that had. Each
    /// changes the pose on its side as the first one does on the other, whatever the axes of the bones are. The clip itself isn't
    /// mirrored. `None` if the first has no keys or one of them has no track.
    pub fn with_mirrored_keys(&self, skeleton: &SkeletonData, from: usize, to: usize) -> Option<Self> {
        let tracks = self.bone_tracks(skeleton.bones.len());
        let track_of = |bone: usize| tracks.get(bone).copied().flatten().map(KeyTrack::Bone);
        let (from_track, to_track) = (track_of(from)?, track_of(to)?);
        let keys = self.active().keys.get(&from_track).filter(|_| from_track != to_track)?;

        let side = self.side_axis();
        let mirrored = keys.iter().map(|key| {
            let pose = self.model_pose(skeleton, key.frame as f32);
            let (a, b) = (parent_pose(skeleton, &pose, from), parent_pose(skeleton, &pose, to));
            let back = b.rotation.inverse();
            let turn = reflect_rotation(a.rotation * key.offset.rotation * a.rotation.inverse(), side);
            let moved = reflect((key.offset.translation * a.scale).rotate(a.rotation), side);
            let offset = BoneOffset {
                rotation: (back * turn * b.rotation).normalize(),
                translation: super::divide(moved.rotate(back), b.scale),
            };
            OffsetKey { offset, ..*key }
        });
        let mirrored = mirrored.collect();
        Some(self.edited(|clip| drop(clip.active_mut().keys.insert(to_track, mirrored))))
    }
}

impl ClipFrames {
    /// A track for smoothing. Beyond an end of the clip it is mirrored through the last frame, so that a steady motion goes on and
    /// that frame stays.
    fn reflected(&self, track: usize, frame: isize) -> (Quaternion, Vector3) {
        let end = self.last() as isize;
        if (0..=end).contains(&frame) {
            let own = &self.pose(frame as usize)[track];
            return (own.rotation, own.translation);
        }
        let pivot = if frame < 0 { 0 } else { end };
        let mirror = (2 * pivot - frame).clamp(0, end);
        let (pivot, mirror) = (&self.pose(pivot as usize)[track], &self.pose(mirror as usize)[track]);
        let rotation = if mirror.rotation.dot(pivot.rotation) < 0.0 { -mirror.rotation } else { mirror.rotation };
        (
            (pivot.rotation * rotation.inverse() * pivot.rotation).normalize(),
            2.0 * pivot.translation - mirror.translation,
        )
    }
}

/// In degrees.
fn angle_between(a: Quaternion, b: Quaternion) -> f32 {
    let dot = a.normalize().dot(b.normalize()).abs().min(1.0);
    2.0 * dot.acos() * 180.0 / std::f32::consts::PI
}

/// For each bone the one of the other side, or itself.
fn mirror_bones(skeleton: &SkeletonData) -> Vec<usize> {
    let mut by_name = HashMap::new();
    for (index, bone) in skeleton.bones.iter().enumerate() {
        by_name.entry(&*bone.name).or_insert(index);
    }
    let mirror = |(index, name): (usize, &str)| *by_name.get(&*mirror_bone_name(name)).unwrap_or(&index);
    skeleton.bones.iter().map(|bone| &*bone.name).enumerate().map(mirror).collect()
}

/// The name of a bone on the other side: `L_` and `R_` at the start, `_L` and `_R` at the end, or `Left` and `Right` anywhere are
/// swapped. Without any of them it is the same.
pub fn mirror_bone_name(name: &str) -> String {
    for (from, to) in [("L_", "R_"), ("R_", "L_"), ("l_", "r_"), ("r_", "l_")] {
        if let Some(rest) = name.strip_prefix(from) {
            return format!("{to}{rest}");
        }
    }
    for (from, to) in [("_L", "_R"), ("_R", "_L")] {
        if let Some(rest) = name.strip_suffix(from) {
            return format!("{rest}{to}");
        }
    }
    if name.contains("Left") {
        name.replace("Left", "Right")
    } else {
        name.replace("Right", "Left")
    }
}

/// On the other side of a plane through the origin.
fn reflect(place: Vector3, normal: Vector3) -> Vector3 {
    place - 2.0 * place.dot(normal) * normal
}

/// As in a mirror: about the reflected axis, the other way round.
fn reflect_rotation(rotation: Quaternion, normal: Vector3) -> Quaternion {
    let axis = -reflect(Vector3::new(rotation.x, rotation.y, rotation.z), normal);
    Quaternion::from(axis.extend(rotation.w))
}
