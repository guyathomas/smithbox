//! Clips as they are edited: a pose for each frame, with layers of keys on top.
//!
//! The games' clips have no keys that somebody set, as their splines are fitted, so a clip is edited as frames. Between
//! them it is blended, which is what [`replace_clip`](sb_anim::replace_clip) fits its splines to.
//!
//! An [`EditableClip`] never changes. Every edit gives a new one that shares with the old one what is still the same, so undo only
//! has to keep both.
//!
//! Annotations aren't held, and saving keeps those of the file. No clip of a character in the games has any, so there are none
//! whose times could become wrong.

mod constraints;
mod edits;
mod file;
mod limb_ik;
mod operations;
mod pose;
mod retarget;
mod root;
mod time_map;
mod timing;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

use sb_anim::QsTransform;
use sb_fbx::interchange::InterchangeHandedness;
use sb_io::{Error, Quaternion, Result, Vector3, Vector4};
use sb_resources::animation_data::BlendMode;

pub use constraints::{aim, aim_axis, child_of, Constrained, Span};
pub use limb_ik::{turn_between, IkChain, LimbRotations};
pub use operations::{mirror_bone_name, RootPath, Smoothed};
pub use pose::model_space;
pub use retarget::{
    auto_map, auto_scale, master_bones, name_key, retarget, untracked_matches, RetargetMap, RetargetMatch,
    RetargetSettings,
};
pub use root::twist_angle;
pub use time_map::TimeMap;
pub use timing::Retimed;

/// The poses, floats and root motion of a clip, frame by frame. There is at least one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipFrames {
    count: usize,
    tracks: usize,
    float_tracks: usize,
    transforms: Vec<QsTransform>,
    floats: Vec<f32>,
    root_motion: Option<Vec<Vector4>>,
}

impl ClipFrames {
    /// `transforms` has all tracks of the first frame, then all of the second, and so has `floats`. A sample of the root motion says
    /// where the root is in model space and, in W, how far it has turned in radians, adding up. Fails unless each has as many
    /// values as the frames need.
    pub fn new(
        count: usize,
        [tracks, float_tracks]: [usize; 2],
        transforms: Vec<QsTransform>,
        floats: Vec<f32>,
        root_motion: Option<Vec<Vector4>>,
    ) -> Result<Self> {
        let is_whole = |tracks: usize, len: usize| count.checked_mul(tracks) == Some(len);
        if count == 0
            || !is_whole(tracks, transforms.len())
            || !is_whole(float_tracks, floats.len())
            || root_motion.as_ref().is_some_and(|motion| motion.len() != count)
        {
            return Err(Error::invalid_data(format!("The clip doesn't have {count} whole frames.")));
        }
        Ok(Self { count, tracks, float_tracks, transforms, floats, root_motion })
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn track_count(&self) -> usize {
        self.tracks
    }

    pub fn float_track_count(&self) -> usize {
        self.float_tracks
    }

    /// The transform of each track in a frame, relative to the parent of its bone.
    pub fn pose(&self, frame: usize) -> &[QsTransform] {
        &self.transforms[frame * self.tracks..][..self.tracks]
    }

    /// The value of each float track in a frame.
    pub fn floats(&self, frame: usize) -> &[f32] {
        &self.floats[frame * self.float_tracks..][..self.float_tracks]
    }

    /// `None` when the clip doesn't move the character.
    pub fn root_motion(&self) -> Option<&[Vector4]> {
        self.root_motion.as_deref()
    }

    /// The root motion at a frame, zero without any.
    fn root(&self, frame: usize) -> Vector4 {
        self.root_motion.as_ref().map_or(Vector4::ZERO, |motion| motion[frame])
    }

    fn last(&self) -> usize {
        self.count - 1
    }

    fn pose_mut(&mut self, frame: usize) -> &mut [QsTransform] {
        &mut self.transforms[frame * self.tracks..][..self.tracks]
    }

    /// The same poses with another root motion.
    fn with_root_motion(&self, root_motion: Option<Vec<Vector4>>) -> Self {
        Self { root_motion, ..self.clone() }
    }

    /// The transform of a track at a time in frames, blended between whole ones.
    pub fn sample(&self, track: usize, frame: f32) -> QsTransform {
        let (first, second, weight) = self.around(frame);
        let own = self.pose(first)[track];
        if weight <= 0.0 || first == second {
            return own;
        }
        blend(&own, &self.pose(second)[track], weight)
    }

    pub fn sample_float(&self, track: usize, frame: f32) -> f32 {
        let (first, second, weight) = self.around(frame);
        let own = self.floats(first)[track];
        own + (self.floats(second)[track] - own) * weight
    }

    /// The root motion at a time in frames, zero without any.
    pub fn sample_root(&self, frame: f32) -> Vector4 {
        let (first, second, weight) = self.around(frame);
        self.root(first).lerp(self.root(second), weight)
    }

    /// The frames on either side of a time, and how far it is from the first to the second.
    fn around(&self, frame: f32) -> (usize, usize, f32) {
        let frame = frame.clamp(0.0, self.last() as f32);
        let first = frame as usize;
        (first, (first + 1).min(self.last()), frame - first as f32)
    }
}

/// What the keys of a layer move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyTrack {
    /// The root motion. A key moves the root in model space and turns it about [`EditableClip::up_axis`].
    Root,
    /// A transform track of the clip.
    Bone(usize),
}

/// How an offset goes from one key to the next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum KeyEase {
    /// At an even rate.
    Linear,
    /// Starting and ending gently.
    #[default]
    Smooth,
    /// Stays at the key before until the frame of the next one.
    Hold,
}

/// What is put on top of a bone's transform, in the space of its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneOffset {
    pub rotation: Quaternion,
    pub translation: Vector3,
}

impl BoneOffset {
    pub const IDENTITY: Self = Self { rotation: Quaternion::IDENTITY, translation: Vector3::ZERO };

    /// Whether it does as good as nothing.
    pub fn is_identity(&self) -> bool {
        self.translation == Vector3::ZERO && (self.rotation.dot(Quaternion::IDENTITY).abs() - 1.0).abs() < 1e-7
    }

    /// The part of an offset that a weight takes. More than 1 goes beyond it.
    pub fn scaled(&self, weight: f32) -> Self {
        if weight == 1.0 {
            return *self;
        }
        let rotation = if self.rotation.w < 0.0 { -self.rotation } else { self.rotation };
        Self {
            rotation: Quaternion::IDENTITY.slerp(rotation, weight).normalize(),
            translation: self.translation * weight,
        }
    }

    /// Turns a transform in the space of its parent, then moves it.
    pub fn apply(&self, local: &QsTransform) -> QsTransform {
        QsTransform {
            translation: local.translation + self.translation,
            rotation: (self.rotation * local.rotation).normalize(),
            scale: local.scale,
        }
    }
}

/// An offset at a whole frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OffsetKey {
    pub frame: i32,
    pub offset: BoneOffset,
    /// How the offset goes from the key before into this one. `None` for the ease of the clip.
    pub ease: Option<KeyEase>,
}

/// The keys of each track, sorted by frame.
pub type TrackKeys = BTreeMap<KeyTrack, Vec<OffsetKey>>;

/// A layer of keys on a clip. The layers go on the frames in their order, each on the pose that the ones before it give.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetLayer {
    pub name: String,
    /// How much of the offsets is used: 0 for nothing, 1 for all.
    pub weight: f32,
    pub mute: bool,
    /// If any layer is solo, only those that are do something.
    pub solo: bool,
    /// The tracks that the layer acts on, `None` for all. It can have keys on others, which do nothing.
    pub mask: Option<BTreeSet<KeyTrack>>,
    pub keys: TrackKeys,
}

impl Default for OffsetLayer {
    fn default() -> Self {
        Self::new("Base")
    }
}

impl OffsetLayer {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), weight: 1.0, mute: false, solo: false, mask: None, keys: TrackKeys::new() }
    }

    pub fn key_count(&self) -> usize {
        self.keys.values().map(Vec::len).sum()
    }

    /// The offset of a track at a time in frames, without the weight: between the keys around it, that of the first key before
    /// it and that of the last one after it.
    pub fn offset_at(&self, track: KeyTrack, frame: f32, ease: KeyEase) -> BoneOffset {
        let Some(([first, ..], [.., last])) = self.keys.get(&track).map(|keys| (&keys[..], &keys[..])) else {
            return BoneOffset::IDENTITY;
        };
        if frame <= first.frame as f32 {
            return first.offset;
        }
        if frame >= last.frame as f32 {
            return last.offset;
        }
        let keys = &self.keys[&track];
        // Not the first, which is before the frame
        let next = keys.iter().position(|key| key.frame as f32 >= frame).unwrap_or(keys.len() - 1).max(1);
        let (from, to) = (&keys[next - 1], &keys[next]);
        let mut weight = (frame - from.frame as f32) / to.frame.wrapping_sub(from.frame) as f32;
        match to.ease.unwrap_or(ease) {
            KeyEase::Hold => return from.offset,
            KeyEase::Smooth => weight = smooth(weight),
            KeyEase::Linear => {}
        }
        BoneOffset {
            rotation: slerp(from.offset.rotation, to.offset.rotation, weight),
            translation: from.offset.translation.lerp(to.offset.translation, weight),
        }
    }
}

/// Where a clip's root motion comes from when a file is imported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ImportRootMotion {
    /// A node of the file: [`ClipImportSource::root_node`].
    #[default]
    FromNode,
    /// What a bone travels along the ground and turns: [`ClipImportSource::root_bone`].
    FromBone,
    /// The clip keeps its own.
    Keep,
    None,
}

/// What bones do that a file doesn't move.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ImportMissingBones {
    /// What they did in the clip.
    #[default]
    KeepClip,
    /// They stay in the reference pose.
    RestPose,
}

/// The file that a clip was imported from and how, so that it can be imported again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipImportSource {
    pub path: String,
    pub take: String,
    pub handedness: InterchangeHandedness,
    pub root_motion: ImportRootMotion,
    pub missing_bones: ImportMissingBones,
    /// The file has another skeleton, whose bones are [mapped](RetargetMap) to those of the character.
    pub retarget: bool,
    /// `None` for the node that Smithbox exports, `RootMotion`.
    pub root_node: Option<String>,
    pub root_bone: Option<String>,
}

/// What an [`EditableClip`] is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipData {
    pub frames: Arc<ClipFrames>,
    /// In seconds.
    pub frame_duration: f32,
    pub blend_mode: BlendMode,
    /// The axes of the root motion.
    pub up: Vector4,
    pub forward: Vector4,
    pub imported_from: Option<Arc<ClipImportSource>>,
    /// The bone that each track moves, -1 for none. Empty when the tracks are in the order of the bones.
    pub track_to_bone: Arc<[i16]>,
    /// The float slot of each float track, in the same way.
    pub float_track_to_slot: Arc<[i16]>,
    /// The first one is nearest to the frames.
    pub layers: Vec<Arc<OffsetLayer>>,
    /// The layer that keys are set on.
    pub active_layer: usize,
    /// For keys without one of their own.
    pub ease: KeyEase,
}

impl ClipData {
    /// Tracks in the order of the bones at 30 frames a second, without keys.
    pub fn new(frames: ClipFrames) -> Self {
        Self {
            frames: Arc::new(frames),
            frame_duration: 1.0 / 30.0,
            blend_mode: BlendMode::Normal,
            up: Vector4::new(0.0, 1.0, 0.0, 0.0),
            forward: Vector4::new(0.0, 0.0, 1.0, 0.0),
            imported_from: None,
            track_to_bone: Arc::default(),
            float_track_to_slot: Arc::default(),
            layers: vec![Arc::default()],
            active_layer: 0,
            ease: KeyEase::default(),
        }
    }

    pub fn active(&self) -> &OffsetLayer {
        &self.layers[self.active_layer]
    }

    /// The active layer, to change it.
    pub fn active_mut(&mut self) -> &mut OffsetLayer {
        Arc::make_mut(&mut self.layers[self.active_layer])
    }

    pub fn frame_count(&self) -> usize {
        self.frames.count
    }

    pub fn track_count(&self) -> usize {
        self.frames.tracks
    }

    /// In seconds.
    pub fn duration(&self) -> f32 {
        self.frames.last() as f32 * self.frame_duration
    }

    /// The bone that a track moves.
    pub fn bone_of(&self, track: usize) -> Option<usize> {
        if self.track_to_bone.is_empty() {
            return Some(track);
        }
        usize::try_from(*self.track_to_bone.get(track)?).ok()
    }

    /// The track that moves each of `count` bones. Of several the last one counts.
    pub fn bone_tracks(&self, count: usize) -> Vec<Option<usize>> {
        let mut tracks = vec![None; count];
        for track in 0..self.track_count() {
            if let Some(entry) = self.bone_of(track).and_then(|bone| tracks.get_mut(bone)) {
                *entry = Some(track);
            }
        }
        tracks
    }

    /// Whether any layer has keys.
    pub fn has_offsets(&self) -> bool {
        self.layers.iter().any(|layer| !layer.keys.is_empty())
    }

    /// Whether any layer has keys on the root motion.
    pub fn has_root_keys(&self) -> bool {
        self.layers.iter().any(|layer| layer.keys.contains_key(&KeyTrack::Root))
    }

    /// Of all layers.
    pub fn key_count(&self) -> usize {
        self.layers.iter().map(|layer| layer.key_count()).sum()
    }

    /// The first layer with a name, in any case.
    pub fn layer_named(&self, name: &str) -> Option<usize> {
        let name = sb_io::encoding::to_lower_invariant(name);
        self.layers.iter().position(|layer| sb_io::encoding::to_lower_invariant(&layer.name) == name)
    }

    /// How much a layer acts on a track: 0 if it is muted, another one is solo, or its mask leaves the track out.
    pub fn layer_weight(&self, layer: usize, track: KeyTrack) -> f32 {
        let own = &self.layers[layer];
        let is_off = own.mute
            || (!own.solo && self.layers.iter().any(|layer| layer.solo))
            || own.mask.as_ref().is_some_and(|mask| !mask.contains(&track));
        if is_off {
            0.0
        } else {
            own.weight
        }
    }

    /// How much the active layer acts on a track. At 0 its keys there do nothing.
    pub fn active_weight(&self, track: KeyTrack) -> f32 {
        self.layer_weight(self.active_layer, track)
    }

    /// The offset of the active layer, without its weight, as its keys say.
    pub fn offset_at(&self, track: KeyTrack, frame: f32) -> BoneOffset {
        self.active().offset_at(track, frame, self.ease)
    }

    /// The offsets of some layers with their weights as a single one. The rotation of a later layer is outside.
    pub fn composite_offset(
        &self,
        track: KeyTrack,
        frame: f32,
        layers: impl std::ops::RangeBounds<usize>,
    ) -> BoneOffset {
        let mut all = BoneOffset::IDENTITY;
        for (index, layer) in self.layers.iter().enumerate().filter(|(index, _)| layers.contains(index)) {
            let weight = self.layer_weight(index, track);
            if weight == 0.0 || !layer.keys.contains_key(&track) {
                continue;
            }
            let offset = layer.offset_at(track, frame, self.ease).scaled(weight);
            all.rotation = (offset.rotation * all.rotation).normalize();
            all.translation += offset.translation;
        }
        all
    }
}

/// A clip that is being edited. See [the module](self).
#[derive(Debug, Clone)]
pub struct EditableClip {
    data: ClipData,
    /// Made when it is first needed.
    baked: OnceLock<Arc<EditableClip>>,
}

impl PartialEq for EditableClip {
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data
    }
}

impl Deref for EditableClip {
    type Target = ClipData;

    fn deref(&self) -> &ClipData {
        &self.data
    }
}

impl From<ClipData> for EditableClip {
    /// Without a layer it gets an empty one, and lists of keys are sorted and never empty.
    fn from(mut data: ClipData) -> Self {
        if data.layers.is_empty() {
            data.layers.push(Arc::default());
        }
        data.active_layer = data.active_layer.min(data.layers.len() - 1);
        for layer in &mut data.layers {
            let is_fine = |keys: &Vec<OffsetKey>| !keys.is_empty() && keys.is_sorted_by_key(|key| key.frame);
            if !layer.keys.values().all(is_fine) {
                let layer = Arc::make_mut(layer);
                layer.keys.retain(|_, keys| !keys.is_empty());
                layer.keys.values_mut().for_each(|keys| keys.sort_by_key(|key| key.frame));
            }
        }
        Self { data, baked: OnceLock::new() }
    }
}

impl EditableClip {
    /// The clip with something changed.
    pub fn edited(&self, change: impl FnOnce(&mut ClipData)) -> Self {
        let mut data = self.data.clone();
        change(&mut data);
        data.into()
    }

    /// The clip with other frames, and all else as it was.
    pub fn with_frames(&self, frames: ClipFrames) -> Self {
        self.edited(|clip| clip.frames = Arc::new(frames))
    }

    /// The clip with all its keys put into the frames, as it plays and is saved. It is kept, so asking again costs nothing.
    pub fn baked(&self) -> &Self {
        if !self.has_offsets() {
            return self;
        }
        self.baked.get_or_init(|| {
            let mut frames = ClipFrames::clone(&self.frames);
            let tracks: BTreeSet<_> = self.layers.iter().flat_map(|layer| layer.keys.keys().copied()).collect();
            for key_track in tracks {
                let KeyTrack::Bone(track) = key_track else {
                    frames.root_motion = Some(self.root_with_keys());
                    continue;
                };
                // Keys that were read can be on tracks the clip doesn't have
                if track >= self.track_count() {
                    continue;
                }
                for frame in 0..self.frame_count() {
                    let offset = self.composite_offset(key_track, frame as f32, ..);
                    let local = &mut frames.pose_mut(frame)[track];
                    *local = offset.apply(local);
                }
            }
            Arc::new(self.edited(|clip| {
                clip.frames = Arc::new(frames);
                clip.layers = vec![Arc::new(OffsetLayer::new(clip.layers[0].name.clone()))];
                clip.active_layer = 0;
            }))
        })
    }

    /// Frames without the keys in them, for operations that work on the frames and leave the keys on top.
    fn frames_mut(&self) -> ClipFrames {
        ClipFrames::clone(&self.frames)
    }
}

/// From `a` at 0 to `b` at 1, with the rotation going the short way.
pub fn blend(a: &QsTransform, b: &QsTransform, weight: f32) -> QsTransform {
    QsTransform {
        translation: a.translation.lerp(b.translation, weight),
        rotation: slerp(a.rotation, b.rotation, weight),
        scale: a.scale.lerp(b.scale, weight),
    }
}

/// The short way.
fn slerp(a: Quaternion, b: Quaternion, weight: f32) -> Quaternion {
    let b = if a.dot(b) < 0.0 { -b } else { b };
    a.slerp(b, weight).normalize()
}

/// Starts and ends gently.
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// How much a change does at a frame in or beside a range: it comes in over the frames before it and goes over those after.
fn blend_weight(frame: usize, first: usize, last: usize, blend: usize) -> f32 {
    let steps = blend.saturating_add(1) as f32;
    let step = |distance: usize| smooth(((blend + 1 - distance) as f32 / steps).clamp(0.0, 1.0));
    if frame < first {
        step(first - frame)
    } else if frame > last {
        step(frame - last)
    } else {
        1.0
    }
}

/// `a` as it is where `b` is nothing.
fn divide(a: Vector3, b: Vector3) -> Vector3 {
    let divide = |a: f32, b: f32| if b.abs() > 1e-8 { a / b } else { a };
    Vector3::new(divide(a.x, b.x), divide(a.y, b.y), divide(a.z, b.z))
}
