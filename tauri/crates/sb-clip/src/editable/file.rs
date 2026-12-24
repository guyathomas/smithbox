//! Clips from and to HKX files.

use std::sync::Arc;

use sb_anim::spline::{ClipShape, SplineEncodeSettings};
use sb_anim::{edit, replace_clip, views, ClipFormat, ClipOptions, QsTransform, WrittenClip};
use sb_havok::HavokCompendium;
use sb_io::Error;
use sb_resources::animation_data::{AnimationReader, Clip, Frames, ReadError, RootMotion, SkeletonData, TrackBinding};

use super::retarget::float_slot;
use super::timing::check_size;
use super::{ClipData, ClipFrames, EditableClip};

impl EditableClip {
    /// The first clip of a file, compressed or not. `None` if it has none of a kind that can be decoded. `compendium` has the
    /// types of the files in a binder that has one.
    pub fn read(
        reader: &AnimationReader,
        data: &[u8],
        compendium: Option<&Arc<HavokCompendium>>,
        skeleton: &SkeletonData,
    ) -> Result<Option<Self>, ReadError> {
        let document = reader.document(data, compendium)?;
        let Some(clip) = reader.clip_of(&document, skeleton)? else { return Ok(None) };
        let Some(binding) = views::bindings(&document.objects).next() else { return Ok(None) };
        let Some(animation) = binding.animation.and_then(|id| views::Animation::of(&document.objects, id)) else {
            return Ok(None);
        };
        let count = |mapped: usize, own: i32| if mapped > 0 { mapped } else { own.max(0) as usize };
        let bones = binding.transform_track_to_bone_indices;
        let slots = binding.float_track_to_float_slot_indices;
        let shape =
            [count(bones.len(), animation.transform_track_count()), count(slots.len(), animation.float_track_count())];
        let frame_count = clip.frame_count.max(2);
        check_size(frame_count, shape[0].saturating_add(shape[1]))?;
        let frame_duration = if clip.frame_duration > 0.0 { clip.frame_duration } else { 1.0 / 30.0 };

        let float = |frame: usize, track: usize| {
            clip.sample_float(track, frame as f32).unwrap_or_else(|| {
                let slot = float_slot(slots, track).and_then(|slot| skeleton.float_slots.get(slot));
                slot.map_or(0.0, |slot| slot.reference)
            })
        };
        let each = |tracks: usize| (0..frame_count).flat_map(move |frame| (0..tracks).map(move |track| (frame, track)));
        let transforms = each(shape[0]).map(|(frame, track)| clip.sample(track, frame as f32)).collect();
        let floats = each(shape[1]).map(|(frame, track)| float(frame, track)).collect();
        let axes = views::reference_frames(&document.objects).next().map(|frame| (frame.up, frame.forward));
        let root_motion = clip
            .root_motion
            .as_ref()
            .map(|motion| (0..frame_count).map(|frame| motion.sample_raw(frame as f32 * frame_duration)).collect());
        let has_root_motion = root_motion.is_some();

        let mut data = ClipData::new(ClipFrames::new(frame_count, shape, transforms, floats, root_motion)?);
        data.frame_duration = frame_duration;
        data.blend_mode = clip.blend_mode;
        data.track_to_bone = bones.into();
        data.float_track_to_slot = slots.into();
        if let Some((up, forward)) = axes.filter(|_| has_root_motion) {
            data.up = up;
            data.forward = forward;
        }
        Ok(Some(data.into()))
    }

    /// Writes the clip with its keys into a file in place of the one it has, and gives the new file, which isn't compressed.
    /// All else in the file stays, also its root motion if the clip has none. `base` is usually the file that the clip was
    /// read from. Without `settings` a spline is made as those of the characters in the games.
    pub fn write(
        &self,
        reader: &AnimationReader,
        base: &[u8],
        compendium: Option<&Arc<HavokCompendium>>,
        format: ClipFormat,
        settings: Option<SplineEncodeSettings>,
    ) -> Result<(Vec<u8>, WrittenClip), ReadError> {
        if self.frame_count() < 2 {
            return Err(Error::invalid_operation("A clip needs at least two frames.").into());
        }
        let clip = self.baked();
        let frames = &*clip.frames;
        let mut document = reader.document(base, compendium)?;
        let shape = ClipShape {
            frame_count: frames.count,
            track_count: frames.tracks,
            float_count: frames.float_tracks,
            frame_duration: clip.frame_duration,
        };
        let options = ClipOptions {
            format,
            settings: settings.unwrap_or_else(SplineEncodeSettings::for_character_clips),
            reference_frame: frames.root_motion().map(|motion| edit::ReferenceFrameContent {
                up: clip.up,
                forward: clip.forward,
                duration: clip.duration(),
                samples: motion.to_vec(),
            }),
        };
        let sample = |track: usize, frame: f32| -> QsTransform { frames.sample(track, frame) };
        let written = replace_clip(
            &mut document,
            None,
            shape,
            sample,
            |track, frame| frames.sample_float(track, frame),
            options,
        )?;
        Ok((document.write()?, written))
    }

    /// The clip with its keys as one that can be played.
    pub fn to_playback(&self, skeleton: &SkeletonData) -> Clip {
        let clip = self.baked();
        let frames = &*clip.frames;
        // Without tracks there would be no clip
        let (transforms, track_count) = match frames.tracks {
            0 => (vec![QsTransform::IDENTITY; frames.count], 1),
            tracks => (frames.transforms.clone(), tracks),
        };
        let binding = TrackBinding {
            bones: if frames.tracks == 0 { &[-1] } else { &clip.track_to_bone },
            float_slots: &clip.float_track_to_slot,
            blend_mode: clip.blend_mode,
        };
        let content =
            Frames { transforms, track_count, floats: frames.floats.clone(), float_track_count: frames.float_tracks };
        let mut playback = Clip::from_frames(content, clip.duration(), &binding, skeleton)
            .expect("there is a whole frame with at least one track");
        playback.root_motion =
            frames.root_motion().map(|motion| RootMotion::new(motion.to_vec(), clip.duration(), clip.up.xyz()));
        playback
    }
}
