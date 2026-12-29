//! Resample steps onto the first animation's binding. A bone or float
//! absent in another step falls back to the skeleton. Blending follows
//! the outgoing clip past its chosen cut, while root motion stops there.
use sb_anim::{
    edit::ReferenceFrameContent,
    replace_clip,
    spline::{ClipShape, SplineEncodeSettings},
    views, ClipOptions, WrittenClip,
};
use sb_contract::{AppError, Result};
use sb_havok::HavokDocument;
use sb_io::{Matrix4x4, Vector4};
use sb_resources::animation_data::{Clip, QsTransform, SkeletonData};
use sb_scripts::tae::{Animation, Event, EventGroup};
use std::{collections::HashMap, sync::Arc};

pub struct Segment {
    pub animation: Animation,
    pub clip: Arc<Clip>,
    pub start: f32,
    pub end: f32,
    pub blend: f32,
}

impl Segment {
    fn length(&self) -> f32 {
        (self.end - self.start).max(0.)
    }
    fn duration(&self) -> f32 {
        if self.clip.frame_duration > 0. {
            self.clip.frame_duration
        } else {
            1. / 30.
        }
    }
    fn frame(&self, time: f32) -> f32 {
        (time / self.duration()).clamp(0., self.clip.frame_count.saturating_sub(1) as f32)
    }
    fn relative(&self, time: f32) -> (Matrix4x4, f32) {
        let Some(root) = &self.clip.root_motion else { return (Matrix4x4::IDENTITY, 0.) };
        let start = root.sample_raw(self.start);
        let at = root.sample_raw(time);
        let matrix =
            |value: Vector4| Matrix4x4::from_axis_angle(root.up(), value.w) * Matrix4x4::from_translation(value.xyz());
        let movement = matrix(at);
        (matrix(start).invert().map_or(movement, |inverse| movement * inverse), at.w - start.w)
    }
}

pub struct Baked {
    pub bytes: Vec<u8>,
    pub frames: usize,
    pub has_root: bool,
    pub written: WrittenClip,
}

struct Timeline<'a> {
    steps: &'a [Segment],
    offsets: Vec<f32>,
    total: f32,
    frame_duration: f32,
    frames: usize,
}

impl<'a> Timeline<'a> {
    fn new(steps: &'a [Segment]) -> Result<Self> {
        let first = steps.first().ok_or_else(|| AppError::invalid("The combo has no steps."))?;
        let frame_duration = first.duration();
        let mut total = 0.;
        let offsets = steps
            .iter()
            .map(|step| {
                let offset = total;
                total += step.length();
                offset
            })
            .collect();
        if total <= 0. || !total.is_finite() || !frame_duration.is_finite() {
            return Err(AppError::invalid("The combo plays for no time."));
        }
        let frames = ((total / frame_duration).round_ties_even() as usize).saturating_add(1).max(2);
        Ok(Self { steps, offsets, total, frame_duration, frames })
    }

    fn locate(&self, frame: f32) -> (usize, f32) {
        let time = (frame * self.frame_duration).clamp(0., self.total);
        let i = self.offsets.partition_point(|&start| start <= time).saturating_sub(1);
        (i, time - self.offsets[i])
    }

    fn sample<T>(&self, frame: f32, at: impl Fn(&Segment, f32) -> T, blend: impl Fn(T, T, f32) -> T) -> T {
        let (index, elapsed) = self.locate(frame);
        let step = &self.steps[index];
        let current = at(step, step.start + elapsed);
        if index == 0 || step.blend <= elapsed {
            return current;
        }
        let prior = &self.steps[index - 1];
        let before = at(prior, (prior.end + elapsed).min(prior.clip.duration));
        blend(current, before, 1. - elapsed / step.blend)
    }

    fn root(&self, document: &HavokDocument) -> Option<ReferenceFrameContent> {
        let up = self.steps.iter().find_map(|s| s.clip.root_motion.as_ref())?.up();
        let forward =
            views::reference_frames(&document.objects).next().map_or(Vector4::new(0., 0., 1., 0.), |f| f.forward);
        let mut carry = vec![];
        let mut place = Matrix4x4::IDENTITY;
        let mut turn = 0.;
        for step in self.steps {
            carry.push((place, turn));
            let (delta, yaw) = step.relative(step.end);
            place = delta * place;
            turn += yaw;
        }
        let samples = (0..self.frames)
            .map(|f| {
                let time = (f as f32 * self.frame_duration).clamp(0., self.total);
                let (index, _) = self.locate(f as f32);
                let step = &self.steps[index];
                let (relative, turn) = step.relative(step.start + time - self.offsets[index]);
                (relative * carry[index].0).translation().extend(carry[index].1 + turn)
            })
            .collect();
        Some(ReferenceFrameContent {
            up: up.extend(0.),
            forward,
            duration: (self.frames - 1) as f32 * self.frame_duration,
            samples,
        })
    }
}

fn mapped(indices: &[i16], track: usize) -> Option<usize> {
    if indices.is_empty() {
        Some(track)
    } else {
        usize::try_from(*indices.get(track)?).ok()
    }
}

pub fn encode(mut document: HavokDocument, skeleton: &SkeletonData, steps: &[Segment]) -> Result<Baked> {
    let timeline = Timeline::new(steps)?;
    let binding = views::bindings(&document.objects)
        .next()
        .ok_or_else(|| AppError::invalid("The first step's file has no animation binding."))?;
    let anim = binding
        .animation
        .and_then(|id| views::Animation::of(&document.objects, id))
        .ok_or_else(|| AppError::invalid("The first step's file has no animation."))?;
    let bones = binding.transform_track_to_bone_indices.to_vec();
    let slots = binding.float_track_to_float_slot_indices.to_vec();
    let count = |mapped: usize, own: i32| if mapped == 0 { own.max(0) as usize } else { mapped };
    let shape = ClipShape {
        frame_count: timeline.frames,
        frame_duration: timeline.frame_duration,
        track_count: count(bones.len(), anim.transform_track_count()),
        float_count: count(slots.len(), anim.float_track_count()),
    };
    // Use the same checked allocation bound as sb-clip's editable frames.
    if shape.frame_count.saturating_mul(shape.track_count.saturating_add(shape.float_count).max(1)) > 1 << 24 {
        return Err(AppError::invalid("The combo has too many frames or tracks."));
    }
    let transform = |track: usize, frame: f32| {
        let Some(bone) = mapped(&bones, track) else { return steps[0].clip.sample(track, 0.) };
        timeline.sample(
            frame,
            |step, time| match step.clip.track_of(bone) {
                Some(i) => step.clip.sample(i, step.frame(time)),
                None => skeleton.bones.get(bone).map_or(QsTransform::IDENTITY, |v| v.reference_pose),
            },
            |a, b, t| QsTransform {
                translation: a.translation.lerp(b.translation, t),
                rotation: a.rotation.slerp(b.rotation, t),
                scale: a.scale.lerp(b.scale, t),
            },
        )
    };
    let float = |track: usize, frame: f32| {
        let Some(slot) = mapped(&slots, track) else { return 0. };
        timeline.sample(
            frame,
            |step, time| step.clip.sample_slot(skeleton, slot, step.frame(time)),
            |a, b, t| a + (b - a) * t,
        )
    };
    let reference_frame = timeline.root(&document);
    let has_root = reference_frame.is_some();
    let options =
        ClipOptions { settings: SplineEncodeSettings::for_character_clips(), reference_frame, ..Default::default() };
    let written = replace_clip(&mut document, None, shape, transform, float, options)?;
    Ok(Baked { bytes: document.write()?, frames: timeline.frames, has_root, written })
}

/// Retain the tail of the last step. Earlier infinite events become
/// finite cuts, and each source group gets a fresh identity per step.
pub fn animation(id: i64, name: String, steps: &[Segment]) -> Animation {
    let mut result = Animation::new(id, Default::default(), name);
    let mut offset = 0.;
    for (i, step) in steps.iter().enumerate() {
        let last = i + 1 == steps.len();
        let mut groups = HashMap::new();
        let mut ordered = step.animation.events.iter().collect::<Vec<_>>();
        ordered.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
        for event in ordered {
            let start = event.start_time;
            let end = event.stored_end_time();
            if start >= step.end && !(last && start == step.end) {
                continue;
            }
            if end <= step.start && !(end == start && start >= step.start) {
                continue;
            }
            let at = offset + start.max(step.start) - step.start;
            let to = if !last {
                offset + end.min(step.end) - step.start
            } else if event.is_infinite_end() {
                event.end_time
            } else {
                offset + end - step.start
            };
            // A real 100s cut and the infinite marker have the same in-memory
            // value. Preserve the distinction when copying across long combos.
            let infinite = last && event.is_infinite_end();
            let end_time = if infinite { Event::INFINITE_END } else { to.max(at) };
            let mut copy = Event::new(at, end_time, event.event_type, event.unk04, event.parameter_bytes.clone());
            copy.read_end_time_as_placeholder_value = !infinite && copy.end_time == Event::INFINITE_END;
            if let Some(group) = event.group.and_then(|index| Some((index, step.animation.event_groups.get(index)?))) {
                let (index, source) = group;
                copy.group = Some(*groups.entry(index).or_insert_with(|| {
                    let n = result.event_groups.len();
                    result.event_groups.push(EventGroup { read_order: vec![], ..source.clone() });
                    n
                }));
            }
            result.events.push(copy)
        }
        offset += step.length();
    }
    result
}
