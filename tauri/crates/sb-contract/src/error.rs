use std::path::Path;

use sb_fields::FieldError;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub type Result<T, E = AppError> = std::result::Result<T, E>;

/// Why a command failed. The page shows `message`, which is already in the user's language, and decides by `code`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    /// For the log and a bug report, such as the file and the offset in it.
    pub details: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum ErrorCode {
    /// The input is wrong: an argument, a value that was typed, a damaged file.
    Invalid,
    /// The project, object or command isn't there (any more).
    NotFound,
    /// The data of that editor isn't loaded.
    NotLoaded,
    /// Not allowed right now, for the reason in the message.
    Refused,
    /// A file that was kept from being written until the user decides. The Game File Check window asks.
    Held,
    /// The document was changed in the meantime.
    Conflict,
    Unsupported,
    Cancelled,
    /// A file couldn't be read or written.
    Io,
    /// A fault in the program.
    Internal,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), details: None }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Invalid, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn not_loaded(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotLoaded, message)
    }

    pub fn refused(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Refused, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message)
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unsupported, message)
    }

    pub fn cancelled() -> Self {
        Self::new(ErrorCode::Cancelled, "Cancelled")
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// Adds a line to the details, in front of what is there.
    #[must_use]
    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        let details = details.into();
        self.details = Some(match self.details {
            Some(inner) => format!("{details}\n{inner}"),
            None => details,
        });
        self
    }
}

impl From<sb_io::Error> for AppError {
    fn from(error: sb_io::Error) -> Self {
        use sb_io::Error as E;
        match error {
            E::Io(error) => error.into(),
            E::Unsupported(message) => Self::unsupported(message),
            // These three say what is wrong with the file, or with the object that should become one
            E::InvalidData(_) | E::OutOfBounds { .. } | E::InvalidOperation(_) => Self::invalid(error.to_string()),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        // A missing file is Io too: NotFound tells the page that an object it shows is gone
        Self::new(ErrorCode::Io, error.to_string()).with_details(format!("{:?}", error.kind()))
    }
}

impl From<FieldError> for AppError {
    fn from(error: FieldError) -> Self {
        Self::invalid(error.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        match error.is_io() {
            true => Self::new(ErrorCode::Io, error.to_string()),
            false => Self::invalid(error.to_string()),
        }
    }
}

/// Names the file an error came from: `read(path).in_file(path)?`
pub trait InFile<T> {
    fn in_file(self, path: impl AsRef<Path>) -> Result<T>;
}

impl<T, E: Into<AppError>> InFile<T> for Result<T, E> {
    fn in_file(self, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|error| error.into().with_details(path.as_ref().display().to_string()))
    }
}
