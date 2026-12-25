//! Copied keys and offsets. They outlive the clip and the character, and go by the names of bones.

use sb_clip::editable::{EditableClip, KeyTrack, OffsetKey};
use sb_contract::event::ViewChange;
use sb_contract::{AppError, Part, Project, Registry, Result};
use serde::Deserialize;
use ts_rs::TS;

use super::edits::current;
use super::{bones_by_name, emit, Tracks};
use crate::bank::{opened, OfClip};

/// No bone has this name.
pub(crate) const ROOT_NAME: &str = "<root>";

pub(crate) fn register(r: &mut Registry) {
    r.edit("animation/keys/copy", copy_keys);
    r.edit("animation/offsets/copy", copy_offsets);
}

#[derive(Debug, Default)]
pub(crate) struct Clipboard {
    /// Their frames count from the first one.
    pub keys: Vec<Copied>,
    pub offsets: Option<CopiedOffsets>,
}

impl Part for Clipboard {}

#[derive(Debug, Clone)]
pub(crate) struct Copied {
    pub bone: String,
    pub key: OffsetKey,
}

#[derive(Debug, Clone)]
pub(crate) struct CopiedOffsets {
    /// The clip.
    pub from: String,
    pub frame: i32,
    pub offsets: Vec<Copied>,
}

pub(crate) fn copied(tracks: &Tracks, track: KeyTrack, key: OffsetKey) -> Copied {
    let bone = match track {
        KeyTrack::Root => ROOT_NAME.to_owned(),
        KeyTrack::Bone(index) => tracks.bone_name(index),
    };
    Copied { bone, key }
}

/// Copies the selected keys.
fn copy_keys(project: &mut Project, args: OfClip) -> Result<()> {
    let clip = current(project, args.clip)?;
    let open = opened(project)?;
    let tracks = Tracks::new(open, &clip);
    let selected = tracks.selected_keys(project, open, args.clip);
    let Some(first) = selected.iter().map(|key| key.1).min() else { return Ok(()) };
    let keys = selected.iter().filter_map(|(track, frame)| {
        let key = super::key_at(&clip, *track, *frame)?;
        Some(copied(&tracks, *track, OffsetKey { frame: frame - first, ..*key }))
    });
    let keys: Vec<_> = keys.collect();
    let name = open.source(args.clip)?.name.as_str();
    tracing::info!("{}", tracks.words.format("ANIM_Timeline_Keys_Copied", &[&keys.len(), &name]));
    project.parts.get_or_default::<Clipboard>().keys = keys;
    emit(project, ViewChange::Selection);
    Ok(())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct CopyOffsets {
    clip: u32,
    frame: i32,
    /// Those of all bones with keys and of the root motion, and not only of the selected bones.
    pose: bool,
}

fn copy_offsets(project: &mut Project, args: CopyOffsets) -> Result<()> {
    let clip = current(project, args.clip)?;
    let open = opened(project)?;
    let tracks = Tracks::new(open, &clip);
    let mut which = if args.pose { clip.active().keys.keys().copied().collect() } else { tracks.selected(project) };
    which.sort_unstable();
    let offset = |track: KeyTrack| OffsetKey { frame: 0, offset: clip.offset_at(track, args.frame as f32), ease: None };
    let offsets: Vec<_> = which.into_iter().map(|track| copied(&tracks, track, offset(track))).collect();
    if offsets.is_empty() {
        return Ok(());
    }
    let from = open.source(args.clip)?.name.clone();
    tracing::info!("{}", tracks.words.format("ANIM_Clipboard_Copied", &[&offsets.len(), &from, &args.frame]));
    project.parts.get_or_default::<Clipboard>().offsets = Some(CopiedOffsets { from, frame: args.frame, offsets });
    emit(project, ViewChange::Selection);
    Ok(())
}

/// What becomes of a clip with something pasted.
pub(crate) struct Pasted {
    pub clip: EditableClip,
    pub keys: Vec<super::Key>,
    /// The bones that the clip doesn't move, each once.
    pub missing: Vec<String>,
}

/// Puts copied keys on the bones with the same names, from a frame on. Those after the last frame are left out.
pub(crate) fn paste(tracks: &Tracks, copied: &[Copied], at: i32) -> Pasted {
    let bones = bones_by_name(tracks.skeleton);
    let mut pasted = Pasted { clip: tracks.clip.clone(), keys: Vec::new(), missing: Vec::new() };
    for Copied { bone, key } in copied {
        let frame = at.saturating_add(key.frame);
        if frame > super::last_frame(tracks.clip) {
            continue;
        }
        let track = match bone.as_str() {
            ROOT_NAME => Some(KeyTrack::Root),
            name => bones.get(name).and_then(|bone| tracks.of(*bone)),
        };
        match track {
            Some(track) => {
                pasted.clip = pasted.clip.with_key(track, OffsetKey { frame, ..*key });
                pasted.keys.push((track, frame));
            }
            None if !pasted.missing.contains(bone) => pasted.missing.push(bone.clone()),
            None => {}
        }
    }
    pasted
}

/// Pastes the copied offsets into any clip of the open character, as the Batch tool does. `None` when nothing is copied.
pub(crate) fn paste_offsets(project: &Project, clip: &EditableClip, frame: i32) -> Result<Option<Pasted>> {
    let Ok(Clipboard { offsets: Some(copied), .. }) = project.parts.get::<Clipboard>() else { return Ok(None) };
    if frame < 0 {
        return Err(AppError::invalid("A key can't be before the first frame"));
    }
    Ok(Some(paste(&Tracks::new(opened(project)?, clip), &copied.offsets, frame)))
}
