//! Binders, which hold several files: BND3 and BND4 in one file, BXF3 and BXF4 split into a header (BHD) and data
//! (BDT).

mod bnd3;
mod bnd4;
mod bxf3;
mod bxf4;
mod file_header;
mod hash_table;
mod reader;

pub use bnd3::{Bnd3, Bnd3Reader};
pub use bnd4::{Bnd4, Bnd4Reader};
pub use bxf3::{Bxf3, Bxf3Reader};
pub use bxf4::{Bxf4, Bxf4Reader};
pub use file_header::BinderFileHeader;
pub use reader::BinderReader;

use crate::{file::ReadOptions, DcxType};
use bitflags::bitflags;
use chrono::{Datelike, Local, NaiveDateTime, Timelike};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

bitflags! {
    /// Which fields the headers of the files have.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct Format: u8 {
        /// File is big-endian regardless of the big-endian byte.
        const BIG_ENDIAN = 0b0000_0001;
        /// Files have ID numbers.
        const IDS = 0b0000_0010;
        /// Files have name strings; Names2 may or may not be set. Perhaps the distinction is related to whether it's
        /// a full path or just the filename?
        const NAMES1 = 0b0000_0100;
        /// Files have name strings; Names1 may or may not be set.
        const NAMES2 = 0b0000_1000;
        /// File data offsets are 64-bit.
        const LONG_OFFSETS = 0b0001_0000;
        /// Files may be compressed.
        const COMPRESSION = 0b0010_0000;
        const FLAG6 = 0b0100_0000;
        const FLAG7 = 0b1000_0000;
    }
}

bitflags! {
    /// Flags of a single file.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct FileFlags: u8 {
        /// File is compressed.
        const COMPRESSED = 0b0000_0001;
        const FLAG1 = 0b0000_0010;
        const FLAG2 = 0b0000_0100;
        const FLAG3 = 0b0000_1000;
        const FLAG4 = 0b0001_0000;
        const FLAG5 = 0b0010_0000;
        const FLAG6 = 0b0100_0000;
        const FLAG7 = 0b1000_0000;
    }
}

impl Format {
    /// What new binders have.
    pub const DEFAULT: Self = Self::IDS.union(Self::NAMES1).union(Self::NAMES2).union(Self::COMPRESSION);

    pub(crate) fn read(br: &mut Reader, bit_big_endian: bool) -> Result<Self> {
        let raw = br.read_u8()?;
        let as_is = bit_big_endian || raw & 1 != 0 && raw & 0b1000_0000 == 0;
        Ok(Self::from_bits_retain(if as_is { raw } else { raw.reverse_bits() }))
    }

    pub(crate) fn write(self, bw: &mut Writer, bit_big_endian: bool) {
        let as_is = bit_big_endian || self.forces_big_endian();
        bw.write_u8(if as_is { self.bits() } else { self.bits().reverse_bits() });
    }

    pub fn forces_big_endian(self) -> bool {
        self.contains(Self::BIG_ENDIAN)
    }

    pub fn has_ids(self) -> bool {
        self.contains(Self::IDS)
    }

    pub fn has_names(self) -> bool {
        self.intersects(Self::NAMES1.union(Self::NAMES2))
    }

    pub fn has_long_offsets(self) -> bool {
        self.contains(Self::LONG_OFFSETS)
    }

    pub fn has_compression(self) -> bool {
        self.contains(Self::COMPRESSION)
    }

    /// Size of each file header of a BND4 or BXF4.
    pub fn bnd4_file_header_size(self) -> i64 {
        0x10 + if self.has_long_offsets() { 8 } else { 4 }
            + if self.has_compression() { 8 } else { 0 }
            + if self.has_ids() { 4 } else { 0 }
            + if self.has_names() { 4 } else { 0 }
            + if self == Self::NAMES1 { 8 } else { 0 }
    }
}

impl FileFlags {
    fn read(br: &mut Reader, bit_big_endian: bool) -> Result<Self> {
        let raw = br.read_u8()?;
        Ok(Self::from_bits_retain(if bit_big_endian { raw } else { raw.reverse_bits() }))
    }

    fn write(self, bw: &mut Writer, bit_big_endian: bool) {
        bw.write_u8(if bit_big_endian { self.bits() } else { self.bits().reverse_bits() });
    }

    pub fn is_compressed(self) -> bool {
        self.contains(Self::COMPRESSED)
    }
}

/// A file in a binder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinderFile {
    pub flags: FileFlags,
    /// Only stored if the binder's format has IDs; -1 otherwise.
    pub id: i32,
    /// Only stored if the binder's format has names; None otherwise.
    pub name: Option<String>,
    /// The contents, decompressed if the flags say the file is compressed.
    pub bytes: Vec<u8>,
    /// How the file is compressed, if the flags say it is.
    pub compression_type: DcxType,
}

impl BinderFile {
    pub fn new(flags: FileFlags, id: i32, name: Option<String>, bytes: Vec<u8>) -> Self {
        Self { flags, id, name, bytes, compression_type: DcxType::Zlib }
    }
}

impl Default for BinderFile {
    fn default() -> Self {
        Self::new(FileFlags::FLAG1, -1, None, Vec::new())
    }
}

/// What all kinds of binders have in common.
pub trait Binder {
    fn format(&self) -> Format;
    fn version(&self) -> &str;
    fn files(&self) -> &[BinderFile];
    fn files_mut(&mut self) -> &mut Vec<BinderFile>;
}

macro_rules! impl_binder {
    ($($binder:ident),+) => {
        $(impl Binder for $binder {
            fn format(&self) -> Format {
                self.format
            }

            fn version(&self) -> &str {
                &self.version
            }

            fn files(&self) -> &[BinderFile] {
                &self.files
            }

            fn files_mut(&mut self) -> &mut Vec<BinderFile> {
                &mut self.files
            }
        })+
    };
}

impl_binder!(Bnd3, Bnd4, Bxf3, Bxf4);

/// The version FromSoftware's tools would give a binder made at this time.
pub fn binder_timestamp(time: NaiveDateTime) -> Result<String> {
    let year = time.year() - 2000;
    if !(0..=99).contains(&year) {
        return Err(Error::invalid_operation("BND timestamp year must be between 2000 and 2099 inclusive."));
    }
    let letter = |n: u32| char::from(b'A' + n as u8);
    Ok(format!("{year:02}{}{}{}{}", letter(time.month()), time.day(), letter(time.hour()), time.minute()))
}

/// The version of a new binder.
fn current_version() -> String {
    // Falls back to an empty version, which the games accept, when the clock is outside the century
    binder_timestamp(Local::now().naive_local()).unwrap_or_default()
}

fn read_magic(br: &mut Reader) -> Option<[u8; 4]> {
    br.get_bytes(0, 4).ok()?.try_into().ok()
}

/// Whether the data, or what is inside it if it is a DCX, starts with the four bytes.
fn has_magic(data: &[u8], magic: &[u8; 4], options: &ReadOptions) -> bool {
    crate::dcx::unwrap_dcx(data, options).is_ok_and(|(data, _)| data.starts_with(magic))
}

fn read_count(br: &mut Reader) -> Result<usize> {
    let count = br.read_i32()?;
    usize::try_from(count).map_err(|_| Error::invalid_data(format!("Unexpected number of files in a binder: {count}")))
}

fn count_i32(count: usize) -> Result<i32> {
    i32::try_from(count).map_err(|_| Error::invalid_operation("There are too many files for a binder."))
}
