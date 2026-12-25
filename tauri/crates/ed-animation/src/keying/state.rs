//! What the Bones tool shows of the bone that is worked on.

use sb_clip::editable::{twist_angle, EditableClip, IkChain, KeyTrack};
use sb_contract::{Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::clipboard::Clipboard;
use super::edits::{limb, mirror_of, mirror_pairs, neighbours};
use super::{load, selected_bones, to_degrees, Ease, Tracks, ROOT};
use crate::bank::{decoded_clip, editable_clip, opened, OfClip};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/bones/keys", |cx, args: OfClip| {
        load(&cx, args.clip)?;
        cx.read(|project| keys(project, args.clip))
    });
    r.query("animation/bones/at", at);
    r.task("animation/bones/contacts", contacts);
}

/// The keys of the main bone, and what can be done with those of all selected ones.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationBoneKeys")]
#[serde(rename_all = "camelCase")]
struct BoneKeys {
    /// Another one after each step.
    version: u32,
    clip: u32,
    frames: usize,
    /// In seconds.
    frame_duration: f32,
    name: String,
    /// Null when the clip doesn't move the bone.
    keys: Option<Vec<BoneKey>>,
    /// It is the root motion, and the clip has none yet.
    no_root_motion: bool,
    /// The active layer, if there are others.
    layer: Option<String>,
    /// The name of the active layer, which does nothing to the bone.
    weightless: Option<String>,
    /// Of the keys that have none of their own.
    ease: Ease,
    /// How many bones are keyed together.
    count: usize,
    can_clear: bool,
    mirror: MirrorKeys,
    /// Whether any bone of the clip has keys.
    has_offsets: bool,
    copied: Option<CopiedInfo>,
    /// The bones of the limb that ends with this one.
    limb: Option<[String; 3]>,
}

#[derive(Debug, Clone, Serialize, TS)]
struct BoneKey {
    frame: i32,
    /// In degrees, about any axis.
    turn: f32,
    r#move: f32,
    ease: Option<Ease>,
}

#[derive(Debug, Clone, Serialize, TS)]
struct MirrorKeys {
    /// How many bones it is for.
    count: usize,
    /// The bone of the other side from the main one.
    pair: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "CopiedOffsets")]
pub(crate) struct CopiedInfo {
    from: String,
    frame: i32,
    count: usize,
    /// The first of them.
    bones: Vec<String>,
}

impl CopiedInfo {
    pub fn of(project: &Project) -> Option<Self> {
        let copied = project.parts.get::<Clipboard>().ok()?.offsets.as_ref()?;
        Some(Self {
            from: copied.from.clone(),
            frame: copied.frame,
            count: copied.offsets.len(),
            bones: copied.offsets.iter().take(8).map(|offset| offset.bone.clone()).collect(),
        })
    }
}

/// Null when no bone is selected.
fn keys(project: &Project, id: u32) -> Result<Option<BoneKeys>> {
    let open = opened(project)?;
    let clip = editable_clip(project, id)?;
    let tracks = Tracks::new(open, &clip);
    let bones = selected_bones(project);
    let Some(main) = bones.first().copied() else { return Ok(None) };
    let name = match usize::try_from(main) {
        Ok(bone) => tracks.skeleton.bones[bone].name.to_string(),
        Err(_) => tracks.name(KeyTrack::Root),
    };
    let selected = tracks.selected(project);
    let track = selected.first().copied();
    let keys = track.map(|track| {
        let keys = clip.active().keys.get(&track).into_iter().flatten();
        let key = |key: &sb_clip::editable::OffsetKey| BoneKey {
            frame: key.frame,
            turn: 2.0 * key.offset.rotation.w.abs().clamp(0.0, 1.0).acos().to_degrees(),
            r#move: key.offset.translation.length(),
            ease: key.ease.map(Into::into),
        };
        keys.map(key).collect()
    });
    let layer = clip.active().name.clone();
    let is_weightless = track.is_some_and(|track| clip.active_weight(track) < 1e-4);
    let pair = mirror_of(tracks.skeleton, main).map(|bone| tracks.skeleton.bones[bone as usize].name.to_string());
    let limb = limb(project, &tracks);
    Ok(Some(BoneKeys {
        version: project.documents().version(open.doc).unwrap_or_default(),
        clip: id,
        frames: clip.frame_count(),
        frame_duration: clip.frame_duration,
        name,
        keys,
        no_root_motion: main == ROOT && clip.effective_root_motion().is_none(),
        layer: (clip.layers.len() > 1 && !is_weightless).then(|| layer.clone()),
        weightless: is_weightless.then_some(layer),
        ease: clip.ease.into(),
        count: selected.len(),
        can_clear: selected.iter().any(|track| clip.active().keys.contains_key(track)),
        mirror: MirrorKeys { count: mirror_pairs(&tracks, project).len(), pair },
        has_offsets: !clip.active().keys.is_empty(),
        copied: CopiedInfo::of(project),
        limb: limb.map(|limb| limb.bones.map(|bone| tracks.skeleton.bones[bone].name.to_string())),
    }))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AnimationBoneAt")]
struct At {
    clip: u32,
    frame: i32,
}

/// The offset of the main bone in a frame, as [`KeyEdit::Set`](super::KeyEdit::Set) takes it.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(rename = "AnimationBoneOffset")]
#[serde(rename_all = "camelCase")]
struct OffsetNow {
    turn: [f32; 3],
    r#move: [f32; 3],
    /// Whether there are keys on both sides of the frame.
    can_tween: bool,
}

/// Null when the clip doesn't move the bone, and until the clip was decoded.
fn at(project: &Project, args: At) -> Result<Option<OffsetNow>> {
    let open = opened(project)?;
    let Some(clip) = decoded_clip(open, args.clip)? else { return Ok(None) };
    let clip: &EditableClip = &clip;
    let selected = Tracks::new(open, clip).selected(project);
    let Some(track) = selected.first().copied() else { return Ok(None) };
    let offset = clip.offset_at(track, args.frame as f32);
    let turn = match track {
        KeyTrack::Root => [0.0, twist_angle(offset.rotation, clip.up_axis()).to_degrees(), 0.0],
        KeyTrack::Bone(_) => to_degrees(offset.rotation),
    };
    let can_tween = selected.iter().any(|track| neighbours(clip, *track, args.frame).is_some());
    let r#move = offset.translation;
    Ok(Some(OffsetNow { turn, r#move: [r#move.x, r#move.y, r#move.z], can_tween }))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct FindContacts {
    clip: u32,
    /// Above the lowest place, in metres.
    height: f32,
    /// In metres a second.
    speed: f32,
    min_frames: usize,
}

/// The frames, from and to, in which the end of the selected limb stands on the ground.
fn contacts(cx: TaskContext, args: FindContacts) -> Result<Vec<[usize; 2]>> {
    let clip = load(&cx, args.clip)?;
    let (character, limb): (_, Option<IkChain>) = cx.read(|project| {
        let open = opened(project)?;
        Ok((open.character.clone(), limb(project, &Tracks::new(open, &clip))))
    })?;
    let Some(limb) = limb else { return Ok(Vec::new()) };
    Ok(clip.contacts(character.skeleton(), limb.bones[2], args.height, args.speed, args.min_frames))
}
