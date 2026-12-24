//! The frames of a clip without its keys, in a gzip stream: `SBAW`, the version, the length of a frame, the blend mode, how many
//! tracks, float tracks and frames there are, which bone and slot each track is for, the poses, the floats, the axes of the root
//! motion and its samples.

use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use sb_anim::QsTransform;
use sb_clip::editable::{ClipData, ClipFrames, EditableClip};
use sb_io::{Error, Reader, Result, Writer};
use sb_resources::animation_data::{BlendMode, SkeletonData};

const MAGIC: &str = "SBAW";
const VERSION: i32 = 1;
/// Of a transform: the translation, the rotation and the scale.
const TRANSFORM_SIZE: i64 = 40;

/// Fails if the tracks are for another skeleton.
pub fn read_base(data: &[u8], skeleton: &SkeletonData) -> Result<EditableClip> {
    let mut plain = Vec::new();
    GzDecoder::new(data).read_to_end(&mut plain)?;
    let r = &mut Reader::new(false, &plain);
    if r.read_ascii_len(4)? != MAGIC {
        return Err(Error::invalid_data("Not an Animation Editor base file."));
    }
    let version = r.read_i32()?;
    if version != VERSION {
        return Err(Error::invalid_data(format!("Base file version {version} isn't supported.")));
    }
    let frame_duration = r.read_f32()?;
    let blend_mode = BlendMode::from_hint(r.read_i32()?);
    let [tracks, float_tracks, count] = [r.read_i32()?, r.read_i32()?, r.read_i32()?];
    if count < 2 || tracks < 0 || float_tracks < 0 {
        return Err(Error::invalid_data("The base file's frame or track count is out of range."));
    }
    let track_to_bone = read_indices(r)?;
    let float_track_to_slot = read_indices(r)?;
    if track_to_bone.iter().any(|bone| usize::try_from(*bone).is_ok_and(|bone| bone >= skeleton.bones.len())) {
        return Err(Error::invalid_data("The base file's tracks are for another skeleton."));
    }

    let transforms = checked(r, i64::from(count) * i64::from(tracks), TRANSFORM_SIZE)?;
    let transforms = (0..transforms).map(|_| read_transform(r)).collect::<Result<Vec<_>>>()?;
    let floats = checked(r, i64::from(count) * i64::from(float_tracks), 4)?;
    let floats = r.read_f32s(floats)?;
    let (up, forward) = (r.read_vector4()?, r.read_vector4()?);
    let samples = i64::from(r.read_i32()?.max(0));
    let samples = checked(r, samples, 16)?;
    let samples = (0..samples).map(|_| r.read_vector4()).collect::<Result<Vec<_>>>()?;

    let shape = [tracks as usize, float_tracks as usize];
    let root_motion = (!samples.is_empty()).then_some(samples);
    let mut clip = ClipData::new(ClipFrames::new(count as usize, shape, transforms, floats, root_motion)?);
    clip.frame_duration = frame_duration;
    clip.blend_mode = blend_mode;
    clip.up = up;
    clip.forward = forward;
    clip.track_to_bone = track_to_bone.into();
    clip.float_track_to_slot = float_track_to_slot.into();
    Ok(clip.into())
}

pub fn write_base(clip: &EditableClip) -> Result<Vec<u8>> {
    let mut w = Writer::new(false);
    w.write_ascii(MAGIC, false);
    w.write_i32(VERSION);
    w.write_f32(clip.frame_duration);
    w.write_i32(match clip.blend_mode {
        BlendMode::Normal => 0,
        BlendMode::AdditiveParentSpace => 1,
        BlendMode::AdditiveChildSpace => 2,
    });
    for count in [clip.track_count(), clip.frames.float_track_count(), clip.frame_count()] {
        w.write_i32(count as i32);
    }
    for indices in [&clip.track_to_bone, &clip.float_track_to_slot] {
        w.write_i32(indices.len() as i32);
        w.write_i16s(indices);
    }
    for frame in 0..clip.frame_count() {
        for transform in clip.frames.pose(frame) {
            w.write_vector3(transform.translation);
            w.write_quaternion(transform.rotation);
            w.write_vector3(transform.scale);
        }
    }
    for frame in 0..clip.frame_count() {
        w.write_f32s(clip.frames.floats(frame));
    }
    w.write_vector4(clip.up);
    w.write_vector4(clip.forward);
    let samples = clip.frames.root_motion().unwrap_or_default();
    w.write_i32(samples.len() as i32);
    samples.iter().for_each(|sample| w.write_vector4(*sample));

    let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
    packed.write_all(&w.finish()?)?;
    Ok(packed.finish()?)
}

/// A count as one to make room for: a damaged file could ask for far more than it has.
fn checked(r: &Reader, count: i64, size: i64) -> Result<usize> {
    match count.checked_mul(size) {
        Some(bytes) if bytes <= r.length() - r.position() => Ok(count as usize),
        _ => Err(Error::invalid_data("The base file ends too early.")),
    }
}

fn read_indices(r: &mut Reader) -> Result<Vec<i16>> {
    let count = i64::from(r.read_i32()?.max(0));
    let count = checked(r, count, 2)?;
    r.read_i16s(count)
}

fn read_transform(r: &mut Reader) -> Result<QsTransform> {
    Ok(QsTransform { translation: r.read_vector3()?, rotation: r.read_quaternion()?, scale: r.read_vector3()? })
}
