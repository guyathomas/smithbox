//! The keys of a clip. Tracks are named after their bones, so that the keys still fit if a clip gets its tracks in another order.

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_clip::editable::{BoneOffset, ClipData, EditableClip, KeyEase, KeyTrack, OffsetKey, OffsetLayer, TrackKeys};
use sb_contract::Result;
use sb_io::{Quaternion, Vector3};
use sb_resources::animation_data::SkeletonData;
use sb_settings::settings::json;
use serde::{Deserialize, Serialize};

/// Stands for the root motion among the names of bones.
const ROOT: &str = "(root motion)";
const ROOT_TRACK: i64 = -1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct KeysFile {
    version: i32,
    clip: String,
    frame_count: i32,
    ease: String,
    /// Before layers, in version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    tracks: Option<Vec<Track>>,
    active_layer: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    layers: Option<Vec<Layer>>,
}

impl Default for KeysFile {
    fn default() -> Self {
        let (clip, ease) = (String::new(), String::new());
        Self { version: 1, clip, frame_count: 0, ease, tracks: None, active_layer: 0, layers: None }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Layer {
    name: Option<String>,
    weight: f32,
    mute: bool,
    solo: bool,
    /// The names of the bones that it acts on, or left out for all.
    #[serde(skip_serializing_if = "Option::is_none")]
    mask: Option<Vec<String>>,
    tracks: Vec<Track>,
}

impl Default for Layer {
    fn default() -> Self {
        Self { name: None, weight: 1.0, mute: false, solo: false, mask: None, tracks: Vec::new() }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Track {
    track: i64,
    bone: String,
    keys: Vec<Key>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Key {
    frame: i32,
    rotation: Option<Vec<f32>>,
    translation: Option<Vec<f32>>,
    /// Left out when the key has the ease of the clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    ease: Option<String>,
}

/// Puts the keys of a file on a clip. Those on bones that it has no track for are left out, and `missing` gets their names.
pub fn read_keys(
    clip: &EditableClip,
    text: &str,
    skeleton: &SkeletonData,
    mut missing: impl FnMut(&str),
) -> Result<EditableClip> {
    let Some(file) = json::from_str::<Option<KeysFile>>(text)? else { return Ok(clip.clone()) };
    let tracks = Tracks::of(clip, skeleton);
    let mut read = |list: Vec<Track>| {
        let mut keys = TrackKeys::new();
        for Track { track, bone, keys: list } in list {
            let Some(track) = tracks.find(Some(track), &bone) else {
                missing(&bone);
                continue;
            };
            // Of several at a frame the last one counts
            let by_frame: BTreeMap<_, _> = list.iter().map(|key| (key.frame, key.read())).collect();
            if !by_frame.is_empty() {
                keys.insert(track, by_frame.into_values().collect());
            }
        }
        keys
    };
    let layers: Vec<_> = match file.layers.filter(|layers| !layers.is_empty()) {
        Some(layers) => layers
            .into_iter()
            .map(|layer| OffsetLayer {
                name: layer.name.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| "Layer".to_owned()),
                weight: layer.weight,
                mute: layer.mute,
                solo: layer.solo,
                mask: layer.mask.map(|bones| bones.iter().filter_map(|bone| tracks.find(None, bone)).collect()),
                keys: read(layer.tracks),
            })
            .collect(),
        None => vec![OffsetLayer { keys: read(file.tracks.unwrap_or_default()), ..OffsetLayer::default() }],
    };
    Ok(clip.edited(|clip| {
        clip.ease = ease_of(&file.ease).unwrap_or_default();
        clip.active_layer = file.active_layer.clamp(0, layers.len() as i64 - 1) as usize;
        clip.layers = layers.into_iter().map(Arc::new).collect();
    }))
}

pub fn write_keys(name: &str, clip: &EditableClip, skeleton: &SkeletonData) -> Result<String> {
    let name_of = |track: &KeyTrack| match *track {
        KeyTrack::Root => ROOT.to_owned(),
        KeyTrack::Bone(track) => {
            let bone = clip.bone_of(track).and_then(|bone| skeleton.bones.get(bone));
            bone.map(|bone| bone.name.clone()).unwrap_or_default()
        }
    };
    let layer = |layer: &Arc<OffsetLayer>| Layer {
        name: Some(layer.name.clone()),
        weight: layer.weight,
        mute: layer.mute,
        solo: layer.solo,
        mask: layer.mask.as_ref().map(|mask| mask.iter().map(name_of).collect()),
        tracks: layer
            .keys
            .iter()
            .map(|(track, keys)| Track {
                track: match track {
                    KeyTrack::Root => ROOT_TRACK,
                    KeyTrack::Bone(track) => *track as i64,
                },
                bone: name_of(track),
                keys: keys.iter().map(Key::of).collect(),
            })
            .collect(),
    };
    let file = KeysFile {
        version: 2,
        clip: name.to_owned(),
        frame_count: clip.frame_count() as i32,
        ease: ease_name(clip.ease).to_owned(),
        tracks: None,
        active_layer: clip.active_layer as i64,
        layers: Some(clip.layers.iter().map(layer).collect()),
    };
    json::to_string(&file, json::Encoder::Default)
}

impl Key {
    fn of(key: &OffsetKey) -> Self {
        let BoneOffset { rotation: r, translation: t } = key.offset;
        Self {
            frame: key.frame,
            rotation: Some(vec![r.x, r.y, r.z, r.w]),
            translation: Some(vec![t.x, t.y, t.z]),
            ease: key.ease.map(|ease| ease_name(ease).to_owned()),
        }
    }

    fn read(&self) -> OffsetKey {
        let rotation = match self.rotation.as_deref() {
            Some([x, y, z, w, ..]) => Quaternion { x: *x, y: *y, z: *z, w: *w }.normalize(),
            _ => Quaternion::IDENTITY,
        };
        let translation = match self.translation.as_deref() {
            Some([x, y, z, ..]) => Vector3 { x: *x, y: *y, z: *z },
            _ => Vector3::ZERO,
        };
        let offset = BoneOffset { rotation, translation };
        OffsetKey { frame: self.frame, offset, ease: self.ease.as_deref().and_then(ease_of) }
    }
}

fn ease_name(ease: KeyEase) -> &'static str {
    match ease {
        KeyEase::Linear => "Linear",
        KeyEase::Smooth => "Smooth",
        KeyEase::Hold => "Hold",
    }
}

fn ease_of(name: &str) -> Option<KeyEase> {
    [KeyEase::Linear, KeyEase::Smooth, KeyEase::Hold].into_iter().find(|ease| ease_name(*ease) == name)
}

/// The tracks of a clip by the names of their bones.
struct Tracks<'a> {
    of_bones: Vec<Option<usize>>,
    count: usize,
    skeleton: &'a SkeletonData,
}

impl<'a> Tracks<'a> {
    fn of(clip: &ClipData, skeleton: &'a SkeletonData) -> Self {
        Self { of_bones: clip.bone_tracks(skeleton.bones.len()), count: clip.track_count(), skeleton }
    }

    /// The track of a bone, or else the one that the keys were saved on.
    fn find(&self, saved: Option<i64>, bone: &str) -> Option<KeyTrack> {
        if saved == Some(ROOT_TRACK) || bone == ROOT {
            return Some(KeyTrack::Root);
        }
        let named = self.skeleton.bones.iter().position(|other| other.name == bone);
        let saved = || usize::try_from(saved?).ok().filter(|track| *track < self.count);
        named.and_then(|bone| self.of_bones[bone]).or_else(saved).map(KeyTrack::Bone)
    }
}
