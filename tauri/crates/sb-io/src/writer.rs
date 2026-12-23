use crate::{encoding, Color, Error, Quaternion, Result, Vector2, Vector3, Vector4};
use std::collections::HashMap;

/// The most a file can hold: 2 GiB, as in .NET.
const MAX_LENGTH: u64 = i32::MAX as u64;

/// Writes binary data in either byte order, with reserved values that are filled in later.
#[derive(Debug, Default)]
pub struct Writer {
    data: Vec<u8>,
    position: usize,
    steps: Vec<usize>,
    reservations: HashMap<(String, &'static str), usize>,
    /// Interpret values as big-endian if set, or little-endian if not.
    pub big_endian: bool,
    /// Varints are written as i64 if set, otherwise i32.
    pub varint_long: bool,
}

macro_rules! write_number {
    ($type:ty, $size:literal, $name:literal, $write:ident, $write_many:ident, $reserve:ident, $fill:ident) => {
        pub fn $write(&mut self, value: $type) {
            let bytes = if self.big_endian { value.to_be_bytes() } else { value.to_le_bytes() };
            self.write_bytes(&bytes);
        }

        pub fn $write_many(&mut self, values: &[$type]) {
            for &value in values {
                self.$write(value);
            }
        }

        /// Holds the place of a value written later with the matching fill.
        pub fn $reserve(&mut self, name: impl Into<String>) -> Result<()> {
            self.reserve(name.into(), $name, $size)
        }

        pub fn $fill(&mut self, name: impl Into<String>, value: $type) -> Result<()> {
            let offset = self.take_reservation(name.into(), $name)?;
            self.at(offset, |bw| bw.$write(value));
            Ok(())
        }
    };
}

impl Writer {
    pub fn new(big_endian: bool) -> Self {
        Self { big_endian, ..Self::default() }
    }

    pub fn position(&self) -> i64 {
        self.position as i64
    }

    /// Moving past the end leaves a gap of zeroes once something is written there. Fails for
    /// a negative position, or one past the 2 GiB a file can hold.
    pub fn set_position(&mut self, position: i64) -> Result<()> {
        match u64::try_from(position) {
            Ok(position) if position <= MAX_LENGTH => self.position = position as usize,
            _ => return Err(Error::invalid_operation(format!("Can't write at position {position}"))),
        }
        Ok(())
    }

    pub fn length(&self) -> i64 {
        self.data.len() as i64
    }

    pub fn varint_size(&self) -> i64 {
        if self.varint_long {
            8
        } else {
            4
        }
    }

    /// What has been written so far.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The written data. Fails if a reserved value was never filled.
    pub fn finish(self) -> Result<Vec<u8>> {
        if self.reservations.is_empty() {
            return Ok(self.data);
        }
        let mut names: Vec<String> = self.reservations.keys().map(|(name, kind)| format!("{name}:{kind}")).collect();
        names.sort();
        Err(Error::invalid_operation(format!("Not all reservations filled: {}", names.join(", "))))
    }

    fn reserve(&mut self, name: String, kind: &'static str, size: usize) -> Result<()> {
        let key = (name, kind);
        if self.reservations.contains_key(&key) {
            return Err(Error::invalid_operation(format!("Key already reserved: {}:{kind}", key.0)));
        }
        self.reservations.insert(key, self.position);
        self.write_pattern(size, 0xFE);
        Ok(())
    }

    fn take_reservation(&mut self, name: String, kind: &'static str) -> Result<usize> {
        let key = (name, kind);
        self.reservations
            .remove(&key)
            .ok_or_else(|| Error::invalid_operation(format!("Key is not reserved: {}:{kind}", key.0)))
    }

    fn at(&mut self, offset: usize, write: impl FnOnce(&mut Self)) {
        let position = std::mem::replace(&mut self.position, offset);
        write(self);
        self.position = position;
    }

    pub fn step_in(&mut self, offset: i64) -> Result<()> {
        let position = self.position;
        self.set_position(offset)?;
        self.steps.push(position);
        Ok(())
    }

    pub fn step_out(&mut self) -> Result<()> {
        self.position =
            self.steps.pop().ok_or_else(|| Error::invalid_operation("Writer is already stepped all the way out."))?;
        Ok(())
    }

    /// Writes zeroes up to the next multiple of the alignment. Fails if the alignment is zero.
    pub fn pad(&mut self, align: i64) -> Result<()> {
        self.pad_relative(0, align)
    }

    /// Writes zeroes up to the next multiple of the alignment, counted from the start position.
    pub fn pad_relative(&mut self, start: i64, align: i64) -> Result<()> {
        if align == 0 {
            return Err(Error::invalid_operation("Can't pad to an alignment of zero"));
        }
        let remainder = self.position().wrapping_sub(start).wrapping_rem(align);
        if remainder > 0 {
            let count = align.unsigned_abs() - remainder as u64;
            if count > MAX_LENGTH.saturating_sub(self.position as u64) {
                return Err(Error::invalid_operation(format!("Can't pad to an alignment of {align}")));
            }
            self.write_pattern(count as usize, 0);
        }
        Ok(())
    }

    // ---- Booleans and bytes ----

    /// Fills any gap before the position, also when there are no bytes to write.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        let end = self.position + bytes.len();
        if self.position == self.data.len() {
            self.data.extend_from_slice(bytes);
        } else {
            if self.data.len() < end {
                self.data.resize(end, 0);
            }
            self.data[self.position..end].copy_from_slice(bytes);
        }
        self.position = end;
    }

    pub fn write_u8(&mut self, value: u8) {
        self.write_bytes(&[value]);
    }

    pub fn reserve_u8(&mut self, name: impl Into<String>) -> Result<()> {
        self.reserve(name.into(), "Byte", 1)
    }

    pub fn fill_u8(&mut self, name: impl Into<String>, value: u8) -> Result<()> {
        let offset = self.take_reservation(name.into(), "Byte")?;
        self.at(offset, |bw| bw.write_u8(value));
        Ok(())
    }

    pub fn write_i8(&mut self, value: i8) {
        self.write_u8(value as u8);
    }

    pub fn write_i8s(&mut self, values: &[i8]) {
        for &value in values {
            self.write_i8(value);
        }
    }

    pub fn reserve_i8(&mut self, name: impl Into<String>) -> Result<()> {
        self.reserve(name.into(), "SByte", 1)
    }

    pub fn fill_i8(&mut self, name: impl Into<String>, value: i8) -> Result<()> {
        let offset = self.take_reservation(name.into(), "SByte")?;
        self.at(offset, |bw| bw.write_i8(value));
        Ok(())
    }

    pub fn write_bool(&mut self, value: bool) {
        self.write_u8(value.into());
    }

    pub fn write_bools(&mut self, values: &[bool]) {
        for &value in values {
            self.write_bool(value);
        }
    }

    pub fn reserve_bool(&mut self, name: impl Into<String>) -> Result<()> {
        self.reserve(name.into(), "Boolean", 1)
    }

    pub fn fill_bool(&mut self, name: impl Into<String>, value: bool) -> Result<()> {
        let offset = self.take_reservation(name.into(), "Boolean")?;
        self.at(offset, |bw| bw.write_bool(value));
        Ok(())
    }

    /// Writes a map ID backwards, with its last part as binary-coded decimal when it fits.
    pub fn write_map_id_bytes(&mut self, bytes: &[i8]) {
        let mut bytes: Vec<u8> = bytes.iter().map(|&b| b as u8).collect();
        if let Some(last) = bytes.last_mut() {
            if *last <= 99 {
                *last = ((*last / 10) << 4) | (*last % 10);
            }
        }
        bytes.reverse();
        self.write_bytes(&bytes);
    }

    // ---- Numbers ----

    write_number!(i16, 2, "Int16", write_i16, write_i16s, reserve_i16, fill_i16);
    write_number!(u16, 2, "UInt16", write_u16, write_u16s, reserve_u16, fill_u16);
    write_number!(i32, 4, "Int32", write_i32, write_i32s, reserve_i32, fill_i32);
    write_number!(u32, 4, "UInt32", write_u32, write_u32s, reserve_u32, fill_u32);
    write_number!(i64, 8, "Int64", write_i64, write_i64s, reserve_i64, fill_i64);
    write_number!(u64, 8, "UInt64", write_u64, write_u64s, reserve_u64, fill_u64);
    write_number!(f32, 4, "Single", write_f32, write_f32s, reserve_f32, fill_f32);
    write_number!(f64, 8, "Double", write_f64, write_f64s, reserve_f64, fill_f64);

    /// Writes an i64 or an i32, depending on `varint_long`. The i32 is truncated, as in SoulsFormats.
    pub fn write_varint(&mut self, value: i64) {
        if self.varint_long {
            self.write_i64(value)
        } else {
            self.write_i32(value as i32)
        }
    }

    pub fn write_varints(&mut self, values: &[i64]) {
        for &value in values {
            self.write_varint(value);
        }
    }

    pub fn reserve_varint(&mut self, name: impl Into<String>) -> Result<()> {
        if self.varint_long {
            self.reserve(name.into(), "Varint64", 8)
        } else {
            self.reserve(name.into(), "Varint32", 4)
        }
    }

    pub fn fill_varint(&mut self, name: impl Into<String>, value: i64) -> Result<()> {
        let kind = if self.varint_long { "Varint64" } else { "Varint32" };
        let offset = self.take_reservation(name.into(), kind)?;
        self.at(offset, |bw| bw.write_varint(value));
        Ok(())
    }

    // ---- Strings ----

    pub fn write_ascii(&mut self, text: &str, terminate: bool) {
        self.write_bytes(&encoding::encode_ascii(text));
        if terminate {
            self.write_u8(0);
        }
    }

    pub fn write_shift_jis(&mut self, text: &str, terminate: bool) {
        self.write_bytes(&encoding::encode_shift_jis(text));
        if terminate {
            self.write_u8(0);
        }
    }

    pub fn write_utf16(&mut self, text: &str, terminate: bool) {
        self.write_bytes(&encoding::encode_utf16(text, self.big_endian));
        if terminate {
            self.write_bytes(&[0, 0]);
        }
    }

    /// Writes a null-terminated Shift JIS string in a fixed-size field, cut off if it is too long.
    pub fn write_fix_str(&mut self, text: &str, size: usize, padding: u8) {
        let mut bytes = encoding::encode_shift_jis(text);
        bytes.push(0);
        bytes.resize(size.max(bytes.len()), padding);
        self.write_bytes(&bytes[..size]);
    }

    /// Writes a null-terminated UTF-16 string in a fixed-size field, cut off if it is too long.
    pub fn write_fix_str_w(&mut self, text: &str, size: usize, padding: u8) {
        let mut bytes = encoding::encode_utf16(text, self.big_endian);
        bytes.extend_from_slice(&[0, 0]);
        bytes.resize(size.max(bytes.len()), padding);
        self.write_bytes(&bytes[..size]);
    }

    // ---- Other ----

    pub fn write_vector2(&mut self, v: Vector2) {
        self.write_f32s(&[v.x, v.y]);
    }

    pub fn write_vector3(&mut self, v: Vector3) {
        self.write_f32s(&[v.x, v.y, v.z]);
    }

    pub fn write_vector4(&mut self, v: Vector4) {
        self.write_f32s(&[v.x, v.y, v.z, v.w]);
    }

    pub fn write_quaternion(&mut self, q: Quaternion) {
        self.write_f32s(&[q.x, q.y, q.z, q.w]);
    }

    pub fn write_pattern(&mut self, length: usize, pattern: u8) {
        self.write_bytes(&vec![pattern; length]);
    }

    pub fn write_argb(&mut self, c: Color) {
        self.write_bytes(&[c.a, c.r, c.g, c.b]);
    }

    pub fn write_abgr(&mut self, c: Color) {
        self.write_bytes(&[c.a, c.b, c.g, c.r]);
    }

    pub fn write_rgba(&mut self, c: Color) {
        self.write_bytes(&[c.r, c.g, c.b, c.a]);
    }

    pub fn write_bgra(&mut self, c: Color) {
        self.write_bytes(&[c.b, c.g, c.r, c.a]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reader;

    #[test]
    fn reservations_are_filled_in_place() {
        let mut bw = Writer::new(true);
        bw.reserve_i32("size").unwrap();
        assert_eq!(bw.data(), [0xFE; 4]);
        bw.write_u8(7);
        bw.fill_i32("size", 5).unwrap();
        assert_eq!(bw.position(), 5);
        assert_eq!(bw.finish().unwrap(), [0, 0, 0, 5, 7]);
    }

    #[test]
    fn unfilled_and_unknown_reservations_fail() {
        let mut bw = Writer::new(false);
        bw.reserve_i16("a").unwrap();
        assert!(bw.reserve_i16("a").is_err());
        assert!(bw.fill_i32("a", 0).is_err());
        assert!(bw.finish().is_err());
    }

    #[test]
    fn fixed_strings_are_padded_and_cut() {
        let mut bw = Writer::new(false);
        bw.write_fix_str("ab", 5, 0x20);
        bw.write_fix_str("abcdef", 3, 0);
        assert_eq!(bw.finish().unwrap(), b"ab\0  abc");
    }

    #[test]
    fn unusable_positions_and_alignments_fail() {
        let mut bw = Writer::new(false);
        bw.write_u8(1);
        for position in [-1, i64::MIN, i64::MAX, 1 << 32] {
            assert!(bw.set_position(position).is_err());
            assert!(bw.step_in(position).is_err());
        }
        assert!(bw.step_out().is_err());
        for align in [0, i64::MAX, i64::MIN, 1 << 40] {
            assert!(bw.pad(align).is_err());
        }
        assert_eq!(bw.finish().unwrap(), [1]);
    }

    #[test]
    fn map_ids_round_trip() {
        for id in [[0i8, 0, 0, 60], [1, 2, 3, 10], [-1, -1, -1, -1], [0, 40, 52, 61]] {
            let mut bw = Writer::new(false);
            bw.write_map_id_bytes(&id);
            let data = bw.finish().unwrap();
            assert_eq!(Reader::new(false, &data).read_map_id_bytes(4).unwrap(), id);
        }
    }
}
