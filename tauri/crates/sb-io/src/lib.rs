//! Endian-aware binary reading and writing. The Rust counterpart of SoulsFormats' `BinaryReaderEx` and
//! `BinaryWriterEx`; behaviour (assertions, padding, reservation bytes, string termination) matches them, so a
//! format ported line by line writes the same bytes.

pub mod encoding;
mod error;
mod file;
pub mod numerics;
pub mod random;
mod reader;
mod types;
mod writer;

pub use error::{Error, Result};
pub use file::SoulsFile;
pub use numerics::Matrix4x4;
pub use reader::Reader;
pub use types::{Color, Quaternion, Vector2, Vector3, Vector4};
pub use writer::Writer;
