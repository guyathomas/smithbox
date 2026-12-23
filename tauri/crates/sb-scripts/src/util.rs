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
