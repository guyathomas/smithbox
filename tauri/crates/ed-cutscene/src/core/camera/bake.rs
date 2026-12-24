//! Putting cameras with keys into a Havok file.

use sb_anim::spline::ClipShape;
use sb_anim::QsTransform;
use sb_anim::{replace_clip, ClipOptions, WrittenClip};
use sb_contract::{AppError, Result};
use sb_resources::animation_data::AnimationReader;

use super::view::fov_slot;
use super::{Axes, CameraKeys, CameraPose};

/// A clip that was made from keys.
#[derive(Debug, Clone, PartialEq)]
pub struct Baked {
    pub camera: String,
    pub clip: WrittenClip,
}

/// The Havok file with the clips of some cameras made from their keys. `base` is the one the keys apply to. All that isn't of
/// these cameras stays as it is.
pub fn bake(
    reader: &AnimationReader,
    base: &[u8],
    cameras: &[(&str, &CameraKeys)],
    axes: &Axes,
) -> Result<(Vec<u8>, Vec<Baked>)> {
    let scene = reader.scene(base, None)?;
    let mut document = reader.document(base, None)?;
    let mut baked = Vec::new();
    for &(name, keys) in cameras {
        let track = scene.iter().find(|track| track.skeleton.name.eq_ignore_ascii_case(name));
        let track = track.and_then(|track| Some((&track.skeleton, track.clip.as_ref()?)));
        let (skeleton, clip) = track
            .ok_or_else(|| AppError::refused(format!("{name} has no skeleton and clip in the cut's Havok file.")))?;
        let no_track = || AppError::refused(format!("{name}'s bone has no track to write."));
        let bone_track = clip.track_of(0).ok_or_else(no_track)?;
        let fov_slot = fov_slot(skeleton);
        let fov_track = fov_slot.and_then(|slot| clip.float_slot_tracks().nth(slot)?);
        let pose = |frame: f32| {
            let fov = fov_slot.map_or(0.0, |slot| clip.sample_slot(skeleton, slot, frame));
            keys.evaluate(frame, CameraPose { bone: clip.sample(bone_track, frame), fov }, axes)
        };
        let transform = |track: usize, frame: f32| -> QsTransform {
            if track == bone_track {
                pose(frame).bone
            } else {
                clip.sample(track, frame)
            }
        };
        let float = |track: usize, frame: f32| {
            if Some(track) == fov_track {
                pose(frame).fov
            } else {
                clip.sample_float(track, frame).unwrap_or(0.0)
            }
        };
        let options = ClipOptions { format: keys.format, ..Default::default() };
        let written = replace_clip(&mut document, Some(&skeleton.name), shape(clip), transform, float, options)?;
        baked.push(Baked { camera: name.to_owned(), clip: written });
    }
    Ok((document.write()?, baked))
}

/// The shape of a clip as it is, with the tracks up to the last one that drives something.
pub(in crate::core) fn shape(clip: &sb_resources::animation_data::Clip) -> ClipShape {
    let count = |last: Option<usize>| last.map_or(0, |last| last + 1);
    ClipShape {
        frame_count: clip.frame_count,
        track_count: count(clip.bone_tracks().flatten().max()),
        float_count: count(clip.float_slot_tracks().flatten().max()),
        frame_duration: clip.frame_duration,
    }
}
