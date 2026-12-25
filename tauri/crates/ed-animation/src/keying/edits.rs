//! Every change of the keys, each a step.

use std::collections::BTreeSet;
use std::sync::Arc;

use sb_clip::editable::{mirror_bone_name, BoneOffset, EditableClip, IkChain, KeyTrack, OffsetKey};
use sb_contract::event::ViewChange;
use sb_contract::timeline::Drag;
use sb_contract::{AppError, Project, Registry, Result};
use sb_edit::Edit;
use sb_io::Vector3;
use sb_resources::animation_data::SkeletonData;
use serde::Deserialize;
use ts_rs::TS;

use super::clipboard::{paste, paste_offsets, Clipboard};
use super::curves::{curve_key, CurvePoint};
use super::{
    bones_by_name, drag, ease_text, emit, from_degrees, last_frame, selected_bones, Ease, Key, Keying, Tracks,
};
use crate::bank::{edit_clip, editable_clip, live_clip, opened};
use crate::page::rounded;

pub(super) fn register(r: &mut Registry) {
    r.edit("animation/keys/edit", |project, args: EditKeys| edit(project, args.clip, args.edit));
    r.edit("animation/keys/live", |project, args: EditKeys| {
        let now = current(project, args.clip)?;
        if let Some(step) = step(project, args.clip, &now, args.edit)? {
            live_clip(project, args.clip, step.clip)?;
        }
        Ok(())
    });
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditAnimationKeys")]
struct EditKeys {
    clip: u32,
    edit: KeyEdit,
}

/// A change of the active layer's keys. Where it doesn't say which, it is for the bones that are worked on, or only the main one of
/// them when it is about one key.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum KeyEdit {
    /// A key at a frame, with the same turn and move for each of the bones.
    Set {
        frame: i32,
        /// In degrees about X, then Y, then Z of the parent. The root motion turns by the second one about the axis that points up.
        turn: [f32; 3],
        r#move: [f32; 3],
    },
    /// A key that changes nothing, where an offset is to begin or end.
    Zero {
        frame: i32,
    },
    /// Takes all keys of the bones away.
    Clear,
    /// A key on the way from the one before to the one after: 0 is there, 100 here.
    Tween {
        frame: i32,
        percent: f32,
    },
    /// Of the keys that have none of their own.
    DefaultEase {
        ease: Ease,
    },
    /// Null for the default.
    KeyEase {
        frame: i32,
        ease: Option<Ease>,
    },
    DeleteKey {
        frame: i32,
    },
    /// Puts the keys of each bone on the one of the other side.
    Mirror,
    PasteOffsets {
        frame: i32,
    },
    /// Holds the end of the limb still in the world.
    Plant {
        ranges: Vec<[usize; 2]>,
        blend: usize,
        keep_turn: bool,
    },
    /// Of the keys that are selected in the timeline, as the others below.
    Drag {
        drag: Drag,
    },
    DeleteSelected,
    EaseSelected {
        ease: Option<Ease>,
    },
    /// The copied keys, from a frame on.
    Paste {
        frame: i32,
    },
    /// Changes one number of a key so that a curve goes through a point.
    Curve(CurvePoint),
}

/// What a change gives.
pub(super) struct Step {
    pub clip: EditableClip,
    pub name: String,
    /// What is selected in the timeline after it, if that is something else.
    pub keys: Option<BTreeSet<Key>>,
}

impl Step {
    fn new(clip: EditableClip, name: String) -> Self {
        Self { clip, name, keys: None }
    }
}

/// The clip without a value that is only shown for now.
pub(crate) fn current(project: &mut Project, clip: u32) -> Result<Arc<EditableClip>> {
    project.take_back()?;
    editable_clip(project, clip)
}

fn edit(project: &mut Project, clip: u32, edit: KeyEdit) -> Result<()> {
    let now = current(project, clip)?;
    let Some(step) = step(project, clip, &now, edit)? else { return Ok(()) };
    edit_clip(project, clip, step.clip, step.name)?;
    if let Some(keys) = step.keys {
        select_keys(project, clip, keys)?;
    }
    Ok(())
}

pub(super) fn select_keys(project: &mut Project, clip: u32, keys: BTreeSet<Key>) -> Result<()> {
    let keying = Keying::of_mut(project)?;
    (keying.clip, keying.keys) = (Some(clip), keys);
    emit(project, ViewChange::Selection);
    Ok(())
}

/// `None` when there is nothing to change.
fn step(project: &Project, id: u32, clip: &EditableClip, edit: KeyEdit) -> Result<Option<Step>> {
    let open = opened(project)?;
    let tracks = Tracks::new(open, clip);
    let (words, clip_name) = (tracks.words, open.source(id)?.name.as_str());
    let selected = tracks.selected(project);
    let names = tracks.names(&selected);
    let main = selected.first().copied();
    let main_name = main.map(|track| tracks.name(track)).unwrap_or_default();
    let in_clip = |frame: i32| {
        let is_in = (0..=last_frame(clip)).contains(&frame);
        is_in.then_some(()).ok_or_else(|| AppError::invalid(format!("The clip has no frame {frame}")))
    };
    let on_all = |frame: i32, offset: BoneOffset| {
        let key = OffsetKey { frame, offset, ease: None };
        selected.iter().fold(clip.clone(), |clip, track| clip.with_key(*track, key))
    };

    Ok(match edit {
        KeyEdit::Set { frame, turn, r#move: [x, y, z] } => {
            in_clip(frame)?;
            let rotation = match main {
                None => return Ok(None),
                Some(KeyTrack::Root) => super::curves::about_up(clip, turn[1]),
                Some(KeyTrack::Bone(_)) => from_degrees(turn),
            };
            let offset = BoneOffset { rotation, translation: Vector3 { x, y, z } };
            Some(Step::new(on_all(frame, offset), words.format("ANIM_Action_Exact_Key", &[&names, &frame])))
        }
        KeyEdit::Zero { frame } => {
            in_clip(frame)?;
            main.map(|_| {
                let name = words.format("ANIM_Action_Zero_Key", &[&names, &frame]);
                Step::new(on_all(frame, BoneOffset::IDENTITY), name)
            })
        }
        KeyEdit::Clear => {
            let has_keys = selected.iter().any(|track| clip.active().keys.contains_key(track));
            has_keys.then(|| {
                let cleared = selected.iter().fold(clip.clone(), |clip, track| clip.without_keys(Some(*track)));
                Step::new(cleared, words.format("ANIM_Action_Clear_Keys", &[&names]))
            })
        }
        KeyEdit::Tween { frame, percent } => {
            let between: Vec<_> =
                selected.iter().filter(|track| neighbours(clip, **track, frame).is_some()).copied().collect();
            (!between.is_empty()).then(|| {
                let names = words_of_tween(&tracks, main, between.len());
                let name = words.format("ANIM_Action_Tween", &[&names, &rounded(percent, 0), &frame]);
                Step::new(tweened(clip, &between, frame, percent / 100.0), name)
            })
        }
        KeyEdit::DefaultEase { ease } => (clip.ease != ease.into()).then(|| {
            let text = ease_text(words, clip, Some(ease.into()));
            Step::new(clip.with_ease(ease.into()), words.format("ANIM_Action_Ease", &[&clip_name, &text]))
        }),
        KeyEdit::KeyEase { frame, ease } => {
            let ease = ease.map(Into::into);
            let key = main.and_then(|track| Some((track, super::key_at(clip, track, frame)?)));
            key.filter(|(_, key)| key.ease != ease).map(|(track, _)| {
                let text = ease_text(words, clip, ease);
                let name = words.format("ANIM_Action_Key_Ease", &[&main_name, &frame, &text]);
                Step::new(clip.with_key_ease([(track, frame)], ease), name)
            })
        }
        KeyEdit::DeleteKey { frame } => {
            main.filter(|track| super::key_at(clip, *track, frame).is_some()).map(|track| {
                Step::new(clip.without_key(track, frame), words.format("ANIM_Action_Delete_Key", &[&main_name, &frame]))
            })
        }
        KeyEdit::Mirror => {
            let pairs = mirror_pairs(&tracks, project);
            let Some((first, _)) = pairs.first() else { return Ok(None) };
            let first = tracks.skeleton.bones[*first].name.to_string();
            let names =
                if pairs.len() > 1 { words.format("ANIM_Bones_Several", &[&first, &(pairs.len() - 1)]) } else { first };
            let mirrored = pairs.iter().fold(clip.clone(), |clip, (from, to)| {
                clip.with_mirrored_keys(tracks.skeleton, *from, *to).unwrap_or(clip)
            });
            Some(Step::new(mirrored, words.format("ANIM_Action_Mirror_Keys", &[&names, &clip_name])))
        }
        KeyEdit::PasteOffsets { frame } => {
            in_clip(frame)?;
            let Some(pasted) = paste_offsets(project, clip, frame)? else { return Ok(None) };
            if !pasted.missing.is_empty() {
                let (count, names) = (pasted.missing.len(), pasted.missing.join(", "));
                let text = words.format("ANIM_Clipboard_Skipped", &[&count, &clip_name, &names]);
                tracing::error!("{text}");
            }
            let count = pasted.keys.len();
            let name = words.format("ANIM_Action_Paste_Offsets", &[&count, &clip_name, &frame]);
            (count > 0).then(|| Step::new(pasted.clip, name))
        }
        KeyEdit::Plant { ranges, blend, keep_turn } => {
            let limb = limb(project, &tracks);
            let Some(limb) = limb.filter(|_| !ranges.is_empty()) else { return Ok(None) };
            if ranges.iter().any(|[first, last]| last < first) {
                return Err(AppError::invalid("A range ends before it begins"));
            }
            let end = tracks.skeleton.bones[limb.bones[2]].name.to_string();
            let name = match &ranges[..] {
                [[first, last]] => words.format("ANIM_Action_Plant", &[&end, first, last]),
                _ => words.format("ANIM_Action_Plant_All", &[&end, &ranges.len()]),
            };
            Some(Step::new(clip.planted_at_all(tracks.skeleton, &limb, &ranges, blend, keep_turn), name))
        }
        KeyEdit::Drag { drag } => drag::dragged(&tracks, &tracks.selected_keys(project, open, id), &drag, clip_name)?,
        KeyEdit::DeleteSelected => {
            let keys = tracks.selected_keys(project, open, id);
            (!keys.is_empty()).then(|| Step {
                clip: clip.edited(|clip| {
                    for (track, of_track) in &mut clip.active_mut().keys {
                        of_track.retain(|key| !keys.contains(&(*track, key.frame)));
                    }
                }),
                name: words.format("ANIM_Action_Delete_Keys", &[&keys.len(), &clip_name]),
                keys: Some(BTreeSet::new()),
            })
        }
        KeyEdit::EaseSelected { ease } => {
            let (keys, ease) = (tracks.selected_keys(project, open, id), ease.map(Into::into));
            let changes =
                |(track, frame): &Key| super::key_at(clip, *track, *frame).is_some_and(|key| key.ease != ease);
            keys.iter().any(changes).then(|| {
                let text = ease_text(words, clip, ease);
                let name = words.format("ANIM_Action_Keys_Ease", &[&keys.len(), &clip_name, &text]);
                Step::new(clip.with_key_ease(keys, ease), name)
            })
        }
        KeyEdit::Paste { frame } => {
            in_clip(frame)?;
            let Ok(clipboard) = project.parts.get::<Clipboard>() else { return Ok(None) };
            let pasted = paste(&tracks, &clipboard.keys, frame);
            if !pasted.missing.is_empty() {
                let missing = pasted.missing.join(", ");
                tracing::warn!("{}", words.format("ANIM_Timeline_Keys_Paste_Missing", &[&clip_name, &missing]));
            }
            let count = pasted.keys.len();
            (count > 0).then(|| Step {
                clip: pasted.clip,
                name: words.format("ANIM_Action_Paste_Keys", &[&count, &frame, &clip_name]),
                keys: Some(pasted.keys.into_iter().collect()),
            })
        }
        KeyEdit::Curve(point) => {
            let Some((track, key)) = main.zip(main.and_then(|track| curve_key(clip, track, &point))) else {
                return Ok(None);
            };
            let channel = words.get(super::curves::CHANNELS[usize::from(point.channel)]);
            let value = rounded(point.value, if point.channel < 3 { 1 } else { 3 });
            let name = words.format("ANIM_Action_Curve_Key", &[&main_name, &channel, &point.frame, &value]);
            Some(Step::new(clip.with_key(track, key), name))
        }
    })
}

/// The main bone is named even if it isn't one of those between two keys.
fn words_of_tween(tracks: &Tracks, main: Option<KeyTrack>, count: usize) -> String {
    let main: Vec<_> = main.into_iter().cycle().take(count).collect();
    tracks.names(&main)
}

/// The keys of a track before and after a frame, not at it. `None` when one of them isn't there.
pub(super) fn neighbours(clip: &EditableClip, track: KeyTrack, frame: i32) -> Option<(OffsetKey, OffsetKey)> {
    let keys = clip.active().keys.get(&track)?;
    let before = keys.iter().rev().find(|key| key.frame < frame)?;
    let after = keys.iter().find(|key| key.frame > frame)?;
    Some((*before, *after))
}

fn tweened(clip: &EditableClip, tracks: &[KeyTrack], frame: i32, amount: f32) -> EditableClip {
    let mut result = clip.clone();
    for track in tracks {
        let Some((from, to)) = neighbours(clip, *track, frame) else { continue };
        let (from, to) = (from.offset, to.offset);
        let short = if from.rotation.dot(to.rotation) < 0.0 { -to.rotation } else { to.rotation };
        let offset = BoneOffset {
            rotation: from.rotation.slerp(short, amount).normalize(),
            translation: from.translation.lerp(to.translation, amount),
        };
        result = result.with_key(*track, OffsetKey { frame, offset, ease: None });
    }
    result
}

/// The bone of the other side. `None` for one in the middle.
pub(super) fn mirror_of(skeleton: &SkeletonData, bone: i32) -> Option<i32> {
    let name = &skeleton.bones.get(usize::try_from(bone).ok()?)?.name;
    let other = *bones_by_name(skeleton).get(mirror_bone_name(name).as_str())?;
    (other != bone).then_some(other)
}

/// The selected bones whose keys can go to the other side, with the bones there.
pub(super) fn mirror_pairs(tracks: &Tracks, project: &Project) -> Vec<(usize, usize)> {
    let selected = selected_bones(project);
    let pair = |bone: &i32| {
        let other = mirror_of(tracks.skeleton, *bone)?;
        let has_keys = tracks.clip.active().keys.contains_key(&tracks.of(*bone)?);
        let is_free = !selected.contains(&other) && tracks.of(other).is_some();
        (has_keys && is_free).then_some((*bone as usize, other as usize))
    };
    selected.iter().filter_map(pair).collect()
}

/// The limb that ends with the main bone.
pub(crate) fn limb(project: &Project, tracks: &Tracks) -> Option<IkChain> {
    let end = usize::try_from(*selected_bones(project).first()?).ok()?;
    IkChain::new(tracks.clip, tracks.skeleton, end)
}
