//! Puts a new clip into one binding of a document, such as that of a cutscene cut's camera. Every other object stays as it
//! was read. The binding keeps saying which bone and float slot each track drives, so the clip is given by track.

use crate::edit::{self, AnimationContent, InterleavedContent, ReferenceFrameContent};
use crate::spline::{encode, ClipShape, SplineEncodeSettings};
use crate::{math, QsTransform};
use sb_havok::HavokDocument;
use sb_io::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClipFormat {
    /// A spline if it holds the clip within tolerance, otherwise interleaved.
    #[default]
    Auto,
    Spline,
    /// Every frame as it is: exact, but 48 bytes for each transform.
    Interleaved,
}

/// How to write a clip.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClipOptions {
    pub format: ClipFormat,
    pub settings: SplineEncodeSettings,
    /// A new root motion. Without one the clip keeps the one it had.
    pub reference_frame: Option<ReferenceFrameContent>,
}

/// What [`replace_clip`] wrote.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WrittenClip {
    /// Never [`ClipFormat::Auto`].
    pub format: ClipFormat,
    pub data_bytes: usize,
    /// See [`EncodedClip`](crate::spline::EncodedClip). 0 for interleaved clips.
    pub worst_error_ratio: f64,
    /// 0 for interleaved clips.
    pub max_frames_per_block: usize,
}

/// Replaces the clip of a binding: the one whose original skeleton has the name given (`cam0010` in a cut), or the file's
/// first one, as a character's clip has only one.
///
/// The functions give a track's transform and a float track's value at any time in frames from 0 to the last frame. They
/// are called as by [`encode`], then once more for each whole frame if the clip is stored interleaved: frame by frame,
/// all transform tracks and then all float tracks.
///
/// If the file can only hold one format, [`ClipFormat::Auto`] takes that, also for a spline that misses its tolerance.
pub fn replace_clip(
    document: &mut HavokDocument,
    skeleton_name: Option<&str>,
    shape: ClipShape,
    mut sample_transform: impl FnMut(usize, f32) -> QsTransform,
    mut sample_float: impl FnMut(usize, f32) -> f32,
    options: ClipOptions,
) -> Result<WrittenClip> {
    let bindings = edit::container_bindings(document)?;
    let mut candidates = bindings.iter();
    let binding = match skeleton_name {
        None => candidates.next(),
        Some(name) => candidates.find(|binding| binding.original_skeleton_name == Some(name)),
    };
    let binding = binding.ok_or_else(|| {
        Error::invalid_operation(format!("No binding is for skeleton {}.", skeleton_name.unwrap_or_default()))
    })?;
    let id = binding.id;
    let mapped = [
        (binding.transform_track_to_bone_indices.len(), shape.track_count, "transform"),
        (binding.float_track_to_float_slot_indices.len(), shape.float_count, "float"),
    ];
    for (mapped, count, kind) in mapped {
        if mapped > 0 && mapped != count {
            return Err(Error::invalid_operation(format!("The binding maps {mapped} {kind} tracks, not {count}.")));
        }
    }

    let format = match options.format {
        ClipFormat::Spline if !edit::writes_spline(document) => {
            return Err(Error::unsupported("This game's Havok files can't hold spline compressed clips."));
        }
        ClipFormat::Interleaved if !edit::writes_interleaved(document) => {
            return Err(Error::unsupported("This game's Havok files can't hold interleaved clips."));
        }
        _ if !edit::writes_spline(document) => ClipFormat::Interleaved,
        _ if !edit::writes_interleaved(document) => ClipFormat::Spline,
        format => format,
    };

    if format != ClipFormat::Interleaved {
        let clip = encode(shape, &mut sample_transform, &mut sample_float, &options.settings)?;
        if format == ClipFormat::Spline || clip.worst_error_ratio <= 1.0 {
            let written = WrittenClip {
                format: ClipFormat::Spline,
                data_bytes: clip.content.data.len(),
                worst_error_ratio: clip.worst_error_ratio,
                max_frames_per_block: clip.content.max_frames_per_block,
            };
            edit::replace_animation(document, id, AnimationContent::Spline(clip.content), options.reference_frame)?;
            return Ok(written);
        }
    }

    let content = sample_frames(shape, sample_transform, sample_float)?;
    let data_bytes = content.transforms.len() * TRANSFORM_SIZE + content.floats.len() * 4;
    edit::replace_animation(document, id, AnimationContent::Interleaved(content), options.reference_frame)?;
    Ok(WrittenClip { format: ClipFormat::Interleaved, data_bytes, worst_error_ratio: 0.0, max_frames_per_block: 0 })
}

/// The bytes an hkQsTransform takes in a file.
const TRANSFORM_SIZE: usize = 48;

fn sample_frames(
    shape: ClipShape,
    mut sample_transform: impl FnMut(usize, f32) -> QsTransform,
    mut sample_float: impl FnMut(usize, f32) -> f32,
) -> Result<InterleavedContent> {
    let ClipShape { frame_count, track_count, float_count, frame_duration } = shape;
    let frame_size = track_count.saturating_mul(TRANSFORM_SIZE).saturating_add(float_count.saturating_mul(4));
    if frame_count.saturating_mul(frame_size) > i32::MAX as usize {
        return Err(Error::invalid_operation(format!(
            "A clip of {frame_count} frames and {track_count} tracks is too large to store every frame of it."
        )));
    }

    let mut content = InterleavedContent {
        duration: frame_count.saturating_sub(1) as f32 * frame_duration,
        transform_track_count: track_count,
        float_track_count: float_count,
        transforms: Vec::with_capacity(frame_count * track_count),
        floats: Vec::with_capacity(frame_count * float_count),
    };
    // Neighbouring frames are blended, so each track stays in one hemisphere
    let mut previous = vec![None; track_count];
    for frame in 0..frame_count {
        for (track, previous) in previous.iter_mut().enumerate() {
            let transform = sample_transform(track, frame as f32);
            let rotation = math::same_hemisphere(math::normalize(transform.rotation), previous);
            content.transforms.push(QsTransform { rotation, ..transform });
        }
        content.floats.extend((0..float_count).map(|track| sample_float(track, frame as f32)));
    }
    Ok(content)
}
