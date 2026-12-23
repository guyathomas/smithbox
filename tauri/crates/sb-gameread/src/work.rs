use crate::{GameFile, ReadError};

/// Ends the check of a file whose lists lie over each other so often that reading all of them would take minutes.
pub(crate) struct Work {
    left: i64,
}

impl Work {
    /// Far more than is needed for a file whose lists share no data.
    pub fn new(file: GameFile) -> Self {
        Self { left: 0x10000 + 16 * file.len() }
    }

    /// Before this many items are read.
    pub fn take(&mut self, count: i64) -> Result<(), ReadError> {
        self.left = self.left.saturating_sub(count);
        if self.left < 0 {
            return Err(ReadError::Failed("The same data is used in too many places to check all of them".to_owned()));
        }
        Ok(())
    }
}
