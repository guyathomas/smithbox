use crate::{encoding, Color, Error, Quaternion, Result, Vector2, Vector3, Vector4};
use std::fmt::{Debug, UpperHex};

/// Reads binary data in either byte order, with value assertions and a position stack.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    position: i64,
    steps: Vec<i64>,
    /// Interpret values as big-endian if set, or little-endian if not.
    pub big_endian: bool,
    /// Varints are read as i64 if set, otherwise i32.
    pub varint_long: bool,
    /// Don't fail when an asserted value differs (the "Ignore asserts" project setting).
    pub ignore_asserts: bool,
}

macro_rules! read_number {
    ($type:ty, $size:literal, $read:ident, $read_many:ident, $get:ident, $get_many:ident) => {
        pub fn $read(&mut self) -> Result<$type> {
            let mut bytes = [0u8; $size];
            bytes.copy_from_slice(self.take($size)?);
            Ok(if self.big_endian { <$type>::from_be_bytes(bytes) } else { <$type>::from_le_bytes(bytes) })
        }

        pub fn $read_many(&mut self, count: usize) -> Result<Vec<$type>> {
            self.check_count(count, $size)?;
            (0..count).map(|_| self.$read()).collect()
        }

        /// Reads at an offset without moving the position.
        pub fn $get(&mut self, offset: i64) -> Result<$type> {
            self.at(offset, |br| br.$read())
        }

        /// Reads at an offset without moving the position.
        pub fn $get_many(&mut self, offset: i64, count: usize) -> Result<Vec<$type>> {
            self.at(offset, |br| br.$read_many(count))
        }
    };
}

macro_rules! assert_integer {
    ($type:ty, $name:literal, $read:ident, $assert:ident) => {
        /// Reads a value and fails if it isn't one of the options.
        pub fn $assert(&mut self, options: &[$type]) -> Result<$type> {
            let value = self.$read()?;
            self.assert_hex(value, $name, options)
        }
    };
}

impl<'a> Reader<'a> {
    pub fn new(big_endian: bool, data: &'a [u8]) -> Self {
        Self { data, position: 0, steps: Vec::new(), big_endian, varint_long: false, ignore_asserts: false }
    }

    /// The whole of the data, regardless of the position.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn position(&self) -> i64 {
        self.position
    }

    pub fn set_position(&mut self, position: i64) {
        self.position = position;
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

    fn take(&mut self, size: usize) -> Result<&'a [u8]> {
        let error = Error::OutOfBounds { offset: self.position, size, length: self.data.len() };
        let Ok(start) = usize::try_from(self.position) else { return Err(error) };
        let Some(bytes) = start.checked_add(size).and_then(|end| self.data.get(start..end)) else { return Err(error) };
        self.position += size as i64;
        Ok(bytes)
    }

    /// Fails before allocating when a count from a damaged file can't fit in the data.
    fn check_count(&self, count: usize, size: usize) -> Result<()> {
        let left = self.length().saturating_sub(self.position).max(0) as usize;
        match count.checked_mul(size) {
            Some(total) if total <= left => Ok(()),
            total => Err(Error::OutOfBounds {
                offset: self.position,
                size: total.unwrap_or(usize::MAX),
                length: self.data.len(),
            }),
        }
    }

    /// Runs a read at an offset, then returns to the current position (also when the read fails).
    pub fn at<T>(&mut self, offset: i64, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let position = std::mem::replace(&mut self.position, offset);
        let depth = self.steps.len();
        let result = read(self);
        self.steps.truncate(depth);
        self.position = position;
        result
    }

    /// Stores the current position on a stack, then moves to the offset.
    pub fn step_in(&mut self, offset: i64) {
        self.steps.push(self.position);
        self.position = offset;
    }

    /// Restores the previous position from the stack.
    pub fn step_out(&mut self) -> Result<()> {
        self.position =
            self.steps.pop().ok_or_else(|| Error::invalid_operation("Reader is already stepped all the way out."))?;
        Ok(())
    }

    /// A reader for other data, such as a decompressed block, that treats asserts the same way.
    pub fn nested<'b>(&self, big_endian: bool, data: &'b [u8]) -> Reader<'b> {
        Reader { ignore_asserts: self.ignore_asserts, ..Reader::new(big_endian, data) }
    }

    /// Advances to the next multiple of the alignment. Fails if the alignment is zero.
    pub fn pad(&mut self, align: i64) -> Result<()> {
        self.pad_relative(0, align)
    }

    /// Advances to the next multiple of the alignment, counted from the start position.
    pub fn pad_relative(&mut self, start: i64, align: i64) -> Result<()> {
        if align == 0 {
            return Err(Error::invalid_data(format!("Alignment of zero at 0x{:X}", self.position)));
        }
        let remainder = self.position.wrapping_sub(start).wrapping_rem(align);
        if remainder > 0 {
            self.skip(align.wrapping_sub(remainder));
        }
        Ok(())
    }

    /// Any position is allowed: a position outside the data makes the next read fail.
    pub fn skip(&mut self, count: i64) {
        self.position = self.position.wrapping_add(count);
    }

    fn assert_hex<T: PartialEq + Copy + UpperHex>(&self, value: T, name: &str, options: &[T]) -> Result<T> {
        if self.ignore_asserts || options.contains(&value) {
            return Ok(value);
        }
        let expected: Vec<String> = options.iter().map(|o| format!("0x{o:X}")).collect();
        Err(self.assert_error(name, format!("0x{value:X}"), expected.join(", ")))
    }

    fn assert_plain<T: PartialEq + Copy + Debug>(&self, value: T, name: &str, options: &[T]) -> Result<T> {
        // Only NaN isn't equal to itself. An asserted NaN matches any NaN, as in .NET.
        #[allow(clippy::eq_op)]
        let is_nan = |v: T| v != v;
        if self.ignore_asserts || options.iter().any(|&o| o == value || (is_nan(o) && is_nan(value))) {
            return Ok(value);
        }
        let expected: Vec<String> = options.iter().map(|o| format!("{o:?}")).collect();
        Err(self.assert_error(name, format!("{value:?}"), expected.join(", ")))
    }

    fn assert_error(&self, name: &str, value: String, expected: String) -> Error {
        Error::invalid_data(format!(
            "Read {name}: {value} | Expected: {expected} | Ending position: 0x{:X}",
            self.position
        ))
    }

    // ---- Booleans and bytes ----

    /// Only 0 and 1 are valid.
    pub fn read_bool(&mut self) -> Result<bool> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            b => Err(Error::invalid_data(format!("ReadBoolean encountered non-boolean value: 0x{b:02X}"))),
        }
    }

    pub fn read_bools(&mut self, count: usize) -> Result<Vec<bool>> {
        self.check_count(count, 1)?;
        (0..count).map(|_| self.read_bool()).collect()
    }

    pub fn get_bool(&mut self, offset: i64) -> Result<bool> {
        self.at(offset, |br| br.read_bool())
    }

    pub fn assert_bool(&mut self, option: bool) -> Result<bool> {
        let value = self.read_bool()?;
        self.assert_plain(value, "Boolean", &[option])
    }

    pub fn read_u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn get_u8(&mut self, offset: i64) -> Result<u8> {
        self.at(offset, |br| br.read_u8())
    }

    /// Borrows the bytes from the data rather than copying them.
    pub fn read_bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        self.take(count)
    }

    pub fn get_bytes(&mut self, offset: i64, count: usize) -> Result<&'a [u8]> {
        self.at(offset, |br| br.take(count))
    }

    pub fn read_i8(&mut self) -> Result<i8> {
        Ok(self.read_u8()? as i8)
    }

    pub fn read_i8s(&mut self, count: usize) -> Result<Vec<i8>> {
        // Like the other arrays, an empty one can be read anywhere
        if count == 0 {
            return Ok(Vec::new());
        }
        Ok(self.take(count)?.iter().map(|&b| b as i8).collect())
    }

    pub fn get_i8(&mut self, offset: i64) -> Result<i8> {
        self.at(offset, |br| br.read_i8())
    }

    pub fn get_i8s(&mut self, offset: i64, count: usize) -> Result<Vec<i8>> {
        self.at(offset, |br| br.read_i8s(count))
    }

    /// Reads a map ID stored backwards, whose first byte is binary-coded decimal when it can be.
    pub fn read_map_id_bytes(&mut self, length: usize) -> Result<Vec<i8>> {
        let mut bytes = self.read_i8s(length)?;
        if let Some(first) = bytes.first_mut() {
            let (high, low) = ((*first as u8) >> 4, (*first as u8) & 0xF);
            if high <= 9 && low <= 9 {
                *first = (high * 10 + low) as i8;
            }
        }
        bytes.reverse();
        Ok(bytes)
    }

    // ---- Numbers ----

    read_number!(i16, 2, read_i16, read_i16s, get_i16, get_i16s);
    read_number!(u16, 2, read_u16, read_u16s, get_u16, get_u16s);
    read_number!(i32, 4, read_i32, read_i32s, get_i32, get_i32s);
    read_number!(u32, 4, read_u32, read_u32s, get_u32, get_u32s);
    read_number!(i64, 8, read_i64, read_i64s, get_i64, get_i64s);
    read_number!(u64, 8, read_u64, read_u64s, get_u64, get_u64s);
    read_number!(f32, 4, read_f32, read_f32s, get_f32, get_f32s);
    read_number!(f64, 8, read_f64, read_f64s, get_f64, get_f64s);

    assert_integer!(i8, "SByte", read_i8, assert_i8);
    assert_integer!(u8, "Byte", read_u8, assert_u8);
    assert_integer!(i16, "Int16", read_i16, assert_i16);
    assert_integer!(u16, "UInt16", read_u16, assert_u16);
    assert_integer!(i32, "Int32", read_i32, assert_i32);
    assert_integer!(u32, "UInt32", read_u32, assert_u32);
    assert_integer!(i64, "Int64", read_i64, assert_i64);
    assert_integer!(u64, "UInt64", read_u64, assert_u64);

    pub fn assert_f32(&mut self, options: &[f32]) -> Result<f32> {
        let value = self.read_f32()?;
        self.assert_plain(value, "Single", options)
    }

    pub fn assert_f64(&mut self, options: &[f64]) -> Result<f64> {
        let value = self.read_f64()?;
        self.assert_plain(value, "Double", options)
    }

    /// Reads an i64 or an i32, depending on `varint_long`.
    pub fn read_varint(&mut self) -> Result<i64> {
        if self.varint_long {
            self.read_i64()
        } else {
            Ok(self.read_i32()?.into())
        }
    }

    pub fn read_varints(&mut self, count: usize) -> Result<Vec<i64>> {
        self.check_count(count, self.varint_size() as usize)?;
        (0..count).map(|_| self.read_varint()).collect()
    }

    pub fn get_varint(&mut self, offset: i64) -> Result<i64> {
        self.at(offset, |br| br.read_varint())
    }

    pub fn get_varints(&mut self, offset: i64, count: usize) -> Result<Vec<i64>> {
        self.at(offset, |br| br.read_varints(count))
    }

    pub fn assert_varint(&mut self, options: &[i64]) -> Result<i64> {
        let value = self.read_varint()?;
        self.assert_hex(value, if self.varint_long { "Varint64" } else { "Varint32" }, options)
    }

    // ---- Strings ----

    fn take_terminated(&mut self) -> Result<&'a [u8]> {
        let start = self.position;
        while self.read_u8()? != 0 {}
        let length = (self.position - start - 1) as usize;
        self.get_bytes(start, length)
    }

    pub fn read_ascii(&mut self) -> Result<String> {
        Ok(encoding::decode_ascii(self.take_terminated()?))
    }

    pub fn read_ascii_len(&mut self, length: usize) -> Result<String> {
        Ok(encoding::decode_ascii(self.take(length)?))
    }

    pub fn get_ascii(&mut self, offset: i64) -> Result<String> {
        self.at(offset, |br| br.read_ascii())
    }

    pub fn get_ascii_len(&mut self, offset: i64, length: usize) -> Result<String> {
        self.at(offset, |br| br.read_ascii_len(length))
    }

    /// Reads as many characters as the first option has. Not affected by `ignore_asserts`.
    pub fn assert_ascii(&mut self, options: &[&str]) -> Result<String> {
        let text = self.read_ascii_len(options[0].len())?;
        if options.contains(&text.as_str()) {
            return Ok(text);
        }
        Err(Error::invalid_data(format!("Read ASCII: {text} | Expected ASCII: {}", options.join(", "))))
    }

    pub fn read_shift_jis(&mut self) -> Result<String> {
        Ok(encoding::decode_shift_jis(self.take_terminated()?))
    }

    pub fn read_shift_jis_len(&mut self, length: usize) -> Result<String> {
        Ok(encoding::decode_shift_jis(self.take(length)?))
    }

    pub fn get_shift_jis(&mut self, offset: i64) -> Result<String> {
        self.at(offset, |br| br.read_shift_jis())
    }

    pub fn get_shift_jis_len(&mut self, offset: i64, length: usize) -> Result<String> {
        self.at(offset, |br| br.read_shift_jis_len(length))
    }

    pub fn read_utf16(&mut self) -> Result<String> {
        let start = self.position;
        while self.take(2)? != [0, 0] {}
        let length = (self.position - start - 2) as usize;
        Ok(encoding::decode_utf16(self.get_bytes(start, length)?, self.big_endian))
    }

    pub fn get_utf16(&mut self, offset: i64) -> Result<String> {
        self.at(offset, |br| br.read_utf16())
    }

    /// Reads a null-terminated Shift JIS string in a fixed-size field.
    pub fn read_fix_str(&mut self, size: usize) -> Result<String> {
        let bytes = self.take(size)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(size);
        Ok(encoding::decode_shift_jis(&bytes[..end]))
    }

    /// Reads a null-terminated UTF-16 string in a fixed-size field. Without a terminator the whole field is read, with
    /// a last odd byte as U+FFFD.
    pub fn read_fix_str_w(&mut self, size: usize) -> Result<String> {
        let bytes = self.take(size)?;
        let end = bytes.as_chunks().0.iter().position(|c| c == &[0, 0]).map_or(size, |i| i * 2);
        Ok(encoding::decode_utf16(&bytes[..end], self.big_endian))
    }

    // ---- Other ----

    pub fn read_vector2(&mut self) -> Result<Vector2> {
        Ok(Vector2::new(self.read_f32()?, self.read_f32()?))
    }

    pub fn read_vector3(&mut self) -> Result<Vector3> {
        Ok(Vector3::new(self.read_f32()?, self.read_f32()?, self.read_f32()?))
    }

    pub fn read_vector4(&mut self) -> Result<Vector4> {
        Ok(Vector4::new(self.read_f32()?, self.read_f32()?, self.read_f32()?, self.read_f32()?))
    }

    pub fn read_quaternion(&mut self) -> Result<Quaternion> {
        Ok(Quaternion::new(self.read_f32()?, self.read_f32()?, self.read_f32()?, self.read_f32()?))
    }

    /// Reads bytes that must all have the same value. Not affected by `ignore_asserts`.
    pub fn assert_pattern(&mut self, length: usize, pattern: u8) -> Result<()> {
        let bytes = self.take(length)?;
        match bytes.iter().position(|&b| b != pattern) {
            None => Ok(()),
            Some(i) => Err(Error::invalid_data(format!(
                "Expected {length} 0x{pattern:02X}, got {:02X} at position {i}",
                bytes[i]
            ))),
        }
    }

    pub fn read_argb(&mut self) -> Result<Color> {
        let c = self.take(4)?;
        Ok(Color::from_argb(c[0], c[1], c[2], c[3]))
    }

    pub fn read_abgr(&mut self) -> Result<Color> {
        let c = self.take(4)?;
        Ok(Color::from_argb(c[0], c[3], c[2], c[1]))
    }

    pub fn read_rgba(&mut self) -> Result<Color> {
        let c = self.take(4)?;
        Ok(Color::from_argb(c[3], c[0], c[1], c[2]))
    }

    pub fn read_bgra(&mut self) -> Result<Color> {
        let c = self.take(4)?;
        Ok(Color::from_argb(c[3], c[2], c[1], c[0]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_byte_orders() {
        let data = [1, 2, 3, 4];
        assert_eq!(Reader::new(false, &data).read_i32().unwrap(), 0x04030201);
        assert_eq!(Reader::new(true, &data).read_i32().unwrap(), 0x01020304);
    }

    #[test]
    fn out_of_range_reads_fail_without_panicking() {
        let mut br = Reader::new(false, &[0; 4]);
        assert!(br.get_i32(1).is_err());
        assert!(br.get_i32(-1).is_err());
        assert!(br.get_i32(i64::MAX).is_err());
        assert!(br.read_i32s(usize::MAX).is_err());
        assert_eq!(br.position(), 0);
    }

    #[test]
    fn asserts_can_be_ignored() {
        let mut br = Reader::new(false, &[5, 5]);
        assert!(br.assert_u8(&[1, 2]).is_err());
        br.ignore_asserts = true;
        assert_eq!(br.assert_u8(&[1, 2]).unwrap(), 5);
    }

    #[test]
    fn fixed_strings_stop_at_the_terminator() {
        let mut br = Reader::new(false, b"ab\0junk\0a\0\0\0x");
        assert_eq!(br.read_fix_str(7).unwrap(), "ab");
        br.skip(1);
        assert_eq!(br.read_fix_str_w(5).unwrap(), "a");
    }

    #[test]
    fn extreme_positions_fail_on_the_next_read() {
        for (position, start, align) in
            [(i64::MAX, 0, 16), (-2, i64::MAX, 16), (i64::MIN, 0, -1), (i64::MIN, 1, i64::MIN), (i64::MAX, -1, 3)]
        {
            let mut br = Reader::new(false, &[0; 4]);
            br.set_position(position);
            br.pad_relative(start, align).unwrap();
            assert!(br.read_u8().is_err());
        }
        let mut br = Reader::new(false, &[0; 4]);
        br.set_position(i64::MAX);
        br.skip(1);
        assert!(br.read_u8().is_err());
        assert!(Reader::new(false, &[0; 4]).pad(0).is_err());
    }

    #[test]
    fn nested_readers_keep_ignoring_asserts() {
        let mut br = Reader::new(false, &[]);
        br.ignore_asserts = true;
        assert_eq!(br.nested(true, &[0, 5]).assert_u16(&[1]).unwrap(), 5);
    }
}
