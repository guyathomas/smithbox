//	This is an adaptation of code from the Havok Format Library
//  https://github.com/PredatorCZ/HavokLib/blob/master/source/hkaSplineDecompressor.cpp
//	Original code Copyright(C) 2016-2019 Lukas Cone
//  Adapted to C# by Meowmaritus and Katalash, and from C# to Rust for Smithbox
//
//	This program is free software : you can redistribute it and / or modify
//	it under the terms of the GNU General Public License as published by
//	the Free Software Foundation, either version 3 of the License, or
//	(at your option) any later version.
//
//	This program is distributed in the hope that it will be useful,
//	but WITHOUT ANY WARRANTY; without even the implied warranty of
//	MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.See the
//	GNU General Public License for more details.
//
//	You should have received a copy of the GNU General Public License
//	along with this program.If not, see <https://www.gnu.org/licenses/>.

use super::{
    rotation_format, Budget, ANY_SPLINE_AXIS, FLOAT_BITS16, FLOAT_SPLINE, FLOAT_STATIC, POLAR32, SPLINE_X, STATIC_X,
    THREE_COMP40, THREE_COMP48, UNCOMPRESSED,
};
use crate::transform::insert;
use crate::views::SplineAnimation;
use crate::QsTransform;
use sb_io::{Error, Quaternion, Reader, Result, Vector3};

/// The blocks of a clip, decoded for playback. Nothing here allocates once they are read.
///
/// Times are in frames from the start of a block. Block b covers the frames from b * (max_frames_per_block - 1) on, and
/// its last frame is the first one of the next block.
#[derive(Debug, Clone, PartialEq)]
pub struct SplineBlocks {
    block_count: usize,
    /// Block by block.
    transforms: Vec<TransformTrack>,
    transform_track_count: usize,
    float_block_count: usize,
    /// Block by block.
    floats: Vec<FloatTrack>,
    float_track_count: usize,
}

impl SplineBlocks {
    /// Reads the blocks. Their data is in the byte order of the file it came from.
    pub fn read(animation: &SplineAnimation, big_endian: bool) -> Result<Self> {
        let mut blocks = Self {
            block_count: animation.block_count.max(0) as usize,
            transforms: Vec::new(),
            transform_track_count: 0,
            float_block_count: 0,
            floats: Vec::new(),
            float_track_count: 0,
        };
        let mut br = Reader::new(big_endian, animation.data);
        if blocks.block_count > 0 {
            blocks.read_transforms(animation, &mut br)?;
        }
        if animation.float_track_count > 0 && animation.block_offsets.len() == animation.float_block_offsets.len() {
            blocks.read_floats(animation, &mut br)?;
        }
        Ok(blocks)
    }

    fn read_transforms(&mut self, animation: &SplineAnimation, br: &mut Reader) -> Result<()> {
        self.transform_track_count = usize::try_from(animation.transform_track_count)
            .map_err(|_| Error::invalid_data("The clip has a negative number of tracks."))?;
        if self.transform_track_count == 0 {
            return Ok(());
        }
        // Without offsets the blocks follow on each other, which is only right for clips without float tracks: their
        // data is between the blocks
        let offsets = Some(animation.block_offsets).filter(|offsets| offsets.len() == self.block_count);
        let mut budget = Budget::new(animation.data);

        for block in 0..self.block_count {
            if let Some(offsets) = offsets {
                br.set_position(offsets[block].into());
            }
            let start = br.position();
            let mask_size = self.transform_track_count.saturating_mul(4);
            let masks = br.read_bytes(mask_size)?;
            br.skip(animation.float_track_count.max(0).into());
            br.pad(4)?;
            for &mask in masks.as_chunks().0 {
                self.transforms.push(TransformTrack::read(br, mask)?);
            }
            br.pad(16)?;
            budget.take(br.position() - start)?;
        }
        Ok(())
    }

    /// Each float track is padded to 4 bytes. In the cutscenes of the games its mask is 0x03 or 0x12.
    fn read_floats(&mut self, animation: &SplineAnimation, br: &mut Reader) -> Result<()> {
        self.float_track_count = animation.float_track_count as usize;
        self.float_block_count = animation.block_offsets.len();
        let mut budget = Budget::new(animation.data);

        for (&start, &float_offset) in animation.block_offsets.iter().zip(animation.float_block_offsets) {
            let start = i64::from(start);
            br.set_position(offset(start + i64::from(animation.transform_track_count) * 4));
            let masks = br.read_bytes(self.float_track_count)?;
            budget.take(masks.len() as i64)?;

            // Padded first, because .NET cuts the position only when it reads
            br.set_position(offset((start + i64::from(float_offset) + 3) & !3));
            let first = br.position();
            for &mask in masks {
                br.pad(4)?;
                self.floats.push(FloatTrack::read(br, mask)?);
            }
            budget.take(br.position() - first)?;
        }
        Ok(())
    }

    /// How many blocks of transform tracks there are.
    pub fn block_count(&self) -> usize {
        self.block_count
    }

    /// None if there is no such block or track.
    pub fn transform_track(&self, block: usize, track: usize) -> Option<&TransformTrack> {
        if block >= self.block_count || track >= self.transform_track_count {
            return None;
        }
        self.transforms.get(block * self.transform_track_count + track)
    }

    /// 0 for clips without float tracks, and for those of SDKs that don't say where they are.
    pub fn float_block_count(&self) -> usize {
        self.float_block_count
    }

    /// None if there is no such block or track.
    pub fn float_track(&self, block: usize, track: usize) -> Option<&FloatTrack> {
        if block >= self.float_block_count || track >= self.float_track_count {
            return None;
        }
        self.floats.get(block * self.float_track_count + track)
    }
}

/// .NET cuts positions to 32 bits, so that an offset can also lead back.
fn offset(position: i64) -> i64 {
    (position as i32).into()
}

/// One bone's movement during one block.
#[derive(Debug, Clone, PartialEq)]
pub struct TransformTrack {
    pub position: VectorTrack,
    pub rotation: RotationTrack,
    pub scale: VectorTrack,
}

impl TransformTrack {
    fn read(br: &mut Reader, [quantization, position, rotation, scale]: [u8; 4]) -> Result<Self> {
        let position = VectorTrack::read(br, position, quantization & 3, 0.0)?;
        br.pad(4)?;
        let rotation = RotationTrack::read(br, rotation, (quantization >> 2) & 0xF)?;
        br.pad(4)?;
        let scale = VectorTrack::read(br, scale, quantization >> 6, 1.0)?;
        br.pad(4)?;
        Ok(Self { position, rotation, scale })
    }

    /// The transform at a time in frames from the start of the block. The rotation isn't normalized. A part whose
    /// spline can't be evaluated there is NaN. Some of the games' own clips have such values too, on bones that aren't
    /// drawn, so what plays a clip has to replace them.
    pub fn sample(&self, frame: f32) -> QsTransform {
        QsTransform {
            translation: self.position.value(frame),
            rotation: self.rotation.value(frame),
            scale: self.scale.value(frame),
        }
    }
}

/// A position or scale during one block. Components that are left out are static, with 0 for a position and 1 for a
/// scale.
#[derive(Debug, Clone, PartialEq)]
pub enum VectorTrack {
    Static(Vector3),
    Spline(Box<VectorSpline>),
}

/// The components of a position or scale of which at least one moves. Those that do have the same knots.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorSpline {
    knots: Knots,
    channels: [Channel; 3],
}

/// One component of a [`VectorSpline`].
#[derive(Debug, Clone, PartialEq)]
enum Channel {
    Static(f32),
    Spline(Vec<f32>),
}

impl VectorTrack {
    fn read(br: &mut Reader, flags: u8, quantization: u8, default: f32) -> Result<Self> {
        let is_static = |axis: usize| flags & (STATIC_X << axis) != 0;
        let is_spline = |axis: usize| flags & (SPLINE_X << axis) != 0;
        if flags & ANY_SPLINE_AXIS == 0 {
            let mut values = [default; 3];
            for (axis, value) in values.iter_mut().enumerate() {
                if is_static(axis) {
                    *value = br.read_f32()?;
                }
            }
            let [x, y, z] = values;
            return Ok(Self::Static(Vector3::new(x, y, z)));
        }

        let (knots, count) = Knots::read(br)?;
        br.pad(4)?;
        let mut channels = [default; 3].map(Channel::Static);
        let mut bounds = [(0.0, 0.0); 3];
        for axis in 0..3 {
            if is_spline(axis) {
                bounds[axis] = (br.read_f32()?, br.read_f32()?);
                channels[axis] = Channel::Spline(Vec::new());
            } else if is_static(axis) {
                channels[axis] = Channel::Static(br.read_f32()?);
            }
        }
        for _ in 0..count {
            for (channel, bounds) in channels.iter_mut().zip(bounds) {
                if let Channel::Spline(values) = channel {
                    values.push(read_scalar(br, bounds, quantization)?);
                }
            }
        }
        Ok(Self::Spline(Box::new(VectorSpline { knots, channels })))
    }

    /// The value at a time in frames from the start of the block. See [`TransformTrack::sample`].
    pub fn value(&self, frame: f32) -> Vector3 {
        match self {
            Self::Static(value) => *value,
            Self::Spline(spline) => spline.value(frame),
        }
    }
}

impl VectorSpline {
    fn value(&self, frame: f32) -> Vector3 {
        let counts = self.channels.iter().filter_map(|channel| match channel {
            Channel::Spline(values) => Some(values.len()),
            Channel::Static(_) => None,
        });
        // The moving components have as many control points as each other, so one basis serves them all
        let basis = counts.max().and_then(|count| self.knots.basis(frame, count));
        let value = |channel: &Channel| match channel {
            Channel::Static(value) => *value,
            Channel::Spline(values) => scalar(basis.as_ref(), values),
        };
        let [x, y, z] = &self.channels;
        Vector3::new(value(x), value(y), value(z))
    }
}

/// A rotation during one block.
#[derive(Debug, Clone, PartialEq)]
pub enum RotationTrack {
    /// Also a rotation that is left out, which is none.
    Static(Quaternion),
    Spline(Box<RotationSpline>),
}

impl RotationTrack {
    fn read(br: &mut Reader, flags: u8, quantization: u8) -> Result<Self> {
        if flags == 0 {
            return Ok(Self::Static(Quaternion::IDENTITY));
        }
        let align = |br: &mut Reader| br.pad(rotation_format(quantization)?.0 as i64);
        if flags & 0xF0 == 0 {
            align(br)?;
            return Ok(Self::Static(read_rotation(br, quantization)?));
        }
        let (knots, count) = Knots::read(br)?;
        align(br)?;
        let values = (0..count).map(|_| read_rotation(br, quantization)).collect::<Result<_>>()?;
        Ok(Self::Spline(Box::new(RotationSpline { knots, values })))
    }

    /// The value at a time in frames from the start of the block, not normalized. See [`TransformTrack::sample`].
    pub fn value(&self, frame: f32) -> Quaternion {
        match self {
            Self::Static(value) => *value,
            Self::Spline(spline) => spline.value(frame),
        }
    }
}

/// The control points of a rotation that moves.
#[derive(Debug, Clone, PartialEq)]
pub struct RotationSpline {
    knots: Knots,
    values: Vec<Quaternion>,
}

impl RotationSpline {
    fn value(&self, frame: f32) -> Quaternion {
        let Some(basis) = self.knots.basis(frame, self.values.len()) else {
            return Quaternion::new(f32::NAN, f32::NAN, f32::NAN, f32::NAN);
        };
        basis.weights().fold(Quaternion::default(), |sum, (point, weight)| sum + self.values[point] * weight)
    }
}

/// A float track during one block, such as a cutscene camera's field of view.
#[derive(Debug, Clone, PartialEq)]
pub enum FloatTrack {
    /// No data: the slot the track drives keeps its reference value.
    Absent,
    Static(f32),
    Spline(Box<FloatSpline>),
}

impl FloatTrack {
    fn read(br: &mut Reader, mask: u8) -> Result<Self> {
        if mask & FLOAT_SPLINE != 0 {
            let (knots, count) = Knots::read(br)?;
            br.pad(4)?;
            let bounds = (br.read_f32()?, br.read_f32()?);
            let quantization = u8::from(mask & FLOAT_BITS16 != 0);
            let values = (0..count).map(|_| read_scalar(br, bounds, quantization)).collect::<Result<_>>()?;
            Ok(Self::Spline(Box::new(FloatSpline { knots, values })))
        } else if mask & FLOAT_STATIC != 0 {
            Ok(Self::Static(br.read_f32()?))
        } else {
            Ok(Self::Absent)
        }
    }

    /// The value at a time in frames from the start of the block. None if the track has no data, NaN if its spline
    /// can't be evaluated there.
    pub fn value(&self, frame: f32) -> Option<f32> {
        match self {
            Self::Absent => None,
            Self::Static(value) => Some(*value),
            Self::Spline(spline) => Some(spline.value(frame)),
        }
    }
}

/// The control points of a float track that moves.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatSpline {
    knots: Knots,
    values: Vec<f32>,
}

impl FloatSpline {
    fn value(&self, frame: f32) -> f32 {
        scalar(self.knots.basis(frame, self.values.len()).as_ref(), &self.values)
    }
}

fn scalar(basis: Option<&Basis>, values: &[f32]) -> f32 {
    // A single control point needs no knots
    if let [value] = values {
        return *value;
    }
    basis.map_or(f32::NAN, |basis| basis.weights().fold(0.0, |sum, (point, weight)| sum + values[point] * weight))
}

/// Which control points act at a time, and how much.
#[derive(Debug, Clone, Copy)]
pub(super) struct Basis {
    span: usize,
    degree: usize,
    weights: [f32; Knots::MAX_DEGREE + 1],
}

impl Basis {
    /// The control points with their weights, the last one first.
    pub(super) fn weights(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.weights[..=self.degree].iter().enumerate().map(|(i, &weight)| (self.span - i, weight))
    }
}

/// The degree and knots of a spline. The knots are frames, in order.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Knots {
    degree: u8,
    knots: Vec<u8>,
}

impl Knots {
    /// More than any clip has: Havok writes splines of up to degree 3.
    const MAX_DEGREE: usize = 4;

    pub(super) fn new(degree: u8, knots: Vec<u8>) -> Self {
        Self { degree, knots }
    }

    /// Also gives the number of control points.
    fn read(br: &mut Reader) -> Result<(Self, usize)> {
        let items = i32::from(br.read_i16()?);
        let degree = br.read_u8()?;
        let count = (items + i32::from(degree) + 2).max(0) as usize;
        Ok((Self { degree, knots: br.read_bytes(count)?.to_vec() }, (items + 1).max(0) as usize))
    }

    /// What acts at a time in frames. The knots have to be one more than the control points and the degree together.
    ///
    /// None if the spline is damaged so that it has no value at that time: too few control points for its degree, a
    /// degree above 4, or knots that aren't in order. The C# fails there, or never returns.
    pub(super) fn basis(&self, frame: f32, count: usize) -> Option<Basis> {
        let degree = usize::from(self.degree);
        let span = self.find_span(frame, count)?;
        if degree > Self::MAX_DEGREE || span < degree || span >= count {
            return None;
        }
        let mut weights = [1.0, 0.0, 0.0, 0.0, 0.0];
        for i in 1..=degree {
            for j in (0..i).rev() {
                let start = self.knots[span - j];
                // A repeated knot spans nothing. Dividing by that would make a frame that lands on it NaN.
                let width = f32::from(self.knots[span + i - j]) - f32::from(start);
                let share = if width != 0.0 { (frame - f32::from(start)) / width } else { 0.0 };
                let part = weights[j] * share;
                weights[j + 1] += weights[j] - part;
                weights[j] = part;
            }
        }
        Some(Basis { span, degree, weights })
    }

    /// Algorithm A2.1 of The NURBS Book, 2nd edition, page 68.
    fn find_span(&self, frame: f32, count: usize) -> Option<usize> {
        let knot = |i: usize| self.knots.get(i).map(|&knot| f32::from(knot));
        if frame >= knot(count)? {
            return count.checked_sub(1);
        }
        let (mut low, mut high) = (usize::from(self.degree), count);
        loop {
            let middle = (low + high) / 2;
            let before = frame < knot(middle)?;
            if !before {
                let after = frame >= knot(middle + 1)?;
                if !after {
                    return Some(middle);
                }
            }
            let next = if before { (low, middle) } else { (middle, high) };
            // The knots aren't in order, and the search would go on for ever
            if next == (low, high) {
                return None;
            }
            (low, high) = next;
        }
    }
}

fn read_scalar(br: &mut Reader, (min, max): (f32, f32), quantization: u8) -> Result<f32> {
    let ratio = match quantization {
        0 => f32::from(br.read_u8()?) / 255.0,
        1 => f32::from(br.read_u16()?) / 65535.0,
        _ => return Err(Error::unsupported(format!("Scalar quantization {quantization}"))),
    };
    Ok(min + (max - min) * ratio)
}

fn read_rotation(br: &mut Reader, quantization: u8) -> Result<Quaternion> {
    match quantization {
        POLAR32 => Ok(polar32(br.read_u32()?)),
        THREE_COMP40 => {
            let bytes = br.read_bytes(5)?;
            Ok(three_comp40(u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], 0, 0, 0])))
        }
        THREE_COMP48 => Ok(three_comp48([br.read_i16()?, br.read_i16()?, br.read_i16()?])),
        UNCOMPRESSED => br.read_quaternion(),
        _ => Err(Error::unsupported(format!("Rotation quantization {quantization}"))),
    }
}

/// The C# takes the ten bits of the radius for the bits of a float rather than for a number. That makes the radius next
/// to nothing, so every rotation comes out as none at all, up to the signs. It is kept: no clip of the games is known
/// to have such rotations.
fn polar32(value: u32) -> Quaternion {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    let radius = f32::from_bits((value >> 18) & 0x3FF) * (1.0 / 1023.0);
    let w = 1.0 - radius * radius;
    let angles = (value & 0x3FFFF) as f32;
    let mut phi = angles.sqrt().floor();
    let mut theta = 0.0;
    if phi > 0.0 {
        theta = FRAC_PI_4 * (angles - phi * phi) / phi;
        phi *= FRAC_PI_2 / 511.0;
    }
    let magnitude = f64::from((1.0 - w * w).sqrt());
    let (phi, theta) = (f64::from(phi), f64::from(theta));
    let values = [
        (phi.sin() * theta.cos() * magnitude) as f32,
        (phi.sin() * theta.sin() * magnitude) as f32,
        (phi.cos() * magnitude) as f32,
        w,
    ];
    let signed = |i: usize| if value & (0x1000_0000 << i) != 0 { -values[i] } else { values[i] };
    Quaternion::new(signed(0), signed(1), signed(2), signed(3))
}

/// Three components of 12 bits. The largest one is left out, with its number in bits 36 and 37 and its sign in bit 38.
pub(super) fn three_comp40(value: u64) -> Quaternion {
    let parts = [0, 12, 24].map(|shift| (((value >> shift) & 0xFFF) as i32 - 0x7FF) as f32 * THREE_COMP40_STEP);
    rebuild(parts, ((value >> 36) & 3) as usize, (value >> 38) & 1 != 0)
}

/// What one step of a THREECOMP40 component stands for: 2047 of them are the square root of a half.
pub(super) const THREE_COMP40_STEP: f32 = 0.000345436;

/// Three components of 15 bits. The largest one is left out, with its number in the top bits of the first two and its
/// sign in the top bit of the third.
fn three_comp48(words: [i16; 3]) -> Quaternion {
    let top = words.map(|word| word < 0);
    let parts = words.map(|word| f32::from((word & 0x7FFF) - 0x3FFF) * 0.000043161);
    rebuild(parts, usize::from(top[0]) + usize::from(top[1]) * 2, top[2])
}

/// Puts back the component that was left out, which is what the others leave of a length of 1.
fn rebuild([a, b, c]: [f32; 3], left_out: usize, negative: bool) -> Quaternion {
    let rest = 1.0 - a * a - b * b - c * c;
    let value = if rest <= 0.0 { 0.0 } else { rest.sqrt() };
    insert([a, b, c], left_out, if negative { -value } else { value })
}
