use sb_io::{Error, Reader, Result};

/// A count or length from a file, which must not be negative.
pub(crate) fn count(value: impl Into<i64>) -> Result<usize> {
    let value = value.into();
    usize::try_from(value).map_err(|_| Error::invalid_data(format!("Invalid count: {value}")))
}

/// The number of items as a file stores it.
pub(crate) fn stored_count(length: usize) -> Result<i32> {
    i32::try_from(length).map_err(|_| Error::invalid_operation(format!("Too many items to write: {length}")))
}

/// Whether the data starts with one of the magics.
pub(crate) fn has_magic(br: &mut Reader, magics: &[&str]) -> Result<bool> {
    let magic = br.get_ascii_len(0, 4)?;
    Ok(magics.contains(&magic.as_str()))
}

/// Limits what reading a file takes when its lists overlap. In a sound file each list has its own data, but a small
/// crafted one could have every list be the same long one, and theirs too.
pub(crate) struct ReadLimit(usize);

impl ReadLimit {
    pub fn new(br: &Reader) -> Self {
        Self(br.data().len().saturating_mul(4))
    }

    /// Counts bytes that something outside the main sequence of the file takes up.
    pub fn take(&mut self, count: usize, size: usize) -> Result<()> {
        self.0 = count
            .checked_mul(size)
            .and_then(|bytes| self.0.checked_sub(bytes))
            .ok_or_else(|| Error::invalid_data("The file's lists overlap, or are longer than the file"))?;
        Ok(())
    }

    /// Reads elsewhere in the file and counts how far that went, then returns to the current position.
    pub fn at<T>(
        &mut self,
        br: &mut Reader,
        offset: i64,
        read: impl FnOnce(&mut Reader, &mut Self) -> Result<T>,
    ) -> Result<T> {
        br.at(offset, |br| {
            let value = read(br, self)?;
            self.take(br.position().abs_diff(offset) as usize, 1)?;
            Ok(value)
        })
    }
}
