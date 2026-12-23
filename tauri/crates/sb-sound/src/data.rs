use sb_io::encoding::decode_ascii;
use sb_io::{Error, Reader, Result};
use std::sync::Arc;

/// Little-endian values at any position. A position outside the data, negative ones included, is an error.
#[derive(Clone, Copy)]
pub(crate) struct Data<'a>(pub &'a [u8]);

const MAX_OVERLAP: i64 = 4;

/// How many bytes the lists of a file may still have, with those that several of them share. In a good file they don't
/// overlap. In a damaged one a small file could have as many entries as there is memory for.
pub(crate) struct Budget(i64);

impl Budget {
    /// For lists of so many bytes that share nothing.
    pub fn new(size: i64) -> Self {
        Self(size.saturating_mul(MAX_OVERLAP))
    }

    pub fn take(&mut self, bytes: i64, at: i64) -> Result<()> {
        self.0 -= bytes;
        if self.0 < 0 {
            return Err(Error::invalid_data(format!("The entries overlap at 0x{at:X}.")));
        }
        Ok(())
    }
}

macro_rules! get {
    ($name:ident, $type:ty, $get:ident) => {
        pub fn $name(self, at: i64) -> Result<$type> {
            Reader::new(false, self.0).$get(at)
        }
    };
}

impl<'a> Data<'a> {
    get!(u8, u8, get_u8);
    get!(u16, u16, get_u16);
    get!(i16, i16, get_i16);
    get!(i32, i32, get_i32);
    get!(u32, u32, get_u32);
    get!(i64, i64, get_i64);
    get!(u64, u64, get_u64);
    get!(f32, f32, get_f32);

    pub fn len(self) -> i64 {
        self.0.len() as i64
    }

    pub fn budget(self) -> Budget {
        Budget::new(self.len())
    }

    pub fn bytes(self, at: i64, size: i64) -> Result<&'a [u8]> {
        let size = usize::try_from(size).map_err(|_| Error::invalid_data(format!("Size of {size} at 0x{at:X}")))?;
        Reader::new(false, self.0).get_bytes(at, size)
    }

    pub fn ascii(self, at: i64, size: i64) -> Result<String> {
        self.bytes(at, size).map(decode_ascii)
    }

    pub fn is_at(self, at: i64, text: &str) -> bool {
        self.bytes(at, text.len() as i64).is_ok_and(|bytes| bytes == text.as_bytes())
    }

    /// Null-terminated names, given by a table of i32 offsets from `base`. A name without a terminator ends at `limit`.
    pub fn names(self, count: i32, table: i64, base: i64, limit: i64) -> Result<Vec<Arc<str>>> {
        let mut names = Vec::new();
        let mut budget = self.budget();
        for i in 0..i64::from(count) {
            let start = base + i64::from(self.i32(table + i * 4)?);
            let bytes = self.bytes(start, (limit.min(self.len()) - start).max(0))?;
            let name = bytes.split(|&b| b == 0).next().unwrap_or_default();
            budget.take(name.len() as i64, start)?;
            names.push(decode_ascii(name).into());
        }
        Ok(names)
    }
}
