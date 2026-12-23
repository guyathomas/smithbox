/// Why a field can't be read or changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FieldError {
    #[error("\"{0}\" is not a field path")]
    InvalidPath(String),

    #[error("{type_name} has no field \"{field}\"")]
    UnknownField { type_name: String, field: String },

    /// The path goes through an object that isn't there, or into a plain value.
    #[error("there is nothing at \"{0}\"")]
    Absent(String),

    #[error("index {index} is out of range (there are {len})")]
    OutOfRange { index: usize, len: usize },

    #[error("{value} is not a valid {expected}")]
    Mismatch { expected: String, value: String },

    #[error("the number of items can't change")]
    FixedLength,
}

pub type Result<T, E = FieldError> = std::result::Result<T, E>;

impl FieldError {
    pub(crate) fn mismatch(expected: impl ToString, value: impl ToString) -> Self {
        Self::Mismatch { expected: expected.to_string(), value: value.to_string() }
    }
}
