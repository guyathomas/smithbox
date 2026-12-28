//! The keys that move bones: which bones and keys are worked on, the timeline that shows the keys over the frames, the curves
//! of a bone, and every change of a key (`AnimationTimelineView`, `AnimationCurveView`, `AnimationBonesView`,
//! `AnimationSelectionSets`).
//!
//! What is asked for here is about the active layer. A clip has to be decoded first, which only tasks do: the queries and lists
//! give nothing until then, and are told to ask again.

mod bones;
pub(crate) mod clipboard;
mod curves;
mod drag;
pub(crate) mod edits;
mod sets;
pub(crate) mod state;
mod timeline;

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::PI;
use std::sync::Arc;

use sb_clip::editable::{EditableClip, KeyEase, KeyTrack, OffsetKey};
use sb_contract::event::{Event, ViewChange, ViewChanged};
use sb_contract::{DocId, Part, Project, Registry, Result, TaskContext};
use sb_io::{Quaternion, Vector3};
use sb_resources::animation_data::SkeletonData;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{decoded_clip, opened, readable_clip, OpenCharacter, EDITOR};

pub use edits::KeyEdit;
pub use sets::bone_sets;

pub fn register(r: &mut Registry) {
    bones::register(r);
    clipboard::register(r);
    curves::register(r);
    edits::register(r);
    sets::register(r);
    state::register(r);
    timeline::register(r);
}

/// The number of the root motion where bones are told by their place in the skeleton.
pub const ROOT: i32 = -2;
/// The view of the events that tell of the bones and keys that are worked on. The clips have view 0.
pub const VIEW: u32 = 1;

/// A key by its track and frame. It has no other name.
type Key = (KeyTrack, i32);

/// What is worked on. All of it is about one character, and dropped with that.
#[derive(Debug, Default)]
pub struct Keying {
    doc: Option<DocId>,
    /// Those that are keyed together, or only [`ROOT`]. The last one is the main one, whose keys are shown.
    bones: Vec<i32>,
    /// Not to be seen in the viewport.
    hidden: BTreeSet<i32>,
    /// Folded in the tree.
    closed: BTreeSet<i32>,
    /// The clip that `keys` is about.
    clip: Option<u32>,
    /// Those that are selected in the timeline. After an undo some may not be there.
    keys: BTreeSet<Key>,
}

impl Part for Keying {}

impl Keying {
    /// `None` when nothing was worked on yet.
    fn of<'a>(project: &'a Project, open: &OpenCharacter) -> Option<&'a Self> {
        project.parts.get::<Self>().ok().filter(|keying| keying.doc == Some(open.doc))
    }

    fn of_mut(project: &mut Project) -> Result<&mut Self> {
        let doc = opened(project)?.doc;
        let keying = project.parts.get_or_default::<Self>();
        if keying.doc != Some(doc) {
            *keying = Self { doc: Some(doc), ..Self::default() };
        }
        Ok(keying)
    }
}

/// The same selection from a projected joint as from the bone tree.
pub(crate) fn select_bone(p: &mut Project, bone: i32, add: bool) -> Result<()> {
    bones::select(p, bone, add)
}

/// The bones that are worked on, the main one first.
pub fn selected_bones(project: &Project) -> Vec<i32> {
    let keying = opened(project).ok().and_then(|open| Keying::of(project, open));
    let Some((main, others)) = keying.and_then(|keying| keying.bones.split_last()) else { return Vec::new() };
    std::iter::once(main).chain(others).copied().collect()
}

/// The bones that the viewport doesn't show.
pub fn hidden_bones(project: &Project) -> Vec<i32> {
    let keying = opened(project).ok().and_then(|open| Keying::of(project, open));
    keying.map(|keying| keying.hidden.iter().copied().collect()).unwrap_or_default()
}

pub(crate) fn emit(project: &Project, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view: VIEW, change }));
}

/// The clip, decoded if it wasn't yet. For a task.
pub(crate) fn load(cx: &TaskContext, clip: u32) -> Result<Arc<EditableClip>> {
    let was_decoded = cx.read(|project| Ok(decoded_clip(opened(project)?, clip)?.is_some()))?;
    let loaded = readable_clip(cx, clip)?;
    if !was_decoded {
        cx.read(|project| {
            emit(project, ViewChange::Active);
            Ok(())
        })?;
    }
    Ok(loaded)
}

/// How the offset goes from the key before into a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "KeyEase")]
pub enum Ease {
    Linear,
    Smooth,
    /// The offset of the key before stays until the frame of this one.
    Hold,
}

impl From<KeyEase> for Ease {
    fn from(ease: KeyEase) -> Self {
        match ease {
            KeyEase::Linear => Self::Linear,
            KeyEase::Smooth => Self::Smooth,
            KeyEase::Hold => Self::Hold,
        }
    }
}

impl From<Ease> for KeyEase {
    fn from(ease: Ease) -> Self {
        match ease {
            Ease::Linear => Self::Linear,
            Ease::Smooth => Self::Smooth,
            Ease::Hold => Self::Hold,
        }
    }
}

/// `None` is the one of the clip.
fn ease_text(words: &Localization, clip: &EditableClip, ease: Option<KeyEase>) -> String {
    let name = |ease| words.get(&format!("ANIM_Bones_Ease_{ease:?}")).to_owned();
    match ease {
        Some(ease) => name(ease),
        None => words.format("ANIM_Bones_Ease_Default", &[&name(clip.ease)]),
    }
}

/// A clip with the skeleton that it moves.
pub(crate) struct Tracks<'a> {
    pub clip: &'a EditableClip,
    pub skeleton: &'a SkeletonData,
    pub words: &'a Localization,
    by_bone: Vec<Option<usize>>,
}

impl<'a> Tracks<'a> {
    pub fn new(open: &'a OpenCharacter, clip: &'a EditableClip) -> Self {
        let skeleton: &SkeletonData = open.character.skeleton();
        let by_bone = clip.bone_tracks(skeleton.bones.len());
        Self { clip, skeleton, words: &open.character.format.words, by_bone }
    }

    /// `None` for a bone that the clip doesn't move, which can't have keys.
    pub fn of(&self, bone: i32) -> Option<KeyTrack> {
        if bone == ROOT {
            return Some(KeyTrack::Root);
        }
        self.by_bone.get(usize::try_from(bone).ok()?).copied().flatten().map(KeyTrack::Bone)
    }

    /// -1 for a track of no bone.
    fn bone(&self, track: KeyTrack) -> i32 {
        match track {
            KeyTrack::Root => ROOT,
            KeyTrack::Bone(track) => self.clip.bone_of(track).map_or(-1, |bone| bone as i32),
        }
    }

    pub fn name(&self, track: KeyTrack) -> String {
        match track {
            KeyTrack::Root => self.words.get("ANIM_Bones_Root").to_owned(),
            KeyTrack::Bone(index) => self.bone_name(index),
        }
    }

    pub fn bone_name(&self, track: usize) -> String {
        let bone = self.clip.bone_of(track).and_then(|bone| self.skeleton.bones.get(bone));
        bone.map_or_else(|| format!("#{track}"), |bone| bone.name.to_string())
    }

    /// Those that a change of the selected bones is for, the main one first. Empty when that can't have keys.
    pub fn selected(&self, project: &Project) -> Vec<KeyTrack> {
        let bones = selected_bones(project);
        let Some(main) = bones.first().and_then(|bone| self.of(*bone)) else { return Vec::new() };
        let mut tracks = vec![main];
        for track in bones[1..].iter().filter_map(|bone| self.of(*bone)) {
            if !tracks.contains(&track) {
                tracks.push(track);
            }
        }
        tracks
    }

    /// The bone's name, or "bone and N more".
    fn names(&self, tracks: &[KeyTrack]) -> String {
        let name = tracks.first().map(|track| self.name(*track)).unwrap_or_default();
        if tracks.len() < 2 {
            return name;
        }
        self.words.format("ANIM_Bones_Several", &[&name, &(tracks.len() - 1)])
    }

    /// The keys that are selected and there, by track.
    fn selected_keys(&self, project: &Project, open: &OpenCharacter, clip: u32) -> BTreeSet<Key> {
        let keying = Keying::of(project, open).filter(|keying| keying.clip == Some(clip));
        let is_there = |key: &&Key| key_at(self.clip, key.0, key.1).is_some();
        keying.map(|keying| keying.keys.iter().filter(is_there).copied().collect()).unwrap_or_default()
    }
}

/// The first bone with each name.
pub(crate) fn bones_by_name(skeleton: &SkeletonData) -> HashMap<&str, i32> {
    let mut bones = HashMap::new();
    for (index, bone) in skeleton.bones.iter().enumerate() {
        bones.entry(&*bone.name).or_insert(index as i32);
    }
    bones
}

/// The key of the active layer at a frame.
fn key_at(clip: &EditableClip, track: KeyTrack, frame: i32) -> Option<&OffsetKey> {
    clip.active().keys.get(&track)?.iter().find(|key| key.frame == frame)
}

pub(crate) fn last_frame(clip: &EditableClip) -> i32 {
    clip.frame_count().saturating_sub(1) as i32
}

/// Turned about X, then Y, then Z, in degrees.
fn from_degrees([x, y, z]: [f32; 3]) -> Quaternion {
    let turn = |axis, angle: f32| Quaternion::from_axis_angle(axis, angle * (PI / 180.0));
    (turn(Vector3::UNIT_Z, z) * turn(Vector3::UNIT_Y, y) * turn(Vector3::UNIT_X, x)).normalize()
}

/// The angles of [`from_degrees`].
fn to_degrees(rotation: Quaternion) -> [f32; 3] {
    let Quaternion { x, y, z, w } = rotation.normalize();
    let about_x = (2.0 * (w * x + y * z)).atan2(1.0 - 2.0 * (x * x + y * y));
    let about_y = (2.0 * (w * y - x * z)).clamp(-1.0, 1.0).asin();
    let about_z = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z));
    [about_x, about_y, about_z].map(|angle| angle * (180.0 / PI))
}

#[cfg(test)]
mod tests {
    use super::{from_degrees, to_degrees};

    #[test]
    fn angles_come_back_from_a_rotation() {
        for angles in [[0.0; 3], [10.0, -20.0, 30.0], [-170.0, 60.0, 95.0], [0.0, 89.0, 0.0]] {
            let back = to_degrees(from_degrees(angles));
            assert!(angles.iter().zip(back).all(|(a, b)| (a - b).abs() < 0.01), "{angles:?} became {back:?}");
        }
    }
}
