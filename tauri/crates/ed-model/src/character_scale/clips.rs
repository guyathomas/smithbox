//! Preserve masks, control points and quantization whenever the original byte
//! layout can be reproduced. A clip with a different layout goes through the
//! existing editor codec against its unscaled skeleton.
use super::havok::{mul, xyz, Group};
use sb_anim::{spline::layout, views::Animation, ClipFormat};
use sb_clip::editable::{ClipFrames, EditableClip};
use sb_contract::{AppError, Result};
use sb_havok::{HavokCompendium, HavokDocument, Items, Value};
use sb_resources::animation_data::{AnimationReader, SkeletonData};
use std::fmt::Display;
use std::sync::Arc;

pub fn failure(error: impl Display) -> AppError {
    AppError::invalid(error.to_string())
}

pub fn exact(doc: &mut HavokDocument, scale: f32) -> Result<bool> {
    let mut found = false;
    let mut updates = Vec::new();
    for (id, r) in doc.objects.iter() {
        match &*r.ty().identity {
            "hkaSplineCompressedAnimation" => {}
            "hkaInterleavedUncompressedAnimation" => {
                found = true;
                continue;
            }
            _ if r.ty().is_a("hkaAnimation") => return Ok(false),
            _ => continue,
        }
        let Some(Animation::Spline(view)) = Animation::of(&doc.objects, id) else { return Ok(false) };
        found = true;
        let mut blocks = layout::read(&view)?;
        let plain = layout::write(&blocks)?;
        if !view.data.starts_with(&plain.data)
            || view.data.len() - plain.data.len() > 16
            || view.block_offsets != plain.block_offsets
            || (view.float_track_count > 0 && view.float_block_offsets != plain.float_block_offsets)
        {
            return Ok(false);
        }
        for track in blocks.iter_mut().flat_map(|b| &mut b.transforms) {
            let p = &mut track.position;
            for value in p.static_values.iter_mut().chain(&mut p.min).chain(&mut p.max) {
                *value = mul(*value, scale);
            }
        }
        let scaled = layout::write(&blocks)?;
        if scaled.data.len() != plain.data.len() || scaled.block_offsets != plain.block_offsets {
            return Ok(false);
        }
        updates.push((id, scaled.data));
    }
    if !found {
        return Ok(false);
    }
    for (id, bytes) in updates {
        let missing = || AppError::invalid("Missing animation data.");
        let Some(Value::Array(a)) = doc.objects.get_mut(id).and_then(|r| r.get_mut("data")) else {
            return Err(missing());
        };
        let Items::U8(data) = &mut a.items else { return Err(missing()) };
        data.get_mut(..bytes.len()).ok_or_else(missing)?.copy_from_slice(&bytes);
    }
    Group::Clip.apply(&mut doc.objects, scale);
    Ok(true)
}

pub fn scaled(clip: &EditableClip, scale: f32) -> Result<EditableClip> {
    let frames = &clip.frames;
    let mut transforms = Vec::new();
    let mut floats = Vec::new();
    for f in 0..frames.count() {
        for t in frames.pose(f) {
            let mut next = *t;
            next.translation = xyz(t.translation, scale);
            transforms.push(next);
        }
        floats.extend_from_slice(frames.floats(f));
    }
    let root = frames.root_motion().map(|samples| {
        samples
            .iter()
            .map(|v| {
                let mut sample = *v;
                sample.x = mul(v.x, scale);
                sample.y = mul(v.y, scale);
                sample.z = mul(v.z, scale);
                sample
            })
            .collect()
    });
    Ok(clip.with_frames(ClipFrames::new(
        frames.count(),
        [frames.track_count(), frames.float_track_count()],
        transforms,
        floats,
        root,
    )?))
}

pub struct Scaled {
    pub data: Vec<u8>,
    /// None means the exact layout was retained.
    pub error_ratio: Option<f64>,
}

pub fn convert(
    reader: &AnimationReader,
    data: &[u8],
    types: Option<&Arc<HavokCompendium>>,
    skeleton: &SkeletonData,
    scale: f32,
) -> Result<Scaled> {
    let mut doc = reader.document(data, types).map_err(failure)?;
    if exact(&mut doc, scale)? {
        return Ok(Scaled { data: doc.write()?, error_ratio: None });
    }
    let clip = EditableClip::read(reader, data, types, skeleton)
        .map_err(failure)?
        .ok_or_else(|| AppError::unsupported("This animation cannot be decoded."))?;
    let mut settings = sb_anim::spline::SplineEncodeSettings::for_character_clips();
    settings.position_tolerance *= scale;
    let (data, result) =
        scaled(&clip, scale)?.write(reader, data, types, ClipFormat::Auto, Some(settings)).map_err(failure)?;
    Ok(Scaled { data, error_ratio: Some(result.worst_error_ratio) })
}
