//! The error codes of the codec and the messages of what is built on it.

use std::fmt;

/// The result of a codec function.
pub type Result<T, E = CodecError> = std::result::Result<T, E>;

/// Why an image couldn't be read, converted or written, as a Windows error code. The C# application shows these codes
/// to the user, so they are the ones DirectXTex gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodecError(pub u32);

impl CodecError {
    /// The file or the image isn't what it says it is.
    pub const FAILED: Self = Self(0x8000_4005);
    /// The operation makes no sense with these sizes or formats.
    pub const INVALID_ARGUMENT: Self = Self(0x8007_0057);
    /// The image is too large.
    pub const OUT_OF_MEMORY: Self = Self(0x8007_000E);
    /// The header contradicts itself.
    pub const INVALID_DATA: Self = Self(0x8007_000D);
    /// The file ends before its pixels do.
    pub const END_OF_FILE: Self = Self(0x8007_0026);
    /// The format or the kind of texture isn't supported.
    pub const NOT_SUPPORTED: Self = Self(0x8007_0032);
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:08X}", self.0)
    }
}

impl std::error::Error for CodecError {}

/// Why a file couldn't be encoded, decoded or edited, in words for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureError(pub String);

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TextureError {}
