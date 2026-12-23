//! The data of a spline compressed clip as it is stored: masks, knots and quantized values. What was read can be
//! written back to the same bytes, with values changed in between. Little-endian only, as every game that has such
//! clips.
//!
//! [`SplineBlocks`](super::SplineBlocks) decodes the same data for playback.

use super::{rotation_format, Budget, ANY_SPLINE_AXIS, FLOAT_BITS16, FLOAT_SPLINE, FLOAT_STATIC, SPLINE_X, STATIC_X};
use crate::views::SplineAnimation;
use sb_io::{Error, Result};

/// The frames from one block's start to its end.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    pub transforms: Vec<TransformTrack>,
    pub floats: Vec<FloatTrack>,
}

/// The position, rotation and scale of one bone.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TransformTrack {
    pub position: ScalarGroup,
    pub rotation: RotationGroup,
    pub scale: ScalarGroup,
}

/// A position, a scale or a float track: up to three components, each a spline, a static value or left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScalarGroup {
    /// 0x01, 0x02 and 0x04 for static x, y and z; 0x10, 0x20 and 0x40 for splines.
    pub flags: u8,
    /// Whether the values are 16-bit rather than 8-bit.
    pub bits16: bool,
    /// The degree of the spline. 0 if there is none.
    pub degree: u8,
    /// In frames from the start of the block, in order.
    pub knots: Vec<u8>,
    /// The values of the static components.
    pub static_values: [f32; 3],
    /// What the lowest value stands for.
    pub min: [f32; 3],
    /// What the highest value stands for.
    pub max: [f32; 3],
    /// One for each control point. Only the components that are splines count.
    pub values: Vec<[u16; 3]>,
}

impl ScalarGroup {
    /// Whether any component is a spline.
    pub fn is_spline(&self) -> bool {
        self.flags & ANY_SPLINE_AXIS != 0
    }

    /// Whether component 0 to 2 is a spline.
    pub fn has_spline(&self, component: usize) -> bool {
        self.flags & (SPLINE_X << component) != 0
    }

    /// Whether component 0 to 2 has a static value. A spline goes before it.
    pub fn has_static(&self, component: usize) -> bool {
        self.flags & (STATIC_X << component) != 0
    }
}

/// A rotation: a spline, a static value or left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RotationGroup {
    /// Any of the low 4 bits for a static rotation, any of the high 4 for a spline.
    pub flags: u8,
    /// 0 POLAR32, 1 THREECOMP40, 2 THREECOMP48, 3 THREECOMP24, 4 STRAIGHT16, 5 UNCOMPRESSED.
    pub quantization: u8,
    /// The degree of the spline. 0 if there is none.
    pub degree: u8,
    /// In frames from the start of the block, in order.
    pub knots: Vec<u8>,
    /// The stored rotations one after another: one for each control point, or the static one.
    pub points: Vec<u8>,
}

impl RotationGroup {
    /// Whether it moves.
    pub fn is_spline(&self) -> bool {
        self.flags & 0xF0 != 0
    }

    /// Whether it has one value for the whole block.
    pub fn is_static(&self) -> bool {
        !self.is_spline() && self.flags & 0x0F != 0
    }
}

/// A float track: a spline, a static value or without data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FloatTrack {
    /// 0x01 a static value, 0x10 a spline, 0x02 16-bit spline values.
    pub mask: u8,
    /// 0 if there is none.
    pub static_value: f32,
    /// Its first component alone counts.
    pub spline: Option<ScalarGroup>,
}

/// What [`write()`] gives: the data, and the fields of the animation that depend on it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Written {
    pub data: Vec<u8>,
    /// Where each block starts in the data.
    pub block_offsets: Vec<u32>,
    /// Where each block's float tracks start, from the start of the block.
    pub float_block_offsets: Vec<u32>,
    /// The size of the masks at the start of each block, padded to 4 bytes.
    pub mask_and_quantization_size: usize,
}

/// Reads the blocks at the animation's block offsets.
pub fn read(animation: &SplineAnimation) -> Result<Vec<Block>> {
    let mut blocks = Vec::new();
    let mut budget = Budget::new(animation.data);
    for (i, &start) in animation.block_offsets.iter().enumerate() {
        // .NET cuts offsets to 32 bits
        let float_offset = animation.float_block_offsets.get(i).copied().unwrap_or(0) as i32;
        blocks.push(read_block(animation, start as i32, float_offset, &mut budget)?);
    }
    Ok(blocks)
}

fn read_block(animation: &SplineAnimation, start: i32, float_offset: i32, budget: &mut Budget) -> Result<Block> {
    let count = |count: i32| {
        usize::try_from(count).map_err(|_| Error::invalid_data("The clip has a negative number of tracks."))
    };
    let transform_count = count(animation.transform_track_count)?;
    let float_count = count(animation.float_track_count)?;

    let mut r = Reader { data: animation.data, position: start };
    let masks = r.bytes(transform_count.saturating_mul(4))?;
    let float_masks = r.bytes(float_count)?;
    r.align(4);

    let mut block = Block::default();
    for &[quantization, position, rotation, scale] in masks.as_chunks().0 {
        let position = read_scalar(&mut r, position, quantization & 3 != 0, 3)?;
        r.align(4);
        let rotation = read_rotation(&mut r, rotation, (quantization >> 2) & 0xF)?;
        r.align(4);
        let scale = read_scalar(&mut r, scale, quantization >> 6 != 0, 3)?;
        r.align(4);
        block.transforms.push(TransformTrack { position, rotation, scale });
    }
    budget.take((i64::from(r.position) - i64::from(start)).max(0))?;

    if float_count > 0 {
        r.position = start.wrapping_add(float_offset);
        let start = r.position;
        for &mask in float_masks {
            r.align(4);
            let mut track = FloatTrack { mask, ..FloatTrack::default() };
            if mask & FLOAT_SPLINE != 0 {
                track.spline = Some(read_scalar(&mut r, SPLINE_X, mask & FLOAT_BITS16 != 0, 1)?);
            } else if mask & FLOAT_STATIC != 0 {
                track.static_value = r.f32()?;
            }
            block.floats.push(track);
        }
        budget.take((i64::from(r.position) - i64::from(start)).max(0))?;
    }
    Ok(block)
}

fn read_scalar(r: &mut Reader, flags: u8, bits16: bool, components: usize) -> Result<ScalarGroup> {
    let mut group = ScalarGroup { flags, bits16, ..ScalarGroup::default() };
    let mut count = 0;
    if group.is_spline() {
        let (items, degree, knots) = read_knots(r)?;
        (group.degree, group.knots) = (degree, knots);
        r.align(4);
        count = usize::try_from(items + 1).map_err(|_| damaged_spline())?;
    }
    for c in 0..components {
        if group.has_spline(c) {
            (group.min[c], group.max[c]) = (r.f32()?, r.f32()?);
        } else if group.has_static(c) {
            group.static_values[c] = r.f32()?;
        }
    }
    for _ in 0..count {
        let mut values = [0; 3];
        for (c, value) in values.iter_mut().enumerate().take(components) {
            if group.has_spline(c) {
                *value = if bits16 { r.u16()? } else { r.u8()?.into() };
            }
        }
        group.values.push(values);
    }
    Ok(group)
}

fn read_rotation(r: &mut Reader, flags: u8, quantization: u8) -> Result<RotationGroup> {
    let mut group = RotationGroup { flags, quantization, ..RotationGroup::default() };
    let mut count = usize::from(group.is_static());
    if group.is_spline() {
        let (items, degree, knots) = read_knots(r)?;
        (group.degree, group.knots) = (degree, knots);
        count = (items + 1).max(0) as usize;
    }
    if group.is_spline() || group.is_static() {
        let (align, size) = rotation_format(quantization)?;
        r.align(align as i32);
        if count > 0 {
            group.points = r.bytes(count * size)?.to_vec();
        }
    }
    Ok(group)
}

/// The number of the last control point, the degree and the knots.
fn read_knots(r: &mut Reader) -> Result<(i32, u8, Vec<u8>)> {
    let items = i32::from(i16::from_le_bytes(r.array()?));
    let degree = r.u8()?;
    let count = usize::try_from(items + i32::from(degree) + 2).map_err(|_| damaged_spline())?;
    Ok((items, degree, r.bytes(count)?.to_vec()))
}

fn damaged_spline() -> Error {
    Error::invalid_data("A spline has a negative number of control points.")
}

/// Writes the blocks one after another: each one's masks and transform tracks, then its float tracks, padded to 16
/// bytes. Fails if a spline's knots don't go with its control points.
pub fn write(blocks: &[Block]) -> Result<Written> {
    let mut written = Written::default();
    let out = &mut written.data;
    for block in blocks {
        align(out, 16);
        let start = out.len();
        written.block_offsets.push(start as u32);

        for TransformTrack { position, rotation, scale } in &block.transforms {
            let quantization =
                u8::from(position.bits16) | (rotation.quantization & 0xF) << 2 | u8::from(scale.bits16) << 6;
            out.extend([quantization, position.flags, rotation.flags, scale.flags]);
        }
        out.extend(block.floats.iter().map(|track| track.mask));
        align(out, 4);
        written.mask_and_quantization_size = out.len() - start;

        for track in &block.transforms {
            write_scalar(out, &track.position, 3)?;
            align(out, 4);
            write_rotation(out, &track.rotation)?;
            align(out, 4);
            write_scalar(out, &track.scale, 3)?;
            align(out, 4);
        }

        written.float_block_offsets.push((out.len() - start) as u32);
        for track in &block.floats {
            align(out, 4);
            match &track.spline {
                Some(spline) if track.mask & FLOAT_SPLINE != 0 => write_scalar(out, spline, 1)?,
                _ if track.mask & FLOAT_STATIC != 0 => out.extend(track.static_value.to_le_bytes()),
                _ => {}
            }
        }
    }
    align(out, 16);
    if u32::try_from(out.len()).is_err() {
        return Err(Error::invalid_operation("The clip takes more than 4 GB."));
    }
    Ok(written)
}

fn write_scalar(out: &mut Vec<u8>, group: &ScalarGroup, components: usize) -> Result<()> {
    if group.is_spline() {
        write_knots(out, group.values.len(), group.degree, &group.knots)?;
        align(out, 4);
    }
    for c in 0..components {
        if group.has_spline(c) {
            out.extend(group.min[c].to_le_bytes());
            out.extend(group.max[c].to_le_bytes());
        } else if group.has_static(c) {
            out.extend(group.static_values[c].to_le_bytes());
        }
    }
    if group.is_spline() {
        for values in &group.values {
            for (c, value) in values.iter().enumerate().take(components) {
                if group.has_spline(c) && group.bits16 {
                    out.extend(value.to_le_bytes());
                } else if group.has_spline(c) {
                    out.push(*value as u8);
                }
            }
        }
    }
    Ok(())
}

fn write_rotation(out: &mut Vec<u8>, group: &RotationGroup) -> Result<()> {
    let (alignment, size) = rotation_format(group.quantization)?;
    if !group.is_spline() && !group.is_static() {
        return Ok(());
    }
    let count = group.points.len() / size;
    if !group.points.len().is_multiple_of(size) || (group.is_static() && count != 1) {
        return Err(Error::invalid_operation("A rotation point has the wrong size for its quantization."));
    }
    if group.is_spline() {
        write_knots(out, count, group.degree, &group.knots)?;
    }
    align(out, alignment);
    out.extend_from_slice(&group.points);
    Ok(())
}

fn write_knots(out: &mut Vec<u8>, count: usize, degree: u8, knots: &[u8]) -> Result<()> {
    let needed = count + usize::from(degree) + 1;
    if knots.len() != needed {
        return Err(Error::invalid_operation(format!(
            "A spline with {count} control points of degree {degree} needs {needed} knots, not {}.",
            knots.len()
        )));
    }
    let items = i16::try_from(count as i64 - 1)
        .map_err(|_| Error::invalid_operation(format!("A spline can't have {count} control points.")))?;
    out.extend(items.to_le_bytes());
    out.push(degree);
    out.extend_from_slice(knots);
    Ok(())
}

fn align(out: &mut Vec<u8>, alignment: usize) {
    out.resize(out.len().next_multiple_of(alignment), 0);
}

/// Positions are 32-bit and wrap, as in the C#: a position outside the data only matters once something is read there.
struct Reader<'a> {
    data: &'a [u8],
    position: i32,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let length = self.data.len();
        let error = Error::OutOfBounds { offset: self.position.into(), size: count, length };
        let start = usize::try_from(self.position).unwrap_or(usize::MAX);
        let Some(bytes) = start.checked_add(count).and_then(|end| self.data.get(start..end)) else { return Err(error) };
        self.position = self.position.wrapping_add(count as i32);
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.bytes(N).map(|bytes| bytes.try_into().expect("as many bytes as asked for"))
    }

    fn u8(&mut self) -> Result<u8> {
        self.array().map(u8::from_le_bytes)
    }

    fn u16(&mut self) -> Result<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn f32(&mut self) -> Result<f32> {
        self.array().map(f32::from_le_bytes)
    }

    fn align(&mut self, alignment: i32) {
        self.position = self.position.wrapping_add(alignment - 1) / alignment * alignment;
    }
}
