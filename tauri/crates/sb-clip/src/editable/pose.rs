//! Where the bones of a clip are in the model.

use sb_anim::QsTransform;
use sb_io::{Quaternion, Vector3};
use sb_resources::animation_data::SkeletonData;

use super::{divide, slerp, BoneOffset, EditableClip, KeyTrack, OffsetKey};

/// The parent of a bone, unless the skeleton is damaged.
pub(super) fn parent(skeleton: &SkeletonData, bone: usize) -> Option<usize> {
    skeleton.bones[bone].parent.filter(|&parent| parent < skeleton.bones.len() && parent != bone)
}

/// Transforms relative to the parents as ones in model space. A bone's scale isn't passed on to the scales of its children, only to
/// how far away they are.
pub fn model_space(skeleton: &SkeletonData, local: impl Fn(usize) -> QsTransform) -> Vec<QsTransform> {
    let mut all = vec![QsTransform::IDENTITY; skeleton.bones.len()];
    for bone in skeleton.order() {
        let own = local(bone);
        all[bone] = match parent(skeleton, bone) {
            None => QsTransform { rotation: own.rotation.normalize(), ..own },
            Some(parent) => {
                let parent = &all[parent];
                QsTransform {
                    translation: parent.translation + (own.translation * parent.scale).rotate(parent.rotation),
                    rotation: (parent.rotation * own.rotation).normalize(),
                    scale: own.scale,
                }
            }
        };
    }
    all
}

/// The reference pose in model space.
pub(super) fn rest_pose(skeleton: &SkeletonData) -> Vec<QsTransform> {
    model_space(skeleton, |bone| skeleton.bones[bone].reference_pose)
}

/// The transform in model space that the children of a bone are relative to.
pub(super) fn parent_pose(skeleton: &SkeletonData, pose: &[QsTransform], bone: usize) -> QsTransform {
    parent(skeleton, bone).map_or(QsTransform::IDENTITY, |parent| pose[parent])
}

/// A place in model space as one relative to a bone.
pub(super) fn to_parent(parent: &QsTransform, position: Vector3) -> Vector3 {
    divide((position - parent.translation).rotate(parent.rotation.inverse()), parent.scale)
}

impl EditableClip {
    /// Where every bone is in model space at a time in frames, with the keys. Bones without a track are in their reference pose.
    pub fn model_pose(&self, skeleton: &SkeletonData, frame: f32) -> Vec<QsTransform> {
        let clip = self.baked();
        let tracks = clip.bone_tracks(skeleton.bones.len());
        model_space(skeleton, |bone| match tracks[bone] {
            Some(track) => clip.frames.sample(track, frame),
            None => skeleton.bones[bone].reference_pose,
        })
    }

    /// The clip with a key that puts a bone at a place in model space, turns it, or both. What isn't given stays as the key had
    /// it.
    pub fn keyed_to_model_pose(
        &self,
        skeleton: &SkeletonData,
        bone: usize,
        track: usize,
        frame: i32,
        position: Option<Vector3>,
        rotation: Option<Quaternion>,
    ) -> Self {
        let pose = self.model_pose(skeleton, frame as f32);
        let parent = parent_pose(skeleton, &pose, bone);
        let rotation = rotation.map(|rotation| (parent.rotation.inverse() * rotation).normalize());
        let translation = position.map(|position| to_parent(&parent, position));
        match self.key_for(track, frame, rotation, translation) {
            Some(key) => self.with_key(KeyTrack::Bone(track), key),
            None => self.clone(),
        }
    }

    /// The key of the active layer with which a track has this transform, relative to its parent, whatever the other layers do.
    /// What isn't given stays as the key had it. `None` if the layer doesn't act on the track.
    pub fn key_for(
        &self,
        track: usize,
        frame: i32,
        rotation: Option<Quaternion>,
        translation: Option<Vector3>,
    ) -> Option<OffsetKey> {
        let (active, key_track, time) = (self.active_layer, KeyTrack::Bone(track), frame as f32);
        let weight = self.active_weight(key_track);
        if weight.abs() < 1e-4 {
            return None;
        }
        let below = self.composite_offset(key_track, time, ..active).apply(&self.frames.sample(track, time));
        let above = self.composite_offset(key_track, time, active + 1..);
        let mut offset = self.offset_at(key_track, time);
        if let Some(rotation) = rotation {
            let own = (above.rotation.inverse() * rotation * below.rotation.inverse()).normalize();
            offset.rotation = BoneOffset { rotation: own, ..BoneOffset::IDENTITY }.scaled(1.0 / weight).rotation;
        }
        if let Some(translation) = translation {
            offset.translation = (translation - below.translation - above.translation) / weight;
        }
        Some(OffsetKey { frame, offset, ease: None })
    }
}

/// A place and a rotation on the way from one to another, by the short way.
pub(super) fn between(from: &QsTransform, to: (Vector3, Quaternion), weight: f32) -> (Vector3, Quaternion) {
    (from.translation.lerp(to.0, weight), slerp(from.rotation, to.1, weight))
}
