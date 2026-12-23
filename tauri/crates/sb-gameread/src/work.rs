use std::cell::Cell;

use crate::ReadError;

/// How much of a file is still read before the check gives up. In a damaged file many lists can lie over each other, and
/// reading each of them could take hours.
#[derive(Debug)]
pub struct Work {
    left: Cell<i64>,
}

impl Work {
    /// What even an empty file may need.
    pub const LEAST: i64 = 1 << 24;

    /// What the message about a broken rule counts as, where a damaged file can lead to the same mistake again and again.
    pub const MESSAGE: usize = 16;

    /// For a file of this many bytes. An undamaged one needs less than one read for each byte.
    pub fn new(length: usize) -> Self {
        Self { left: Cell::new(Self::LEAST + 16 * length as i64) }
    }

    /// Before this many values are read.
    pub fn take(&self, count: i64) -> Result<(), ReadError> {
        self.left.set(self.left.get().saturating_sub(count));
        self.check()
    }

    /// An error once there was too much to read, also when a reader took the failed read for something else.
    pub fn check(&self) -> Result<(), ReadError> {
        if self.left.get() < 0 {
            return Err(ReadError::Failed("the file leads to the same data too often to follow it all".to_owned()));
        }
        Ok(())
    }
}
