//! Sections and variable-length integers.

use sb_io::encoding::decode_ascii;
use sb_io::{Error, Result, Writer};

/// Each length's bits, bytes and the prefix in its first byte.
const VAR_UINTS: [(u32, usize, u8); 8] = [
    (7, 1, 0),
    (14, 2, 0b10000000),
    (21, 3, 0b11000000),
    (27, 4, 0b11100000),
    (35, 5, 0b11101000),
    (40, 6, 0b11111000),
    (59, 8, 0b11110000),
    (64, 9, 0b11111001),
];

fn prefix_mask(bits: u32) -> u8 {
    !((1u8 << (bits % 8)) - 1)
}

/// Section sizes have their flags in the top bits.
const SIZE_MASK: u32 = 0x0FFFFFFF;
const NO_CHILDREN: u32 = 0x40000000;

/// Reads sections and values. Values are little-endian unless a type asks for big-endian.
pub(super) struct Cursor<'a> {
    pub data: &'a [u8],
    pub position: usize,
}

/// A section that was entered.
pub(super) struct Section {
    id: String,
    pub end: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    pub fn slice(&mut self, length: usize) -> Result<&'a [u8]> {
        let bytes = self.position.checked_add(length).and_then(|end| self.data.get(self.position..end));
        let bytes = bytes.ok_or_else(|| {
            Error::invalid_data(format!("The tagfile ends before the {length} bytes at 0x{:X}.", self.position))
        })?;
        self.position += length;
        Ok(bytes)
    }

    pub fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        bytes.copy_from_slice(self.slice(N)?);
        Ok(bytes)
    }

    pub fn u32(&mut self) -> Result<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    pub fn u64(&mut self) -> Result<u64> {
        self.bytes().map(u64::from_le_bytes)
    }

    pub fn zeros(&mut self, length: usize) -> Result<()> {
        let start = self.position;
        if let Some(i) = self.slice(length)?.iter().position(|&b| b != 0) {
            return Err(Error::invalid_data(format!("The byte at 0x{:X} should be 0.", start + i)));
        }
        Ok(())
    }

    pub fn c_string(&mut self) -> Result<String> {
        let rest = self.data.get(self.position..).unwrap_or_default();
        let length = rest.iter().position(|&b| b == 0);
        let length = length.ok_or_else(|| Error::invalid_data("The tagfile ends inside a string."))?;
        self.position += length + 1;
        Ok(decode_ascii(&rest[..length]))
    }

    pub fn var_uint(&mut self) -> Result<u64> {
        let first = self.bytes::<1>()?[0];
        let (bits, bytes, _) =
            (VAR_UINTS.into_iter())
                .find(|&(bits, _, prefix)| first & prefix_mask(bits) == prefix)
                .ok_or_else(|| Error::invalid_data(format!("0x{first:X} doesn't start a variable-length integer.")))?;
        // The longest one has all of its bits after the first byte
        let start = if bytes == 9 { 0 } else { u64::from(first & !prefix_mask(bits)) };
        Ok(self.slice(bytes - 1)?.iter().fold(start, |value, &b| value << 8 | u64::from(b)))
    }

    /// A variable-length integer cut to 32 bits, as the C# library reads most of them: negative ones are written with
    /// their sign extended.
    pub fn var_int(&mut self) -> Result<i32> {
        self.var_uint().map(|v| v as i32)
    }

    /// An index into a list.
    pub fn var_index<'l, T>(&mut self, list: &'l [T], what: &str) -> Result<(usize, &'l T)> {
        let index = self.var_uint()?;
        let item = usize::try_from(index).ok().and_then(|i| Some((i, list.get(i)?)));
        item.ok_or_else(|| {
            Error::invalid_data(format!("The tagfile refers to {what} {index}, but has only {}.", list.len()))
        })
    }

    /// The id of the section at the current position.
    pub fn section_id(&self) -> Result<String> {
        let id = self.data.get(self.position..).and_then(|rest| rest.get(4..8));
        id.map(decode_ascii).ok_or_else(|| Error::invalid_data("The tagfile ends where a section should start."))
    }

    /// Reads a section header: a big-endian size with flags, then the id.
    pub fn enter(&mut self, id: &str) -> Result<Section> {
        let start = self.position;
        let size = u32::from_be_bytes(self.bytes()?) & SIZE_MASK;
        let found = decode_ascii(self.slice(4)?);
        if found != id {
            return Err(Error::invalid_data(format!("Expected a {id} section at 0x{start:X}, but found {found}.")));
        }
        let end = start + size as usize;
        if size < 8 || end > self.data.len() {
            return Err(Error::invalid_data(format!("The {id} section's size is wrong.")));
        }
        Ok(Section { id: found, end })
    }

    /// Goes to the end of a section, of which the rest must be 0.
    pub fn exit(&mut self, section: &Section) -> Result<()> {
        let left = section.end.checked_sub(self.position);
        self.zeros(left.ok_or_else(|| Error::invalid_data(format!("Read past the end of section {}.", section.id)))?)
    }
}

/// Writes sections and values.
#[derive(Default)]
pub(super) struct SectionWriter {
    pub bw: Writer,
    /// Where each open section starts, and whether it holds other sections.
    sections: Vec<(i64, bool)>,
}

impl SectionWriter {
    pub fn begin(&mut self, id: &str) {
        if let Some((_, has_children)) = self.sections.last_mut() {
            *has_children = true;
        }
        self.sections.push((self.bw.position(), false));
        self.bw.write_u32(0);
        self.bw.write_ascii(id, false);
    }

    pub fn end(&mut self) -> Result<()> {
        let (start, has_children) = self.sections.pop().unwrap_or_default();
        let size = u32::try_from(self.bw.position() - start).ok().filter(|size| *size <= SIZE_MASK);
        // The C# library writes such a file, but no reader takes it back
        let size = size.ok_or_else(|| Error::invalid_operation("A tagfile can't be larger than 256 MB."))?;
        let size = if has_children { size } else { size | NO_CHILDREN };
        self.bw.step_in(start)?;
        self.bw.write_bytes(&size.to_be_bytes());
        self.bw.step_out()
    }

    pub fn var_uint(&mut self, value: u64) {
        let fits = |&(bits, _, _): &(u32, usize, u8)| bits == 64 || value < 1 << bits;
        let (_, bytes, prefix) = VAR_UINTS.into_iter().find(fits).unwrap_or(VAR_UINTS[7]);
        let mut encoded = [0; 9];
        encoded[1..].copy_from_slice(&value.to_be_bytes());
        let encoded = &mut encoded[9 - bytes..];
        encoded[0] |= prefix;
        self.bw.write_bytes(encoded);
    }

    /// Negative numbers have their sign extended.
    pub fn var_int(&mut self, value: i64) {
        self.var_uint(value as u64);
    }

    /// Pads to a multiple of 4.
    pub fn pad_with(&mut self, byte: u8) {
        let padding = -self.bw.position() & 3;
        self.bw.write_pattern(padding as usize, byte);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn var_uints_round_trip_at_every_length() {
        for (bits, bytes, _) in VAR_UINTS {
            let max = if bits == 64 { u64::MAX } else { (1 << bits) - 1 };
            for value in [max, max - 1, max / 3] {
                let mut writer = SectionWriter::default();
                writer.var_uint(value);
                let data = writer.bw.finish().unwrap();
                assert!(data.len() <= bytes);
                let mut cursor = Cursor::new(&data);
                assert_eq!(cursor.var_uint().unwrap(), value);
                assert_eq!(cursor.position, data.len());
            }
            let mut writer = SectionWriter::default();
            writer.var_uint(max);
            assert_eq!(writer.bw.finish().unwrap().len(), bytes);
        }
    }
}
