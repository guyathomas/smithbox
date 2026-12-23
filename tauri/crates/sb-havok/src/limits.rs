//! Guards against damaged files whose arrays contain themselves or each other.

use sb_io::{Error, Result};

/// Deeper than structs and arrays nest in any class.
const MAX_DEPTH: u32 = 100;

/// Counts what reading one file has taken. Every array of a sound file has its own data, so their total size can't be
/// much more than the file's; the margin allows for tools that let equal arrays share theirs.
#[derive(Debug)]
pub(crate) struct Limits {
    left: u64,
    depth: u32,
}

impl Limits {
    pub fn new(file_size: usize) -> Self {
        Self { left: file_size as u64 * 4 + (1 << 20), depth: 0 }
    }

    pub fn add(&mut self, size: u64) -> Result<()> {
        self.left = self.left.checked_sub(size).ok_or_else(|| {
            Error::invalid_data("The file's arrays overlap so much that it can't be read. It is likely damaged.")
        })?;
        Ok(())
    }

    pub fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::invalid_data("The file's objects are nested too deeply. It is likely damaged."));
        }
        Ok(())
    }

    pub fn leave(&mut self) {
        self.depth -= 1;
    }
}
