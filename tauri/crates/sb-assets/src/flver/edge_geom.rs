//! Decompression of the PS3 Edge library's geometry.

use sb_io::{Error, Reader, Result, Vector3, Vector4};

fn damaged() -> Error {
    Error::invalid_data("An edge-compressed index buffer refers to data it doesn't have")
}

/// Decompresses the triangle indices of an SPU index buffer.
pub fn decompress_indexes(br: &mut Reader, num_indexes: usize) -> Result<Vec<u16>> {
    // The indices went through four steps, undone here in reverse:
    // 1. Indices that don't simply count up are stored as deltas to the eighth previous one, minus a base (the lowest
    //    delta), in as few bits as they need
    // 2. A 1-bit stream says for each new index whether it is the next of those or the next in the count
    // 3. A 2-bit stream says for each triangle which vertices it shares with the one before
    let delta_count = usize::from(br.read_u16()?);
    let base_delta = br.read_u16()?;
    let sequence_bytes = usize::from(br.read_u16()?);
    let bits_per_index = usize::from(br.read_u8()?);
    br.assert_u8(&[0])?;

    let triangle_count = num_indexes / 3;
    // Whole bytes are always followed by one more
    let delta_bytes = delta_count * bits_per_index / 8 + 1;
    let sequence_stream = br.read_bytes(sequence_bytes)?;
    let triangle_stream = br.read_bytes((triangle_count * 2).div_ceil(8))?;
    let delta_stream = br.read_bytes(delta_bytes)?;

    let mut unique = expand_bits(delta_stream, bits_per_index, delta_count)?;
    for index in &mut unique {
        *index = index.wrapping_sub(base_delta);
    }
    for i in 8..unique.len() {
        unique[i] = unique[i].wrapping_add(unique[i - 8]);
    }
    let new_indexes = expand_sequence(&unique, sequence_stream)?;

    let mut next = new_indexes.into_iter();
    let mut next = || next.next().ok_or_else(damaged);
    let mut triangle = [0u16; 3];
    let mut result = Vec::with_capacity(triangle_count * 3);
    for i in 0..triangle_count {
        triangle = match triangle_stream[i / 4] >> (6 - i % 4 * 2) & 3 {
            0 => [triangle[0], triangle[2], next()?],
            1 => [triangle[2], triangle[1], next()?],
            2 => [triangle[1], triangle[0], next()?],
            _ => [next()?, next()?, next()?],
        };
        result.extend_from_slice(&triangle);
    }
    Ok(result)
}

/// Reads values of n bits each, most significant bit first.
fn expand_bits(input: &[u8], n: usize, count: usize) -> Result<Vec<u16>> {
    if n == 0 {
        return Ok(vec![0; count]);
    }
    if n > 16 {
        return Err(damaged());
    }
    let byte = |i: usize| u32::from(input.get(i).copied().unwrap_or(0));
    let read = |i: usize| {
        let (start, shift) = (i * n / 8, i * n % 8);
        let buffer = byte(start) << 24 | byte(start + 1) << 16 | byte(start + 2) << 8;
        (buffer << shift >> (32 - n)) as u16
    };
    Ok((0..count).map(read).collect())
}

fn expand_sequence(unique: &[u16], stream: &[u8]) -> Result<Vec<u16>> {
    let mut unique = unique.iter().copied();
    let mut sequential = 0u16;
    let mut indexes = Vec::with_capacity(stream.len() * 8);
    for i in 0..stream.len() * 8 {
        if stream[i / 8] << (i % 8) & 0x80 != 0 {
            indexes.push(unique.next().ok_or_else(damaged)?);
        } else {
            indexes.push(sequential);
            sequential = sequential.wrapping_add(1);
        }
    }
    Ok(indexes)
}

/// A position as three 16-bit fixed-point numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fixed3 {
    pub x: u16,
    pub y: u16,
    pub z: u16,
}

impl Fixed3 {
    pub(crate) fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self { x: br.read_u16()?, y: br.read_u16()?, z: br.read_u16()? })
    }

    pub fn decompress(self, multiplier: Vector4, offset: Vector4) -> Vector3 {
        Vector3::new(
            f32::from(self.x) * multiplier.x + offset.x,
            f32::from(self.y) * multiplier.y + offset.y,
            f32::from(self.z) * multiplier.z + offset.z,
        )
    }
}
