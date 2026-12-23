use sb_io::{Error, Result};

/// Reads a tag's body: little-endian byte fields, and bit fields from the highest bit down. A byte field after bit
/// fields starts at the next whole byte.
#[derive(Debug)]
pub(crate) struct SwfReader<'a> {
    data: &'a [u8],
    position: usize,
    /// Bits used of the current byte, 0 when aligned.
    bit: u32,
}

impl<'a> SwfReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0, bit: 0 }
    }

    pub fn align(&mut self) {
        if self.bit != 0 {
            self.position += 1;
            self.bit = 0;
        }
    }

    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        self.align();
        let bytes = self.data[self.position..].get(..count).ok_or_else(past_the_end)?;
        self.position += count;
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        bytes.copy_from_slice(self.bytes(N)?);
        Ok(bytes)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// Everything after the current position.
    pub fn rest(&mut self) -> &'a [u8] {
        self.align();
        let rest = &self.data[self.position..];
        self.position = self.data.len();
        rest
    }

    /// Fails if there is anything left.
    pub fn finish(mut self, error: &str) -> Result<()> {
        if self.rest().is_empty() {
            Ok(())
        } else {
            Err(Error::invalid_data(error))
        }
    }

    /// A null-terminated UTF-8 string.
    pub fn string(&mut self) -> Result<String> {
        self.align();
        let rest = &self.data[self.position..];
        let length = rest.iter().position(|&b| b == 0).ok_or_else(past_the_end)?;
        self.position += length + 1;
        Ok(String::from_utf8_lossy(&rest[..length]).into_owned())
    }

    /// A UTF-8 string after its length, as the GFx tags have them.
    pub fn prefixed_string(&mut self) -> Result<String> {
        let length = self.u8()?;
        Ok(String::from_utf8_lossy(self.bytes(length.into())?).into_owned())
    }

    /// An unsigned bit field of up to 32 bits.
    pub fn bits(&mut self, count: u32) -> Result<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.data.get(self.position).ok_or_else(past_the_end)?;
            value = value << 1 | u32::from(byte >> (7 - self.bit) & 1);
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.position += 1;
            }
        }
        Ok(value)
    }

    pub fn flag(&mut self) -> Result<bool> {
        Ok(self.bits(1)? == 1)
    }

    pub fn signed_bits(&mut self, count: u32) -> Result<i32> {
        if count == 0 {
            return Ok(0);
        }
        let shift = 32 - count;
        Ok((self.bits(count)? << shift) as i32 >> shift)
    }
}

fn past_the_end() -> Error {
    Error::invalid_data("SWF field past the end of the tag.")
}

/// Writes what [`SwfReader`] reads.
#[derive(Debug, Default)]
pub(crate) struct SwfWriter {
    data: Vec<u8>,
    /// Bits used of the last byte, 0 when aligned.
    bit: u32,
}

impl SwfWriter {
    pub fn align(&mut self) {
        self.bit = 0;
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.align();
        self.data.extend_from_slice(bytes);
    }

    pub fn u8(&mut self, value: u8) {
        self.bytes(&[value]);
    }

    pub fn u16(&mut self, value: u16) {
        self.bytes(&value.to_le_bytes());
    }

    pub fn i16(&mut self, value: i16) {
        self.bytes(&value.to_le_bytes());
    }

    pub fn u32(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }

    /// C# also writes a null inside the text, and what follows it is then taken for the next field.
    pub fn string(&mut self, text: &str) -> Result<()> {
        if text.contains('\0') {
            return Err(Error::invalid_operation(format!("The text {text:?} has a null in it.")));
        }
        self.bytes(text.as_bytes());
        self.u8(0);
        Ok(())
    }

    pub fn prefixed_string(&mut self, text: &str) -> Result<()> {
        let length = u8::try_from(text.len())
            .map_err(|_| Error::invalid_operation(format!("GFx string longer than 255 bytes: {text}")))?;
        self.u8(length);
        self.bytes(text.as_bytes());
        Ok(())
    }

    pub fn bits(&mut self, count: u32, value: u32) {
        for i in (0..count).rev() {
            if self.bit == 0 {
                self.data.push(0);
            }
            if let Some(last) = self.data.last_mut() {
                *last |= ((value >> i & 1) as u8) << (7 - self.bit);
            }
            self.bit = (self.bit + 1) % 8;
        }
    }

    pub fn flag(&mut self, value: bool) {
        self.bits(1, value.into());
    }

    pub fn signed_bits(&mut self, count: u32, values: &[i32]) {
        for &value in values {
            self.bits(count, value as u32);
        }
    }

    pub fn finish(self) -> Vec<u8> {
        self.data
    }
}

/// The fewest bits a signed bit field needs to hold all the values, 0 when they are all zero.
pub(crate) fn needed_bits(values: &[i32]) -> u32 {
    let needed = |&v: &i32| if v == 0 { 0 } else { 33 - (if v < 0 { !v } else { v }).leading_zeros() };
    values.iter().map(needed).max().unwrap_or(0)
}

/// The width for values that were read with the given one, for a field that stores the width in 5 bits.
pub(crate) fn width(bits: u32, values: &[i32]) -> Result<u32> {
    let width = bits.max(needed_bits(values));
    // C# writes the width cut to 5 bits, and with it a tag that can't be read
    if width > 31 {
        return Err(Error::invalid_operation(format!("The values {values:?} need more than 31 bits.")));
    }
    Ok(width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needed_bits_include_the_sign() {
        for (value, bits) in
            [(0, 0), (1, 2), (-1, 1), (-2, 2), (2, 3), (0x3FFF_FFFF, 31), (-0x4000_0000, 31), (i32::MIN, 32)]
        {
            assert_eq!(needed_bits(&[value]), bits, "{value}");
        }
        assert_eq!(width(4, &[1]).unwrap(), 4);
        assert!(width(0, &[0x4000_0000]).is_err());
    }

    #[test]
    fn bit_fields_round_trip() {
        let mut w = SwfWriter::default();
        w.bits(5, 9);
        w.signed_bits(9, &[-256, 255, -1, 0]);
        w.u8(7);
        w.flag(true);
        w.string("a").unwrap();
        let data = w.finish();
        let mut r = SwfReader::new(&data);
        assert_eq!(r.bits(5).unwrap(), 9);
        assert_eq!([(); 4].map(|()| r.signed_bits(9).unwrap()), [-256, 255, -1, 0]);
        assert_eq!(r.u8().unwrap(), 7);
        assert!(r.flag().unwrap());
        assert_eq!(r.string().unwrap(), "a");
        assert!(r.bits(1).is_err());
        r.finish("").unwrap();
    }
}
