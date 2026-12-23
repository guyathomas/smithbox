//! Decoded clips.

use super::{RootMotion, SkeletonData};
use sb_anim::spline::SplineBlocks;
use sb_anim::QsTransform;
use sb_io::{Quaternion, Vector3};

/// How a clip goes onto the pose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BlendMode {
    #[default]
    Normal,
    /// The clip holds how far the bones are from the reference pose, in the space of their parents.
    AdditiveParentSpace,
    /// The clip holds how far the bones are from the reference pose, in their own space.
    AdditiveChildSpace,
}

impl BlendMode {
    /// The mode of an hkaAnimationBinding's `blendHint`.
    pub fn from_hint(hint: i32) -> Self {
        match hint {
            1 => Self::AdditiveParentSpace,
            2 => Self::AdditiveChildSpace,
            _ => Self::Normal,
        }
    }
}

/// Which bone and float slot each track drives, as in an hkaAnimationBinding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrackBinding<'a> {
    /// Empty when the tracks are in the order of the bones. -1 for a track that drives none.
    pub bones: &'a [i16],
    /// Empty when the tracks are in the order of the slots. -1 for a track that drives none.
    pub float_slots: &'a [i16],
    pub blend_mode: BlendMode,
}

/// A decoded animation. Sampling it neither allocates nor locks, so an `Arc<Clip>` can move many characters at once,
/// from any thread.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// In seconds.
    pub duration: f32,
    /// In seconds.
    pub frame_duration: f32,
    /// As the file has it, so a damaged file can give any number.
    pub frame_count: usize,
    pub blend_mode: BlendMode,
    /// `None` when the clip doesn't move the character.
    pub root_motion: Option<RootMotion>,
    bone_tracks: Vec<Option<u32>>,
    float_slot_tracks: Vec<Option<u32>>,
    motion: Motion,
}

#[derive(Debug, Clone, PartialEq)]
enum Motion {
    /// Each block covers `frames_per_block` frames, the last of which is also the first of the next block.
    Spline {
        blocks: SplineBlocks,
        frames_per_block: i32,
    },
    Interleaved {
        frames: Frames,
        last_frame: usize,
    },
}

/// The poses of a clip that has them one by one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frames {
    /// Frame by frame: a frame's transform for a track is at frame * tracks + track.
    pub transforms: Vec<QsTransform>,
    pub track_count: usize,
    /// Frame by frame like the transforms. Ignored if there isn't a value per track for every frame.
    pub floats: Vec<f32>,
    pub float_track_count: usize,
}

impl Clip {
    /// A clip with a pose for every frame, the first at time 0 and the last at the end of the clip. `None` if there
    /// isn't a whole frame.
    pub fn from_frames(
        mut frames: Frames,
        duration: f32,
        binding: &TrackBinding,
        skeleton: &SkeletonData,
    ) -> Option<Self> {
        let frame_count = frames.transforms.len().checked_div(frames.track_count).filter(|&count| count > 0)?;
        if frames.floats.len() < frame_count.saturating_mul(frames.float_track_count) {
            frames.float_track_count = 0;
        }
        Some(Self {
            duration,
            frame_duration: if frame_count > 1 { duration / (frame_count - 1) as f32 } else { duration },
            frame_count,
            blend_mode: binding.blend_mode,
            root_motion: None,
            bone_tracks: tracks_of(skeleton.bones.len(), binding.bones, frames.track_count),
            float_slot_tracks: tracks_of(skeleton.float_slots.len(), binding.float_slots, frames.float_track_count),
            motion: Motion::Interleaved { frames, last_frame: frame_count - 1 },
        })
    }

    /// The blocks are those of the animation.
    pub(super) fn from_spline(
        blocks: SplineBlocks,
        animation: &sb_anim::views::SplineAnimation,
        binding: &TrackBinding,
        skeleton: &SkeletonData,
    ) -> Self {
        let count = |blocks: usize, tracks: i32| if blocks > 0 { tracks.max(0) as usize } else { 0 };
        let tracks = count(blocks.block_count(), animation.transform_track_count);
        let float_tracks = count(blocks.float_block_count(), animation.float_track_count);
        Self {
            duration: animation.duration,
            frame_duration: animation.frame_duration,
            frame_count: animation.frame_count.max(0) as usize,
            blend_mode: binding.blend_mode,
            root_motion: None,
            bone_tracks: tracks_of(skeleton.bones.len(), binding.bones, tracks),
            float_slot_tracks: tracks_of(skeleton.float_slots.len(), binding.float_slots, float_tracks),
            motion: Motion::Spline { blocks, frames_per_block: animation.max_frames_per_block },
        }
    }

    /// Whether the clip is spline compressed in its file.
    pub fn is_spline(&self) -> bool {
        matches!(self.motion, Motion::Spline { .. })
    }

    /// The transform track that drives a bone of the skeleton the clip was read for.
    pub fn track_of(&self, bone: usize) -> Option<usize> {
        self.bone_tracks.get(bone)?.map(|track| track as usize)
    }

    /// The transform track of each bone.
    pub fn bone_tracks(&self) -> impl ExactSizeIterator<Item = Option<usize>> + '_ {
        self.bone_tracks.iter().map(|track| track.map(|track| track as usize))
    }

    /// The float track of each float slot.
    pub fn float_slot_tracks(&self) -> impl ExactSizeIterator<Item = Option<usize>> + '_ {
        self.float_slot_tracks.iter().map(|track| track.map(|track| track as usize))
    }

    /// The local transform a track gives at a frame, which can be between two. The rotation isn't normalized. A track
    /// that the clip doesn't have gives none.
    pub fn sample(&self, track: usize, frame: f32) -> QsTransform {
        match &self.motion {
            Motion::Spline { blocks, frames_per_block } => {
                let (block, frame) = block_of(frame, *frames_per_block, blocks.block_count());
                blocks
                    .transform_track(block, track)
                    .map_or(QsTransform::IDENTITY, |track| without_nan(track.sample(frame)))
            }
            Motion::Interleaved { frames, last_frame } => {
                if track >= frames.track_count {
                    return QsTransform::IDENTITY;
                }
                let (first, second) = frames_around(frame, *last_frame);
                let at = |frame: usize| &frames.transforms[frame * frames.track_count + track];
                QsTransform::lerp(frame - first as f32, at(first), at(second))
            }
        }
    }

    /// The value of a float track at a frame. `None` when the track has no data there, and its slot keeps its reference
    /// value.
    pub fn sample_float(&self, track: usize, frame: f32) -> Option<f32> {
        match &self.motion {
            Motion::Spline { blocks, frames_per_block } => {
                let (block, frame) = block_of(frame, *frames_per_block, blocks.float_block_count());
                blocks.float_track(block, track)?.value(frame)
            }
            Motion::Interleaved { frames, last_frame } => {
                if track >= frames.float_track_count {
                    return None;
                }
                let (first, second) = frames_around(frame, *last_frame);
                let at = |frame: usize| frames.floats[frame * frames.float_track_count + track];
                Some(at(first) + (at(second) - at(first)) * (frame - first as f32).clamp(0.0, 1.0))
            }
        }
    }

    /// The value of one of the skeleton's float slots at a frame: that of its track, or else its reference value.
    pub fn sample_slot(&self, skeleton: &SkeletonData, slot: usize, frame: f32) -> f32 {
        let track = self.float_slot_tracks.get(slot).copied().flatten();
        track
            .and_then(|track| self.sample_float(track as usize, frame))
            .unwrap_or_else(|| skeleton.float_slots.get(slot).map_or(0.0, |slot| slot.reference))
    }
}

/// The frames on either side of a time in frames.
fn frames_around(frame: f32, last: usize) -> (usize, usize) {
    let first = (frame as usize).min(last);
    (first, (first + 1).min(last))
}

/// Which track drives each of `count` bones or float slots, if the clip has it. Of several the last one counts.
fn tracks_of(count: usize, binding: &[i16], track_count: usize) -> Vec<Option<u32>> {
    if binding.is_empty() {
        return (0..count).map(|index| (index < track_count).then_some(index as u32)).collect();
    }
    let mut tracks = vec![None; count];
    // The C# also takes the tracks the clip doesn't have, and then fails or plays those of other frames
    for (track, &target) in binding.iter().enumerate().take(track_count) {
        if let Some(entry) = usize::try_from(target).ok().and_then(|target| tracks.get_mut(target)) {
            *entry = Some(track as u32);
        }
    }
    tracks
}

/// The block a frame is in, and the frame counted from the start of that block.
fn block_of(frame: f32, frames_per_block: i32, block_count: usize) -> (usize, f32) {
    let span = frames_per_block.saturating_sub(1);
    let last = block_count.saturating_sub(1) as i32;
    let block = if span > 0 { ((frame / span as f32) as i32).clamp(0, last) } else { 0 };
    let in_block = frame - block.wrapping_mul(span) as f32;
    // Not `f32::max`, which would turn NaN into 0
    (block as usize, if in_block <= 0.0 { 0.0 } else { in_block })
}

/// Some clips of the games have NaN keys on bones that are scaled to nothing (ER s12_05_0020, the wing support bones of
/// c8905). The game draws nothing there. Here one NaN would spread to every bone below, so such a part is none.
fn without_nan(transform: QsTransform) -> QsTransform {
    let QsTransform { translation, rotation, scale } = transform;
    let is_finite = |v: Vector3| (v.x + v.y + v.z).is_finite();
    QsTransform {
        translation: if is_finite(translation) { translation } else { Vector3::ZERO },
        rotation: if (rotation.x + rotation.y + rotation.z + rotation.w).is_finite() {
            rotation
        } else {
            Quaternion::IDENTITY
        },
        scale: if is_finite(scale) { scale } else { Vector3::ONE },
    }
}
