//! Changing the length of a cut.
//!
//! What ends with the cut in the games' files still does so after it: with a new last frame every such thing moves by the
//! difference. That way it doesn't matter that a clip has one frame more than the cut in Sekiro and Dark Souls III.

use std::collections::HashSet;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_anim::spline::ClipShape;
use sb_anim::views::Animation;
use sb_anim::{edit, replace_clip, ClipFormat, ClipOptions};
use sb_contract::{AppError, Result, TaskContext};
use sb_resources::animation_data::AnimationReader;
use sb_scripts::mqb::{self, Point, PointValue, Transform};

use super::camera::CameraKeys;
use super::content::{is_in_folder, Content, Cut, Event};
use super::events::{gone, set_duration};
use super::paths::cut_folder;
use super::resource_types::ANIMATION;

/// What the clips of a cut do with its new length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthMode {
    /// They keep their speed, and their last pose in a longer cut.
    Hold,
    /// They keep their speed, and start again in a longer cut.
    Loop,
    /// They change their speed, and the events and keys move with them.
    Stretch,
}

/// What a change of the length does to the events and keys.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LengthPreview {
    pub old_last: i32,
    pub new_last: i32,
    /// How many events end with the cut and follow its end.
    pub extended: usize,
    /// The ids of events that end earlier.
    pub trimmed: Vec<u32>,
    /// The ids of events that would start after the end, and are gone.
    pub removed: Vec<u32>,
    /// Keys and points after the new end of their event.
    pub keys_dropped: usize,
    pub camera_keys_dropped: usize,
}

/// What happened to the Havok files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LengthReport {
    /// What couldn't be changed and why. It has its old length.
    pub problems: Vec<String>,
    pub written: Vec<String>,
}

/// The folders of the animations that the events of a cut are of.
fn folders(content: &Content, cut: &Cut) -> Vec<String> {
    let mut folders = Vec::new();
    for resource in cut.events().filter_map(|event| content.resource_of(event)) {
        let folder = || cut_folder(resource.data.path.as_deref()?);
        if let Some(folder) = folder().filter(|folder| resource.kind() == ANIMATION && !folders.contains(folder)) {
            folders.push(folder);
        }
    }
    folders
}

/// Sets the last frame of a cut and moves its events and the keys of its cameras, but leaves the Havok files. On a copy it is a
/// preview.
pub fn set_length(content: &mut Content, cut: u32, new_last: i32, mode: LengthMode) -> Result<LengthPreview> {
    if new_last < 1 {
        return Err(AppError::invalid("A cut needs at least 2 frames."));
    }
    let folders = folders(content, content.cut(cut).ok_or_else(gone)?);
    let source = content.cut_mut(cut).ok_or_else(gone)?;
    let mut preview = change_events(source, new_last, mode);
    let old_last = preview.old_last;
    let changes = |id: &str| folders.iter().any(|folder| is_in_folder(id, folder));
    let cameras: Vec<_> = content.cameras.iter().filter(|(id, _)| changes(id)).collect();
    let cameras: Vec<_> = cameras.into_iter().map(|(id, keys)| (id.to_owned(), keys.clone())).collect();
    for (id, keys) in cameras {
        let new = change_keys(&keys, old_last, new_last, mode);
        if mode != LengthMode::Stretch {
            preview.camera_keys_dropped += keys.keys().len() - new.keys().len();
        }
        if new != *keys {
            Arc::make_mut(&mut content.cameras).set(&id, Some(Arc::new(new)));
        }
    }
    Ok(preview)
}

/// Changes the length of a cut with everything in it. The clips are encoded again, which can take a while.
pub fn change_length(
    content: &mut Content,
    cut: u32,
    new_last: i32,
    mode: LengthMode,
    reader: &AnimationReader,
    cx: Option<&TaskContext>,
) -> Result<(LengthPreview, LengthReport)> {
    let folders = folders(content, content.cut(cut).ok_or_else(gone)?);
    let resample = Resample { reader, new_last, mode, fps: content.framerate(), old_last: 0 };
    let preview = set_length(content, cut, new_last, mode)?;
    let resample = Resample { old_last: preview.old_last, ..resample };
    let mut report = LengthReport::default();
    let is_changed = |key: &str| folders.iter().any(|folder| is_in_folder(key, folder));
    let files: Vec<_> = content.havok.iter().filter(|(key, _)| is_changed(key)).collect();
    let mut new = IndexMap::new();
    for (key, file) in files {
        if let Some(cx) = cx {
            cx.check()?;
        }
        let working: Arc<[u8]> = resample.run(&file.working, key, &mut report, true)?.into();
        let base = match file.base == file.working {
            true => working.clone(),
            false => resample.run(&file.base, &format!("{key} (base)"), &mut report, false)?.into(),
        };
        new.insert(key.clone(), super::content::HavokFile { working, base, has_own_base: true, ..file.clone() });
    }
    if !new.is_empty() {
        Arc::make_mut(&mut content.havok).extend(new);
    }
    Ok((preview, report))
}

fn scale(frame: f32, old_last: i32, new_last: i32) -> f32 {
    if old_last <= 0 {
        frame
    } else {
        frame * new_last as f32 / old_last as f32
    }
}

fn scale_frame(frame: i32, old_last: i32, new_last: i32) -> i32 {
    scale(frame as f32, old_last, new_last).round_ties_even() as i32
}

fn change_events(cut: &mut Cut, new_last: i32, mode: LengthMode) -> LengthPreview {
    let old_last = cut.duration;
    let mut preview = LengthPreview { old_last, new_last, ..Default::default() };
    for timeline in &mut cut.timelines {
        let timeline = Arc::make_mut(timeline);
        // The parameters of a timeline with one event go with that
        let mut shared = if timeline.events.len() == 1 { Some(&mut timeline.parameters) } else { None };
        timeline.events.retain_mut(|event| {
            let shared = shared.as_deref_mut();
            change_event(event, shared, (old_last, new_last), mode, &mut preview)
        });
    }
    cut.duration = new_last;
    preview
}

/// `false` for an event that is after the end of the cut now.
fn change_event(
    event: &mut Arc<Event>,
    shared: Option<&mut Vec<mqb::Parameter>>,
    (old_last, new_last): (i32, i32),
    mode: LengthMode,
    preview: &mut LengthPreview,
) -> bool {
    let id = event.id;
    let (start, old_duration) = (event.data.start_frame, event.data.duration);
    let end = start.saturating_add(old_duration);
    let ends_with_cut = end == old_last.saturating_add(1);
    if mode == LengthMode::Stretch {
        let new_start = scale_frame(start, old_last, new_last);
        let new_end = match ends_with_cut {
            true => new_last.saturating_add(1),
            false => scale_frame(end, old_last, new_last).max(new_start.saturating_add(1)),
        };
        preview.extended += usize::from(ends_with_cut);
        let data = &mut Arc::make_mut(event).data;
        data.start_frame = new_start;
        set_duration(data, new_end.saturating_sub(new_start));
        for key in &mut data.transforms {
            key.frame = scale(start as f32 + key.frame, old_last, new_last) - new_start as f32;
        }
        for points in point_lists(data, shared) {
            for point in points {
                let frame = scale_frame(start.saturating_add(point.unk08), old_last, new_last);
                point.unk08 = frame.saturating_sub(new_start);
            }
        }
        return true;
    }

    let longer_by = new_last.saturating_sub(old_last);
    if start > old_last {
        // The games have some after the end. They keep their distance from it
        Arc::make_mut(event).data.start_frame = start.saturating_add(longer_by);
        return true;
    }
    if start > new_last {
        preview.removed.push(id);
        return false;
    }
    let new_duration = if end > old_last {
        // Also those that go on after it, such as sounds
        preview.extended += 1;
        old_duration.saturating_add(longer_by)
    } else if end > new_last.saturating_add(1) {
        preview.trimmed.push(id);
        new_last + 1 - start
    } else {
        return true;
    };
    if new_duration != old_duration {
        let data = &mut Arc::make_mut(event).data;
        set_duration(data, new_duration);
        preview.keys_dropped += fit(&mut data.transforms, old_duration, new_duration);
        for points in point_lists(data, shared) {
            preview.keys_dropped += fit(points, old_duration, new_duration);
        }
    }
    true
}

/// The points of all sequences of an event.
fn point_lists<'a>(
    event: &'a mut mqb::Event,
    shared: Option<&'a mut Vec<mqb::Parameter>>,
) -> impl Iterator<Item = &'a mut Vec<Point>> {
    let parameters = event.parameters.iter_mut().chain(shared.into_iter().flatten());
    parameters.flat_map(|parameter| &mut parameter.sequences).map(|sequence| &mut sequence.points)
}

/// Something at a frame, counted from the start of its event.
trait Key: Clone {
    fn frame(&self) -> f32;
    fn at(&self, frame: f32) -> Self;
    fn between(&self, next: &Self, frame: f32) -> Self;
}

impl Key for Transform {
    fn frame(&self) -> f32 {
        self.frame
    }

    fn at(&self, frame: f32) -> Self {
        Self { frame, ..self.clone() }
    }

    fn between(&self, next: &Self, frame: f32) -> Self {
        let amount = (frame - self.frame) / (next.frame - self.frame);
        Self {
            frame,
            translation: self.translation.lerp(next.translation, amount),
            unk10: self.unk10.lerp(next.unk10, amount),
            unk1c: self.unk1c.lerp(next.unk1c, amount),
            rotation: self.rotation.lerp(next.rotation, amount),
            unk34: self.unk34.lerp(next.unk34, amount),
            unk40: self.unk40.lerp(next.unk40, amount),
            scale: self.scale.lerp(next.scale, amount),
            unk58: self.unk58.lerp(next.unk58, amount),
            unk64: self.unk64.lerp(next.unk64, amount),
        }
    }
}

impl Key for Point {
    fn frame(&self) -> f32 {
        self.unk08 as f32
    }

    fn at(&self, frame: f32) -> Self {
        Self { unk08: frame as i32, ..self.clone() }
    }

    fn between(&self, next: &Self, frame: f32) -> Self {
        let mut point = self.at(frame);
        if let (PointValue::Float(a), PointValue::Float(b)) = (self.value, next.value) {
            let amount = (frame - self.frame()) / (next.frame() - self.frame());
            point.value = PointValue::Float(a + (b - a) * amount);
        }
        point
    }
}

/// Fits the keys of an event to its new duration. The answer is how many are gone.
///
/// If the last key is at the end of the event or after it, a longer event gets a copy of it as far after the new end, and a
/// shorter one ends with a key there. So making it longer and then shorter again gives the same keys.
fn fit<K: Key>(keys: &mut Vec<K>, old_duration: i32, new_duration: i32) -> usize {
    keys.sort_by(|a, b| a.frame().total_cmp(&b.frame()));
    let Some(last) = keys.last() else { return 0 };
    let old_end = (old_duration - 1) as f32;
    let over = (last.frame() - old_end).max(0.0);
    if new_duration > old_duration {
        if last.frame() >= old_end {
            keys.push(last.at(last.frame() + (new_duration - old_duration) as f32));
        }
        return 0;
    }
    let limit = (new_duration - 1) as f32 + over;
    let kept = keys.partition_point(|key| key.frame() <= limit);
    if kept == keys.len() {
        return 0;
    }
    let dropped: Vec<_> = keys.drain(kept..).collect();
    match keys.last() {
        None => keys.push(dropped[0].at(limit)),
        Some(before) if before.frame() < limit => keys.push(before.between(&dropped[0], limit)),
        Some(_) => {}
    }
    dropped.len()
}

/// The keys of a camera in a cut with a new length.
fn change_keys(keys: &CameraKeys, old_last: i32, new_last: i32, mode: LengthMode) -> CameraKeys {
    let mut list = keys.keys().to_vec();
    match mode {
        LengthMode::Stretch => list.iter_mut().for_each(|key| key.frame = scale_frame(key.frame, old_last, new_last)),
        _ => list.retain(|key| key.frame <= new_last),
    }
    CameraKeys::new(keys.mode, keys.format, list)
}

struct Resample<'a> {
    reader: &'a AnimationReader,
    old_last: i32,
    new_last: i32,
    fps: f32,
    mode: LengthMode,
}

impl Resample<'_> {
    /// The Havok file with every clip as long as the cut is now. `place` is what the report calls the file.
    fn run(&self, data: &[u8], place: &str, report: &mut LengthReport, tells_written: bool) -> Result<Vec<u8>> {
        let scene = self.reader.scene(data, None)?;
        let mut document = self.reader.document(data, None)?;
        let mut bindings = Vec::new();
        for binding in edit::container_bindings(&document)? {
            let animation = binding.animation.and_then(|id| Animation::of(&document.objects, id));
            if binding.animation.is_some() {
                let counts = animation.map(|animation| {
                    let count = |count: i32| count.max(0) as usize;
                    let is_interleaved = matches!(animation, Animation::Interleaved(_));
                    (count(animation.transform_track_count()), count(animation.float_track_count()), is_interleaved)
                });
                bindings.push((binding.original_skeleton_name.map(str::to_owned), counts));
            }
        }

        let mut seen = HashSet::new();
        for (name, counts) in bindings {
            let track = scene.iter().find(|track| Some(&track.skeleton.name) == name.as_ref());
            let clip = track.and_then(|track| Some((&track.skeleton, track.clip.as_ref()?)));
            let (Some(name), Some((skeleton, clip)), Some((track_count, float_count, is_interleaved))) =
                (name.as_deref(), clip, counts)
            else {
                let name = name.as_deref().unwrap_or("(unnamed)");
                let problem = format!("{place}: {name} has no skeleton or readable clip, left at its old length");
                report.problems.push(problem);
                continue;
            };
            // Only the first one of a name can be read and written
            if !seen.insert(name.to_owned()) {
                let problem =
                    format!("{place}: a second {name} binding (sharing its skeleton name) left at its old length");
                report.problems.push(problem);
                continue;
            }

            let delta = (self.new_last - self.old_last) as f32;
            let old_frames = clip.frame_count.max(1);
            let old_time = clip.frame_duration;
            // Something that doesn't move has two frames, however long the cut is
            let is_still = old_frames == 2 && old_time > 1.5 / self.fps;
            let (frame_count, frame_duration) = if is_still {
                let stretched = self.mode == LengthMode::Stretch && self.old_last > 0;
                let time = match stretched {
                    true => old_time * self.new_last as f32 / self.old_last as f32,
                    false => old_time + delta / self.fps,
                };
                (2, time.max(1.0 / self.fps))
            } else {
                let more = (delta * (1.0 / old_time) / self.fps).round_ties_even() as i64;
                ((old_frames as i64).saturating_add(more).max(2) as usize, old_time)
            };
            let (old_end, new_end) = ((old_frames - 1) as f32, (frame_count - 1) as f32);
            let old_frame = |frame: f32| match self.mode {
                _ if is_still => frame,
                LengthMode::Loop => frame % old_frames as f32,
                LengthMode::Stretch => frame * old_end / new_end,
                LengthMode::Hold => frame.min(old_end),
            };
            // For a track that has no value at a frame
            let mut reference = vec![0.0; float_count];
            for (slot, track) in clip.float_slot_tracks().enumerate() {
                if let Some(value) = track.and_then(|track| reference.get_mut(track)) {
                    *value = skeleton.float_slots[slot].reference;
                }
            }

            let shape = ClipShape { frame_count, track_count, float_count, frame_duration };
            let format = if is_interleaved { ClipFormat::Interleaved } else { ClipFormat::Auto };
            let transform = |track: usize, frame: f32| clip.sample(track, old_frame(frame));
            let float =
                |track: usize, frame: f32| clip.sample_float(track, old_frame(frame)).unwrap_or(reference[track]);
            let options = ClipOptions { format, ..Default::default() };
            match replace_clip(&mut document, Some(name), shape, transform, float, options) {
                Ok(new) if tells_written => {
                    let still = if is_still { " (still)" } else { "" };
                    let (format, size) = (new.format, new.data_bytes);
                    let frames = format!("{old_frames} -> {frame_count} frames{still}");
                    report.written.push(format!("{place}: {name} {frames}, {format:?} {size} bytes"));
                }
                Ok(_) => {}
                Err(error) => {
                    let problem = format!("{place}: {name} couldn't be written ({error}), left at its old length");
                    report.problems.push(problem);
                }
            }
        }
        Ok(document.write()?)
    }
}
