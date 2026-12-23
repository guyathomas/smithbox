use sb_io::encoding;

/// Why a file couldn't be read to its end.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    /// A read past the end of the file. The game has no bounds checks, so it would read whatever follows in memory. The
    /// checker makes a fatal issue of it.
    #[error("0x{size:X} bytes at 0x{offset:X} are outside the file (0x{length:X} bytes)")]
    OutOfBounds { offset: i64, size: i64, length: i64 },
    /// The check itself doesn't work for this file, which says nothing about what the game does with it
    #[error("{0}")]
    Failed(String),
}

impl From<sb_io::Error> for ReadError {
    fn from(error: sb_io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// The bytes of a decompressed file, read the way the game does: by absolute offset, little endian. Offsets and sizes
/// have a sign because the ones in files can be anything.
#[derive(Debug, Clone, Copy)]
pub struct GameFile<'a> {
    pub data: &'a [u8],
}

macro_rules! numbers {
    ($($name:ident: $type:ty),*) => {$(
        pub fn $name(self, offset: i64) -> Result<$type, ReadError> {
            const SIZE: usize = size_of::<$type>();
            let bytes = self.span(offset, SIZE as i64)?;
            Ok(<$type>::from_le_bytes(bytes.try_into().expect("a span has the size that was asked for")))
        }
    )*};
}

impl<'a> GameFile<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub fn len(self) -> i64 {
        self.data.len() as i64
    }

    pub fn is_empty(self) -> bool {
        self.data.is_empty()
    }

    pub fn has(self, offset: i64, size: i64) -> bool {
        offset >= 0 && size >= 0 && offset <= self.len() && size <= self.len() - offset
    }

    pub fn span(self, offset: i64, size: i64) -> Result<&'a [u8], ReadError> {
        if !self.has(offset, size) {
            return Err(ReadError::OutOfBounds { offset, size, length: self.len() });
        }
        Ok(&self.data[offset as usize..][..size as usize])
    }

    numbers!(u8: u8, u16: u16, i16: i16, u32: u32, i32: i32, i64: i64, f32: f32);

    /// Whether the file begins with these bytes.
    pub fn starts_with(self, magic: &[u8]) -> bool {
        self.data.starts_with(magic)
    }

    /// A zero-terminated UTF-16 string. The game reads until the terminator, so one must be in the file.
    pub fn utf16(self, offset: i64) -> Result<String, ReadError> {
        let mut end = offset;
        while self.u16(end)? != 0 {
            end += 2;
        }
        let units = self.span(offset, end - offset)?.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]]));
        Ok(char::decode_utf16(units).map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER)).collect())
    }

    /// A zero-terminated ASCII string, with `?` for what isn't ASCII.
    pub fn ascii(self, offset: i64) -> Result<String, ReadError> {
        let mut end = offset;
        while self.u8(end)? != 0 {
            end += 1;
        }
        Ok(encoding::decode_ascii(self.span(offset, end - offset)?))
    }
}
