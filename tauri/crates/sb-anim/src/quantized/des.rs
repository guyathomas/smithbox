//! The delta and wavelet compressed clips of Havok 5.x, which Demon's Souls uses.
//!
//! - The data buffer is little-endian, whatever the byte order of the file.
//! - Each track has a 16-bit mask: bits 0-1, 2-3 and 4-5 give the kind of the position, rotation and scale (0 dynamic,
//!   1 static, 2 identity). Bits 8, 7 and 6 mark position x, y and z as dynamic, bits 12 to 9 rotation x, y, z and w,
//!   bits 15 to 13 scale x, y and z.
//! - Static values are floats, in the order of the tracks, then of the components. A static rotation w of 2 or -2 means
//!   that w is left out and has that sign.
//! - Dynamic components are numbered in the same order. Each has an offset, a scale and a bit width. A quantized
//!   value q stands for offset + q * scale / (2^width - 1).

use super::{bytes_at, check_size, ends_early, f32_at, u16_at};
use crate::views::{int, list};
use crate::QsTransform;
use sb_havok::Record;
use sb_io::{Error, Quaternion, Result, Vector3};

/// How the values that move are compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// hkaDeltaCompressedSkeletalAnimation: each block has a few whole values, then the quantized steps from frame to
    /// frame.
    Delta,
    /// hkaWaveletSkeletalAnimation: each block has quantized coefficients of a CDF 5/3 wavelet.
    Wavelet,
}

/// The fields that say how the data buffer is laid out. Positions are in bytes from the start of the data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout<'a> {
    pub codec: Codec,
    pub transform_tracks: i32,
    /// The number of frames.
    pub poses: i32,
    /// The number of frames in a block.
    pub block_size: i32,
    /// Delta only: how many whole values start a block.
    pub preserved: u8,
    /// The number of components that move.
    pub dynamic_count: i32,
    /// Where the offsets of the dynamic components are, as floats.
    pub offset_idx: i32,
    /// Where their scales are, as floats.
    pub scale_idx: i32,
    /// Where their bit widths are, a byte each.
    pub bit_width_idx: i32,
    /// Where the masks of the tracks are.
    pub static_mask_idx: i32,
    /// Where the static values are.
    pub static_dofs_idx: i32,
    /// Where the blocks are.
    pub quantized_data_idx: i32,
    /// Wavelet only: where the positions of the blocks are, which count from the start of the quantized data.
    pub block_index_idx: i32,
    /// Wavelet only: the number of blocks.
    pub block_index_size: i32,
    pub data: &'a [u8],
}

impl<'a> Layout<'a> {
    /// The layout of an animation object of either class.
    pub(crate) fn of(record: &'a Record, codec: Codec, transform_tracks: i32) -> Option<Self> {
        let format = record.record("qFormat").ok()?;
        Some(Self {
            codec,
            transform_tracks,
            poses: int(record, "numberOfPoses"),
            block_size: int(record, "blockSize"),
            preserved: format.int("preserved").unwrap_or_default(),
            dynamic_count: int(format, "numD"),
            offset_idx: int(format, "offsetIdx"),
            scale_idx: int(format, "scaleIdx"),
            bit_width_idx: int(format, "bitWidthIdx"),
            static_mask_idx: int(record, "staticMaskIdx"),
            static_dofs_idx: int(record, "staticDOFsIdx"),
            quantized_data_idx: int(record, "quantizedDataIdx"),
            block_index_idx: int(record, "blockIndexIdx"),
            block_index_size: int(record, "blockIndexSize"),
            data: list(record, "dataBuffer"),
        })
    }
}

/// The bits of a track's mask that mark a component as dynamic.
const POSITION_BITS: [u32; 3] = [8, 7, 6];
const ROTATION_BITS: [u32; 4] = [12, 11, 10, 9];
const SCALE_BITS: [u32; 3] = [15, 14, 13];

/// Every frame's transforms, frame by frame.
pub fn decode(layout: &Layout) -> Result<Vec<QsTransform>> {
    let poses = layout.poses.max(0) as usize;
    let tracks = layout.transform_tracks.max(0) as usize;
    let count = layout.dynamic_count.max(0) as usize;
    if tracks > layout.data.len() / 2 || count > layout.data.len() / 4 {
        return Err(ends_early());
    }
    check_size(poses, tracks * 10 + count)?;

    let quantization = read_quantization(layout, count)?;
    let dynamic = Dynamic {
        poses,
        values: match layout.codec {
            Codec::Delta => decode_delta(layout, &quantization, poses)?,
            Codec::Wavelet => decode_wavelet(layout, &quantization, poses)?,
        },
    };

    let mut result = vec![QsTransform::IDENTITY; poses * tracks];
    let mut cursor = Cursor { data: layout.data, position: layout.static_dofs_idx.into(), dof: 0 };
    for track in 0..tracks {
        let mask = u16_at(layout.data, i64::from(layout.static_mask_idx) + track as i64 * 2)?;
        let position = cursor.components(mask & 3, mask, POSITION_BITS, 0.0)?;
        // A rotation that is left out has a length of 0, which rebuild_rotation takes for none
        let rotation = cursor.components((mask >> 2) & 3, mask, ROTATION_BITS, 0.0)?;
        let scale = cursor.components((mask >> 4) & 3, mask, SCALE_BITS, 1.0)?;

        for frame in 0..poses {
            let vector = |[x, y, z]: [Component; 3]| {
                Vector3::new(dynamic.sample(x, frame), dynamic.sample(y, frame), dynamic.sample(z, frame))
            };
            result[frame * tracks + track] = QsTransform {
                translation: vector(position),
                rotation: rebuild_rotation(rotation.map(|c| dynamic.sample(c, frame))),
                scale: vector(scale),
            };
        }
    }
    Ok(result)
}

/// A component of a track: a dynamic value's number, and the value it has without one.
#[derive(Clone, Copy)]
struct Component {
    dof: Option<usize>,
    constant: f32,
}

/// Goes through the static values and the numbers of the dynamic ones as the tracks use them up.
struct Cursor<'a> {
    data: &'a [u8],
    position: i64,
    dof: usize,
}

impl Cursor<'_> {
    fn components<const N: usize>(
        &mut self,
        kind: u16,
        mask: u16,
        bits: [u32; N],
        identity: f32,
    ) -> Result<[Component; N]> {
        let mut components = [Component { dof: None, constant: identity }; N];
        for (component, bit) in components.iter_mut().zip(bits) {
            if kind == 1 || (kind == 0 && (mask >> bit) & 1 == 0) {
                component.constant = f32_at(self.data, self.position)?;
                self.position += 4;
            } else if kind == 0 {
                component.dof = Some(self.dof);
                self.dof += 1;
            }
        }
        Ok(components)
    }
}

/// Every frame of each dynamic value.
struct Dynamic {
    poses: usize,
    values: Vec<f32>,
}

impl Dynamic {
    /// Values with a number beyond the ones there are stay as they are without one.
    fn sample(&self, component: Component, frame: usize) -> f32 {
        let value = component.dof.and_then(|dof| self.values.get(dof * self.poses + frame));
        value.copied().unwrap_or(component.constant)
    }
}

fn rebuild_rotation([x, y, z, mut w]: [f32; 4]) -> Quaternion {
    if (w.abs() - 2.0).abs() < 1e-4 {
        let rest = 1.0 - (x * x + y * y + z * z);
        w = if rest > 0.0 { rest.sqrt() } else { 0.0 }.copysign(w);
    }
    let q = Quaternion::new(x, y, z, w);
    if q.length_squared() > 1e-12 {
        q.normalize()
    } else {
        Quaternion::IDENTITY
    }
}

/// How one dynamic value is quantized.
struct Quantization {
    offset: f32,
    scale: f32,
    width: u8,
}

impl Quantization {
    /// The next value of the data. Widths above 64 are nonsense, but give what the C# makes of them.
    fn read(&self, bits: &mut BitReader) -> Result<f32> {
        let max = if self.width > 0 { (1u64 << (self.width & 63)) - 1 } else { 1 };
        Ok(self.offset + bits.read(self.width.into())? as f32 * self.scale / max as f32)
    }
}

fn read_quantization(layout: &Layout, count: usize) -> Result<Vec<Quantization>> {
    (0..count as i64)
        .map(|i| {
            Ok(Quantization {
                offset: f32_at(layout.data, i64::from(layout.offset_idx) + i * 4)?,
                scale: f32_at(layout.data, i64::from(layout.scale_idx) + i * 4)?,
                width: bytes_at::<1>(layout.data, i64::from(layout.bit_width_idx) + i)?[0],
            })
        })
        .collect()
}

/// For each block and dynamic value: one bit for each coefficient, set if it was left out because it is 0, then the
/// coefficients that are there, coarse to fine, then padding to a whole byte.
fn decode_wavelet(layout: &Layout, quantization: &[Quantization], poses: usize) -> Result<Vec<f32>> {
    let mut values = vec![0.0; quantization.len() * poses];
    let block_size = layout.block_size.max(1) as usize;
    let header_bits = block_size.div_ceil(8) * 8;
    let mut coefficients = Vec::new();
    // Blocks of a sound file have their own data. Those of a damaged one could all be the same large one.
    let mut bits_left = layout.data.len() as i64 * 8 * 4 + (1 << 20);

    for block in 0..i64::from(layout.block_index_size) {
        let start = bytes_at(layout.data, i64::from(layout.block_index_idx) + block * 4).map(i32::from_le_bytes)?;
        let mut bits = BitReader::new(layout.data, layout.quantized_data_idx.wrapping_add(start));

        for (dof, quantization) in quantization.iter().enumerate() {
            let before = bits.position;
            let header = bits.read(header_bits)?;
            coefficients.clear();
            for i in 0..block_size {
                // The C# keeps 64 bits of the header, and reuses them for larger blocks
                let left_out = (header >> (i & 63)) & 1 != 0;
                coefficients.push(if left_out { 0.0 } else { quantization.read(&mut bits)? });
            }
            bits.align_to_byte();
            bits_left -= bits.position - before;
            if bits_left < 0 {
                return Err(Error::invalid_data("The animation's blocks overlap too much. It is likely damaged."));
            }

            let first = block as usize * block_size;
            if first < poses {
                let series = &mut values[dof * poses..][first..poses];
                for (value, sample) in series.iter_mut().zip(inverse_cdf53(&coefficients)) {
                    *value = sample;
                }
            }
        }
    }
    Ok(values)
}

/// The coefficients are the approximation, then the bands of detail, coarsest first. Each level undoes the update
/// (even = a - (d[i - 1] + d[i]) / 4), then the prediction (odd = d + (even[i] + even[i + 1]) / 2), with the first and
/// last values of a band repeated past its ends. Coefficients that don't fill a band are left out.
fn inverse_cdf53(coefficients: &[f32]) -> Vec<f32> {
    let (approximation, mut details) = coefficients.split_at(1);
    let mut current = approximation.to_vec();
    while details.len() >= current.len() {
        let (detail, rest) = details.split_at(current.len());
        details = rest;
        let even: Vec<f32> =
            (0..current.len()).map(|i| current[i] - (detail[i.saturating_sub(1)] + detail[i]) / 4.0).collect();
        let last = even.len() - 1;
        current = (0..=last).flat_map(|i| [even[i], detail[i] + (even[i] + even[(i + 1).min(last)]) / 2.0]).collect();
    }
    current
}

/// For each block and dynamic value: the whole values, then the steps to the other frames of the block, then padding to
/// a whole byte. The last block holds the frames that are left.
fn decode_delta(layout: &Layout, quantization: &[Quantization], poses: usize) -> Result<Vec<f32>> {
    let mut values = vec![0.0; quantization.len() * poses];
    if values.is_empty() {
        return Ok(values);
    }
    let block_size = layout.block_size.max(1) as usize;
    let mut position = i64::from(layout.quantized_data_idx);

    for first in (0..poses).step_by(block_size) {
        let items = block_size.min(poses - first);
        let preserved = items.min(layout.preserved.into());
        for (dof, quantization) in quantization.iter().enumerate() {
            let series = &mut values[dof * poses + first..][..items];
            let mut value = 0.0;
            for slot in &mut series[..preserved] {
                value = f32_at(layout.data, position)?;
                *slot = value;
                position += 4;
            }

            let mut bits = BitReader { data: layout.data, position: position * 8 };
            for slot in &mut series[preserved..] {
                value += quantization.read(&mut bits)?;
                *slot = value;
            }
            bits.align_to_byte();
            position = bits.position / 8;
        }
    }
    Ok(values)
}

/// Reads values with their lowest bit first.
struct BitReader<'a> {
    data: &'a [u8],
    /// In bits.
    position: i64,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], start: i32) -> Self {
        Self { data, position: i64::from(start) * 8 }
    }

    /// Bits past the 64th are put on top of the first ones, as the C# shifts them.
    fn read(&mut self, count: usize) -> Result<u64> {
        let mut value = 0;
        for i in 0..count {
            let [byte] = bytes_at(self.data, self.position >> 3)?;
            value |= u64::from((byte >> (self.position & 7)) & 1) << (i & 63);
            self.position += 1;
        }
        Ok(value)
    }

    fn align_to_byte(&mut self) {
        self.position = (self.position + 7) & !7;
    }
}
