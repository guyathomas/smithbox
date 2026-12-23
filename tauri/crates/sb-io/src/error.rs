/// What can go wrong while reading or writing a game file.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file's contents aren't what the format allows.
    #[error("{0}")]
    InvalidData(String),

    /// A read went past the end of the data.
    #[error("read of {size} bytes at 0x{offset:X} is outside the data (length 0x{length:X})")]
    OutOfBounds { offset: i64, size: usize, length: usize },

    /// The reader or writer was used wrongly (unfilled reservations, unbalanced steps), or the object can't be
    /// written as it is.
    #[error("{0}")]
    InvalidOperation(String),

    /// A feature that isn't available, such as a compression library that isn't installed.
    #[error("{0}")]
    Unsupported(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn invalid_data(message: impl Into<String>) -> Self {
        Self::InvalidData(message.into())
    }

    pub fn invalid_operation(message: impl Into<String>) -> Self {
        Self::InvalidOperation(message.into())
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::Unsupported(message.into())
    }
}
