//! The root motion of a clip with its keys, and what changes it.

use std::f32::consts::PI;
use std::sync::Arc;

use sb_io::numerics::Matrix4x4;
use sb_io::{Error, Quaternion, Result, Vector3, Vector4};
use sb_resources::animation_data::SkeletonData;

use super::pose::{parent, parent_pose, rest_pose, to_parent};
use super::{smooth, BoneOffset, ClipData, EditableClip, KeyEase, KeyTrack, OffsetKey, RootPath};

/// How far a rotation turns about an axis in radians, by the short way.
pub fn twist_angle(rotation: Quaternion, axis: Vector3) -> f32 {
    let angle = twist(rotation.normalize(), axis);
    if angle > PI {
        angle - 2.0 * PI
    } else if angle < -PI {
        angle + 2.0 * PI
    } else {
        angle
    }
}

fn twist(rotation: Quaternion, axis: Vector3) -> f32 {
    let along = Vector3::new(rotation.x, rotation.y, rotation.z).dot(axis);
    2.0 * along.atan2(rotation.w)
}

/// Within half a turn either way.
fn wrap(mut angle: f32) -> f32 {
    // An angle this large has no fraction left, and taking a turn from it would change nothing
    if angle.is_nan() || angle.abs() >= 1e6 {
        return angle;
    }
    while angle > PI {
        angle -= 2.0 * PI;
    }
    while angle < -PI {
        angle += 2.0 * PI;
    }
    angle
}

// In a sample of root motion a point x of the character is at x turned about up by W, plus XYZ

/// A sample as seen from another one.
pub(super) fn relative(from: Vector4, to: Vector4, up: Vector3) -> Vector4 {
    let back = Quaternion::from_axis_angle(up, -from.w);
    (to.xyz() - from.xyz()).rotate(back).extend(to.w - from.w)
}

/// A step that goes on from a sample.
pub(super) fn compose(from: Vector4, step: Vector4, up: Vector3) -> Vector4 {
    let turned = step.xyz().rotate(Quaternion::from_axis_angle(up, from.w));
    (turned + from.xyz()).extend(from.w + step.w)
}

impl ClipData {
    /// The axis that the root turns about, with a length of 1.
    pub fn up_axis(&self) -> Vector3 {
        let up = self.up.xyz();
        if up.length_squared() > 1e-8 {
            up.normalize()
        } else {
            Vector3::UNIT_Y
        }
    }

    /// The normal of the plane between a character's left and right.
    pub(super) fn side_axis(&self) -> Vector3 {
        let forward = self.forward.xyz();
        let forward = if forward.length_squared() > 1e-8 { forward.normalize() } else { Vector3::UNIT_Z };
        let side = self.up_axis().cross(forward);
        if side.length_squared() > 1e-8 {
            side.normalize()
        } else {
            Vector3::UNIT_X
        }
    }

    /// The root motion with the keys of all layers. It starts from nothing if the clip has none.
    pub(super) fn root_with_keys(&self) -> Vec<Vector4> {
        let with_keys = |frame: usize| self.frames.root(frame) + self.root_offset(frame as f32, None);
        (0..self.frame_count()).map(with_keys).collect()
    }

    /// How far the keys of all layers but one move the root and turn it. Angles are added up, so it can be more than half a turn.
    fn root_offset(&self, frame: f32, except: Option<usize>) -> Vector4 {
        let up = self.up_axis();
        let mut all = Vector4::ZERO;
        for (index, layer) in self.layers.iter().enumerate() {
            let weight = self.layer_weight(index, KeyTrack::Root);
            if Some(index) == except || weight == 0.0 || !layer.keys.contains_key(&KeyTrack::Root) {
                continue;
            }
            let offset = layer.offset_at(KeyTrack::Root, frame, self.ease);
            all += (offset.translation * weight).extend(twist_angle(offset.rotation, up) * weight);
        }
        all
    }
}

impl EditableClip {
    /// The clip with the keys of the root motion put into it, and those of the bones as they are.
    pub fn baked_root(&self) -> Self {
        if !self.has_root_keys() {
            return self.clone();
        }
        self.edited(|clip| {
            clip.frames = clip.frames.with_root_motion(Some(clip.root_with_keys())).into();
            for layer in clip.layers.iter_mut().filter(|layer| layer.keys.contains_key(&KeyTrack::Root)) {
                Arc::make_mut(layer).keys.remove(&KeyTrack::Root);
            }
        })
    }

    /// The root motion as it plays, with the keys.
    pub fn effective_root_motion(&self) -> Option<&[Vector4]> {
        let clip = if self.has_root_keys() { self.baked() } else { self };
        clip.frames.root_motion()
    }

    /// The root motion as it plays at a time in frames, zero without any.
    pub fn root_sample_at(&self, frame: f32) -> Vector4 {
        let clip = if self.has_root_keys() { self.baked() } else { self };
        clip.frames.sample_root(frame)
    }

    /// Where the root motion has taken the character.
    pub fn root_matrix(&self, frame: f32) -> Matrix4x4 {
        if self.effective_root_motion().is_none() {
            return Matrix4x4::IDENTITY;
        }
        let sample = self.root_sample_at(frame);
        Matrix4x4::from_axis_angle(self.up_axis(), sample.w) * Matrix4x4::from_translation(sample.xyz())
    }

    /// The clip with a key that puts the root at a place in model space, turns it by an angle in radians, or both. What isn't given
    /// stays as the key had it.
    pub fn keyed_root(&self, frame: i32, position: Option<Vector3>, turn: Option<f32>) -> Self {
        let weight = self.active_weight(KeyTrack::Root);
        if weight.abs() < 1e-4 {
            return self.clone();
        }
        let own = usize::try_from(frame).ok().filter(|&frame| frame < self.frame_count());
        let own = own.map_or(Vector4::ZERO, |frame| self.frames.root(frame));
        let others = self.root_offset(frame as f32, Some(self.active_layer));
        let key = self.offset_at(KeyTrack::Root, frame as f32);
        let translation = position.map_or(key.translation, |to| (to - own.xyz() - others.xyz()) / weight);
        let turned = |to: f32| Quaternion::from_axis_angle(self.up_axis(), (to - own.w - others.w) / weight);
        let rotation = turn.map_or(key.rotation, turned).normalize();
        let offset = BoneOffset { rotation, translation };
        self.with_key(KeyTrack::Root, OffsetKey { frame, offset, ease: None })
    }

    /// Scales how far the root goes along the ground, how far up or down, and how far it turns. The poses stay, so feet slide
    /// a little.
    pub fn with_scaled_root_motion(&self, ground: f32, vertical: f32, turn: f32) -> Result<Self> {
        let motion =
            self.frames.root_motion().ok_or_else(|| Error::invalid_operation("The clip has no root motion."))?;
        let up = self.up_axis();
        let scale = |sample: &Vector4| {
            let upward = up * sample.xyz().dot(up);
            let along = sample.xyz() - upward;
            (along * ground + upward * vertical).extend(sample.w * turn)
        };
        Ok(self.with_frames(self.frames.with_root_motion(Some(motion.iter().map(scale).collect()))))
    }

    /// The bones that root motion can be taken from: those that the clip moves while it moves none of their parents, so that
    /// each is on something that stands still.
    pub fn root_motion_sources(&self, skeleton: &SkeletonData) -> Vec<usize> {
        top_bones(skeleton, &self.bone_tracks(skeleton.bones.len()))
    }

    /// Makes the way of a bone from [`root_motion_sources`](Self::root_motion_sources) the root motion of a clip without any: how far
    /// it goes along the ground, and if wanted how far up and how far it turns. The bone keeps the rest, so with the root motion all
    /// bones are where they were.
    pub fn with_root_motion_of_bone(
        &self,
        skeleton: &SkeletonData,
        bone: usize,
        vertical: bool,
        turn: bool,
    ) -> Result<Self> {
        self.needs_no_root_motion()?;
        let track = self.bone_tracks(skeleton.bones.len()).get(bone).copied().flatten();
        let track = track.filter(|_| self.root_motion_sources(skeleton).contains(&bone)).ok_or_else(|| {
            Error::invalid_operation("Root motion can only come from an animated bone whose parents aren't animated.")
        })?;

        let up = self.up_axis();
        // They stand still
        let parent = parent_pose(skeleton, &rest_pose(skeleton), bone);
        let in_model = |frame: usize| {
            let local = &self.frames.pose(frame)[track];
            let position = parent.translation + (local.translation * parent.scale).rotate(parent.rotation);
            (position, (parent.rotation * local.rotation).normalize())
        };
        let start = in_model(0);
        let mut frames = self.frames_mut();
        let mut root = Vec::with_capacity(self.frame_count());
        let mut turned = 0.0;
        for frame in 0..self.frame_count() {
            let (position, rotation) = in_model(frame);
            let moved = position - start.0;
            let moved = if vertical { moved } else { moved - up * moved.dot(up) };
            if turn {
                let twist = twist((rotation * start.1.inverse()).normalize(), up);
                turned += wrap(twist - wrap(turned));
            }
            root.push(moved.extend(turned));

            let back = Quaternion::from_axis_angle(up, turned).inverse();
            let kept = (back * rotation).normalize();
            let local = &mut frames.pose_mut(frame)[track];
            local.translation = to_parent(&parent, (position - moved).rotate(back));
            local.rotation = (parent.rotation.inverse() * kept).normalize();
        }
        frames.root_motion = Some(root);
        Ok(self.edited(|clip| {
            clip.frames = frames.into();
            clip.up = up.extend(0.0);
        }))
    }

    /// Gives a clip without root motion a path that is made up. The poses stay, so the clip has to look as if the character goes
    /// that way.
    pub fn with_root_path(&self, path: &RootPath) -> Result<Self> {
        self.needs_no_root_motion()?;
        // Characters face -Z, and have their left on +X
        let whole = Vector4::new(-path.sideways, path.upward, -path.forward, path.turn * PI / 180.0);
        let last = self.frames.last().max(1) as f32;
        let sample = |frame: usize| {
            let t = frame as f32 / last;
            whole * if path.ease == KeyEase::Smooth { smooth(t) } else { t }
        };
        let root = (0..self.frame_count()).map(sample).collect();
        Ok(self.edited(|clip| {
            clip.frames = clip.frames.with_root_motion(Some(root)).into();
            clip.up = Vector4::new(0.0, 1.0, 0.0, 0.0);
            clip.forward = Vector4::new(0.0, 0.0, 1.0, 0.0);
        }))
    }

    fn needs_no_root_motion(&self) -> Result<()> {
        match self.frames.root_motion() {
            Some(_) => Err(Error::invalid_operation("The clip already has root motion.")),
            None => Ok(()),
        }
    }
}

/// The bones with a track that have no parent with one.
pub(super) fn top_bones(skeleton: &SkeletonData, tracks: &[Option<usize>]) -> Vec<usize> {
    let is_top = |&bone: &usize| {
        let parents = std::iter::successors(parent(skeleton, bone), |&bone| parent(skeleton, bone));
        tracks[bone].is_some() && parents.take(tracks.len()).all(|parent| tracks[parent].is_none())
    };
    (0..tracks.len()).filter(is_top).collect()
}

/// The samples of a part of the clip as seen from one of them.
pub(super) fn seen_from(start: Vector4, samples: &[Vector4], up: Vector3) -> Vec<Vector4> {
    samples.iter().map(|&sample| relative(start, sample, up)).collect()
}
