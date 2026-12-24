//! Changes to when a clip does something. They keep the layers.

use std::sync::Arc;

use sb_io::{Error, Result};

use super::root::seen_from;
use super::{ClipFrames, EditableClip, OffsetLayer, TimeMap, TrackKeys};

/// A clip whose timing was changed in a part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Retimed {
    pub clip: EditableClip,
    /// For the events of the clip.
    pub events: TimeMap,
    /// How many keys are gone because a later one came to the same frame.
    pub merged_keys: usize,
    /// How many keys were in frames that are gone.
    pub dropped_keys: usize,
}

/// The most transforms and floats that a clip can have. The longest ones of the games have some hundred thousand.
pub(super) const MAX_VALUES: usize = 1 << 24;

/// Fails for more frames than anybody wants, before they take all of the memory.
pub(super) fn check_size(frames: usize, tracks: usize) -> Result<()> {
    if frames.checked_mul(tracks.max(1)).is_some_and(|values| values <= MAX_VALUES) {
        return Ok(());
    }
    Err(Error::invalid_operation(format!("A clip can't have {frames} frames of {tracks} tracks.")))
}

impl ClipFrames {
    /// The frames at other times, which are in frames.
    fn resampled(&self, count: usize, old_at: impl Fn(usize) -> f32) -> Result<Self> {
        check_size(count, self.tracks + self.float_tracks)?;
        let times = || (0..count).map(&old_at);
        Ok(Self {
            count,
            transforms: times().flat_map(|at| (0..self.tracks).map(move |track| self.sample(track, at))).collect(),
            floats: times()
                .flat_map(|at| (0..self.float_tracks).map(move |track| self.sample_float(track, at)))
                .collect(),
            root_motion: self.root_motion.as_ref().map(|_| times().map(|at| self.sample_root(at)).collect()),
            ..*self
        })
    }

    /// Some of the frames in their order.
    fn part(&self, first: usize, count: usize) -> Self {
        Self {
            count,
            transforms: self.transforms[first * self.tracks..][..count * self.tracks].to_vec(),
            floats: self.floats[first * self.float_tracks..][..count * self.float_tracks].to_vec(),
            root_motion: self.root_motion.as_ref().map(|motion| motion[first..][..count].to_vec()),
            ..*self
        }
    }
}

impl EditableClip {
    /// Keeps the frames from one to another, both included. The root motion starts from nothing again. The keys aren't
    /// moved, so they should be [baked](Self::baked) first.
    pub fn trimmed(&self, first: usize, last: usize) -> Result<Self> {
        let last = last.min(self.frames.last());
        if last <= first {
            return Err(Error::invalid_operation("A trimmed clip needs at least two frames."));
        }
        let mut frames = self.frames.part(first, last - first + 1);
        frames.root_motion = frames.root_motion.map(|motion| seen_from(motion[0], &motion, self.up_axis()));
        Ok(self.with_frames(frames))
    }

    /// Plays the clip in another number of frames of the same length. The root goes the same way in the new time. The keys aren't
    /// moved, so they should be [baked](Self::baked) first.
    pub fn retimed(&self, frame_count: usize) -> Result<Self> {
        if frame_count < 2 {
            return Err(Error::invalid_operation("A clip needs at least two frames."));
        }
        let scale = self.frames.last() as f32 / (frame_count - 1) as f32;
        Ok(self.with_frames(self.frames.resampled(frame_count, |frame| frame as f32 * scale)?))
    }

    /// Plays the clip at another speed: at 2 in half of the time. See [`retimed`](Self::retimed).
    pub fn at_speed(&self, speed: f32) -> Result<Self> {
        if speed.is_nan() || speed <= 0.0 {
            return Err(Error::invalid_operation("The speed must be above 0."));
        }
        let steps = (self.frames.last() as f32 / speed).round_ties_even() as usize;
        self.retimed(steps.saturating_add(1).max(2))
    }

    /// The most that a track turns from one frame to the next, in degrees. At twice the speed it is twice that, and above 180 a bone
    /// turns the other way round.
    pub fn largest_rotation_step(&self) -> f32 {
        let step = |frame: usize, track: usize| {
            let a = self.frames.pose(frame - 1)[track].rotation.normalize();
            let b = self.frames.pose(frame)[track].rotation.normalize();
            let chord = (a + -b).length().min((a + b).length());
            4.0 * (chord / 2.0).min(1.0).asin() * 180.0 / std::f32::consts::PI
        };
        let steps =
            (1..self.frame_count()).flat_map(|frame| (0..self.track_count()).map(move |track| step(frame, track)));
        steps.fold(0.0, f32::max)
    }

    /// Plays the clip backwards. The root goes its way back from where it ended. The keys aren't moved, so they should be
    /// [baked](Self::baked) first.
    pub fn reversed(&self) -> Self {
        let frames = &*self.frames;
        let back = || (0..frames.count).rev();
        self.with_frames(ClipFrames {
            transforms: back().flat_map(|frame| frames.pose(frame)).copied().collect(),
            floats: back().flat_map(|frame| frames.floats(frame)).copied().collect(),
            root_motion: frames.root_motion.as_ref().map(|motion| {
                let samples: Vec<_> = motion.iter().rev().copied().collect();
                seen_from(samples[0], &samples, self.up_axis())
            }),
            ..*frames
        })
    }

    /// Plays the part between two frames in another number of steps, and moves what comes after it. Keys go along.
    pub fn with_range_retimed(&self, first: usize, last: usize, length: usize) -> Result<Retimed> {
        let end = self.frames.last();
        let last = last.min(end);
        if last <= first || length < 1 {
            return Err(Error::invalid_operation(
                "A range retime needs a range of at least one frame and a length of at least one.",
            ));
        }
        let span = last - first;
        check_size(length, 1)?;
        let old_at = |new: usize| {
            if new <= first {
                new as f32
            } else if new <= first + length {
                first as f32 + (new - first) as f32 * span as f32 / length as f32
            } else {
                (new - length + span) as f32
            }
        };
        let new_at = |old: i32| {
            let (start, moved) = (first as i32, length as i32 - span as i32);
            if old <= start {
                old
            } else if old <= last as i32 {
                (first as f32 + (old - start) as f32 * length as f32 / span as f32).round_ties_even() as i32
            } else {
                old.saturating_add(moved)
            }
        };
        self.with_times(
            end + 1 + length - span,
            old_at,
            |frame| Some(new_at(frame)),
            &[[0, 0], [first, first], [last, first + length], [end + 1, end + 1 + length - span]],
        )
    }

    /// Stays at a frame for some more, and moves what comes after it.
    pub fn with_frame_held(&self, at: usize, count: usize) -> Result<Retimed> {
        let end = self.frames.last();
        let at = at.min(end);
        if count < 1 {
            return Err(Error::invalid_operation("Hold at least one frame."));
        }
        check_size(count, 1)?;
        let old_at = |new: usize| (if new <= at { new } else { new.saturating_sub(count).max(at) }) as f32;
        let new_at = |old: i32| if old <= at as i32 { old } else { old.saturating_add(count as i32) };
        // Events of the frame stay, those of the next one move
        let points: &[_] = if at < end {
            &[[0, 0], [at, at], [at + 1, at + 1 + count], [end + 1, end + 1 + count]]
        } else {
            &[[0, 0], [end, end]]
        };
        self.with_times(end + 1 + count, old_at, |frame| Some(new_at(frame)), points)
    }

    /// Takes out the frames from one to another, both included. There has to be one before and one after them. Their keys go too, and
    /// their events come to the frame after them.
    pub fn without_frames(&self, first: usize, last: usize) -> Result<Retimed> {
        let end = self.frames.last();
        if first < 1 || last < first || last >= end {
            return Err(Error::invalid_operation(
                "Removed frames need a frame before and after them; remove from an end with Trim.",
            ));
        }
        let removed = last - first + 1;
        let old_at = |new: usize| (if new < first { new } else { new + removed }) as f32;
        let new_at = |old: i32| {
            if old < first as i32 {
                Some(old)
            } else if old <= last as i32 {
                None
            } else {
                Some(old - removed as i32)
            }
        };
        self.with_times(
            end + 1 - removed,
            old_at,
            new_at,
            &[[0, 0], [first - 1, first - 1], [last + 1, first], [end + 1, end + 1 - removed]],
        )
    }

    /// `points` has old and new frames.
    fn with_times(
        &self,
        count: usize,
        old_at: impl Fn(usize) -> f32,
        new_at: impl Fn(i32) -> Option<i32>,
        points: &[[usize; 2]],
    ) -> Result<Retimed> {
        let frames = self.frames.resampled(count, old_at)?;
        let (mut merged_keys, mut kept_keys) = (0, 0);
        let clip = self.edited(|clip| {
            clip.frames = frames.into();
            for layer in clip.layers.iter_mut().filter(|layer| !layer.keys.is_empty()) {
                let layer: &mut OffsetLayer = Arc::make_mut(layer);
                merged_keys += move_keys(&mut layer.keys, &new_at);
                kept_keys += layer.key_count();
            }
        });
        let points = points.iter().map(|point| point.map(|frame| frame as f32 * self.frame_duration));
        Ok(Retimed {
            clip,
            events: TimeMap::new(points).unwrap_or_else(TimeMap::identity),
            merged_keys,
            dropped_keys: self.key_count() - kept_keys - merged_keys,
        })
    }
}

/// How many are gone because another one came to their frame.
fn move_keys(keys: &mut TrackKeys, new_at: impl Fn(i32) -> Option<i32>) -> usize {
    let mut merged = 0;
    for keys in keys.values_mut() {
        keys.retain_mut(|key| match new_at(key.frame) {
            Some(frame) => {
                key.frame = frame;
                true
            }
            None => false,
        });
        let count = keys.len();
        // The later one stays
        keys.reverse();
        keys.dedup_by_key(|key| key.frame);
        keys.reverse();
        merged += count - keys.len();
    }
    merged
}
