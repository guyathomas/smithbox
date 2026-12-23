use std::fmt::{self, Display};

/// Why a pass or the printer gave up. The C# throws exceptions there, which the pass manager turns into the error
/// message of the decompilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exception {
    /// The C# throws an exception with this message.
    Thrown(String),
    /// The C# doesn't end here, runs out of memory or overflows its stack.
    Stopped(String),
}

pub type Result<T> = std::result::Result<T, Exception>;

impl Exception {
    pub fn new(message: impl Into<String>) -> Self {
        Self::Thrown(message.into())
    }

    pub fn stopped(message: impl Into<String>) -> Self {
        Self::Stopped(message.into())
    }

    pub(crate) fn too_deep() -> Self {
        Self::stopped("The function is nested too deeply.")
    }

    // The messages of .NET's own exceptions

    /// `throw new Exception()`
    pub(crate) fn plain() -> Self {
        Self::new("Exception of type 'System.Exception' was thrown.")
    }

    pub(crate) fn null_reference() -> Self {
        Self::new("Object reference not set to an instance of an object.")
    }

    /// Indexing a `List` outside its bounds
    pub(crate) fn list_index() -> Self {
        Self::new(
            "Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')",
        )
    }

    pub(crate) fn list_insert() -> Self {
        Self::new("Index must be within the bounds of the List. (Parameter 'index')")
    }

    /// Indexing an array or a span outside its bounds
    pub(crate) fn array_index() -> Self {
        Self::new("Index was outside the bounds of the array.")
    }

    /// Making a collection with a negative capacity
    pub(crate) fn capacity() -> Self {
        Self::new("Specified argument was out of the range of valid values. (Parameter 'capacity')")
    }

    pub(crate) fn no_elements() -> Self {
        Self::new("Sequence contains no elements")
    }

    pub(crate) fn no_matching_element() -> Self {
        Self::new("Sequence contains no matching element")
    }

    pub(crate) fn key_not_found(key: impl Display) -> Self {
        Self::new(format!("The given key '{key}' was not present in the dictionary."))
    }

    pub(crate) fn duplicate_key(key: impl Display) -> Self {
        Self::new(format!("An item with the same key has already been added. Key: {key}"))
    }
}

impl Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Thrown(message) | Self::Stopped(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Exception {}

impl From<Exception> for sb_io::Error {
    fn from(e: Exception) -> Self {
        sb_io::Error::invalid_operation(e.to_string())
    }
}
