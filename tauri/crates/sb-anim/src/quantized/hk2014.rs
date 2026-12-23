//! hkaQuantizedAnimation, from Havok 2014 on: the cutscenes of Dark Souls 3 and Sekiro.
//!
//! ```text
//! header (0x28 bytes, u16 unless noted)
//!   0x00 header size (where frame 0 starts)   0x02 transform tracks   0x04 float tracks   0x06 frames
//!   0x08 f32 duration
//!   0x0C static scalars   0x0E static rotations   0x10 (0)   0x12 static floats
//!   0x14 dynamic scalars  0x16 dynamic rotations  0x18 (0)   0x1A dynamic floats
//!   0x1C frame stride     0x1E..0x26 the ends of sections 0-4 (section 5 ends at the header size)
//! section 0  one byte per transform track (0xFF), to 2 bytes
//! section 1  u16 indices of the static scalars, rotations, floats
//! section 2  u16 indices of the dynamic scalars, rotations, floats, to 16
//! section 3  static values: f32 per scalar, 48-bit quaternion per rotation, f32 per float, to 16
//! section 4  f32 minimum per dynamic scalar, to 16, then per dynamic float, to 16
//! section 5  f32 step per dynamic scalar, to 16, then per dynamic float, to 16
//! frames     u16 per dynamic scalar, 48-bit quaternion per dynamic rotation, u16 per dynamic float, to 16
//! ```
//!
//! A scalar's index is a float of the track's hkQsTransform (track * 12, + 0 to 2 for the translation, 4 to 7 for the
//! rotation, 8 to 10 for the scale), a rotation's index is that of four floats (track * 3 + 1), a float's index is its
//! float track. A dynamic value is minimum + u16 * step. What no index names stays as in the reference pose.

use super::{bytes_at, check_size, f32_at, u16_at, Poses};
use crate::transform::insert;
use crate::QsTransform;
use sb_io::{Error, Quaternion, Result, Vector3};

const HEADER_SIZE: usize = 0x28;

/// What the start of the data says about the rest of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Header {
    /// Where the first frame starts.
    pub data_start: u16,
    pub transform_tracks: u16,
    pub float_tracks: u16,
    pub frames: u16,
    pub duration: f32,
    pub static_scalars: u16,
    pub static_rotations: u16,
    pub static_floats: u16,
    pub dynamic_scalars: u16,
    pub dynamic_rotations: u16,
    pub dynamic_floats: u16,
    /// The size of a frame.
    pub stride: u16,
    /// The ends of sections 0 to 4.
    pub section_ends: [u16; 5],
}

impl Header {
    /// Fails if the data is shorter than a header.
    pub fn read(data: &[u8]) -> Result<Self> {
        if data.len() < HEADER_SIZE {
            return Err(Error::invalid_data("hkaQuantizedAnimation data is shorter than its header."));
        }
        let u16 = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
        Ok(Self {
            data_start: u16(0x00),
            transform_tracks: u16(0x02),
            float_tracks: u16(0x04),
            frames: u16(0x06),
            duration: f32_at(data, 0x08)?,
            static_scalars: u16(0x0C),
            static_rotations: u16(0x0E),
            static_floats: u16(0x12),
            dynamic_scalars: u16(0x14),
            dynamic_rotations: u16(0x16),
            dynamic_floats: u16(0x1A),
            stride: u16(0x1C),
            section_ends: std::array::from_fn(|i| u16(0x1E + i * 2)),
        })
    }
}

/// Every frame. The reference pose is asked for once for each transform track, in order.
pub fn decode(data: &[u8], mut reference_pose: impl FnMut(usize) -> QsTransform) -> Result<Poses> {
    let header = Header::read(data)?;
    let tracks = usize::from(header.transform_tracks);
    let float_tracks = usize::from(header.float_tracks);
    let frames = usize::from(header.frames);
    let [scalars, rotations, floats] =
        [header.dynamic_scalars, header.dynamic_rotations, header.dynamic_floats].map(usize::from);
    check_size(frames, tracks * 12 + float_tracks + scalars + rotations + floats)?;

    // What every frame starts from: the reference pose with the static values over it
    let mut base: Vec<f32> = (0..tracks).flat_map(|track| to_floats(reference_pose(track))).collect();
    let mut base_floats = vec![0.0; float_tracks];
    let [indices, dynamic_indices, static_values, minimums, steps] = header.section_ends.map(i64::from);
    let (mut index, mut value) = (indices, static_values);
    for _ in 0..header.static_scalars {
        set_scalar(&mut base, u16_at(data, index)?, f32_at(data, value)?);
        (index, value) = (index + 2, value + 4);
    }
    for _ in 0..header.static_rotations {
        set_rotation(&mut base, u16_at(data, index)?, quat48(bytes_at(data, value)?));
        (index, value) = (index + 2, value + 6);
    }
    for _ in 0..header.static_floats {
        if let Some(float) = base_floats.get_mut(usize::from(u16_at(data, index)?)) {
            *float = f32_at(data, value)?;
        }
        (index, value) = (index + 2, value + 4);
    }

    let dynamic: Vec<u16> = (0..scalars + rotations + floats)
        .map(|i| u16_at(data, dynamic_indices + i as i64 * 2))
        .collect::<Result<_>>()?;
    let (scalar_indices, rest) = dynamic.split_at(scalars);
    let (rotation_indices, float_indices) = rest.split_at(rotations);
    let align = |position: i64| (position + 15) & !15;
    let float_minimums = align(minimums + scalars as i64 * 4);
    let float_steps = align(steps + scalars as i64 * 4);

    let mut result =
        Poses { transforms: Vec::with_capacity(frames * tracks), floats: Vec::with_capacity(frames * float_tracks) };
    // Every frame sets the same values, so the one before needs no clearing
    let mut pose = base;
    for frame in 0..frames {
        let mut at = i64::from(header.data_start) + frame as i64 * i64::from(header.stride);
        let value = |at, minimums, steps, i| -> Result<f32> {
            Ok(f32_at(data, minimums + i as i64 * 4)?
                + f32::from(u16_at(data, at)?) * f32_at(data, steps + i as i64 * 4)?)
        };
        for (i, &index) in scalar_indices.iter().enumerate() {
            set_scalar(&mut pose, index, value(at, minimums, steps, i)?);
            at += 2;
        }
        for &index in rotation_indices {
            set_rotation(&mut pose, index, quat48(bytes_at(data, at)?));
            at += 6;
        }
        result.transforms.extend(pose.as_chunks().0.iter().map(from_floats));

        let start = result.floats.len();
        result.floats.extend_from_slice(&base_floats);
        for (i, &index) in float_indices.iter().enumerate() {
            if let Some(float) = result.floats[start..].get_mut(usize::from(index)) {
                *float = value(at, float_minimums, float_steps, i)?;
            }
            at += 2;
        }
    }
    Ok(result)
}

fn set_scalar(pose: &mut [f32], index: u16, value: f32) {
    if let Some(slot) = pose.get_mut(usize::from(index)) {
        *slot = value;
    }
}

fn set_rotation(pose: &mut [f32], index: u16, rotation: Quaternion) {
    if let Some(slots) = pose.as_chunks_mut::<4>().0.get_mut(usize::from(index)) {
        *slots = [rotation.x, rotation.y, rotation.z, rotation.w];
    }
}

fn to_floats(transform: QsTransform) -> [f32; 12] {
    let QsTransform { translation: t, rotation: q, scale: s } = transform;
    [t.x, t.y, t.z, 0.0, q.x, q.y, q.z, q.w, s.x, s.y, s.z, 0.0]
}

fn from_floats(floats: &[f32; 12]) -> QsTransform {
    let mut rotation = Quaternion::new(floats[4], floats[5], floats[6], floats[7]);
    // Rotations are whole, but a scalar's index could name one component of them
    let length = rotation.length();
    if length > 1e-6 && (length - 1.0).abs() > 1e-4 {
        rotation = rotation.normalize();
    }
    QsTransform {
        translation: Vector3::new(floats[0], floats[1], floats[2]),
        rotation,
        scale: Vector3::new(floats[8], floats[9], floats[10]),
    }
}

/// Havok's THREECOMP48: three components of 15 bits. The largest one is left out and rebuilt from the length of 1. Its
/// number is in the top bits of the first two, and its sign in the top bit of the third.
fn quat48(bytes: [u8; 6]) -> Quaternion {
    let words = [[bytes[0], bytes[1]], [bytes[2], bytes[3]], [bytes[4], bytes[5]]].map(u16::from_le_bytes);
    let left_out = usize::from(((words[1] >> 14) & 2) | ((words[0] >> 15) & 1));
    let [a, b, c] = words.map(|word| (i32::from(word & 0x7FFF) - 0x3FFF) as f32 * 0.000043161);
    let rest = 1.0 - a * a - b * b - c * c;
    let sign = if words[2] >> 15 != 0 { -1.0 } else { 1.0 };
    let rebuilt = if rest > 0.0 { rest.sqrt() * sign } else { 0.0 };
    insert([a, b, c], left_out, rebuilt)
}
