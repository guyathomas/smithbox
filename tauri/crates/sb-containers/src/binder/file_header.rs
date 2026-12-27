use super::{BinderFile, FileFlags, Format};
use crate::{
    dcx,
    file::{inner_dcx_fallback, ReadOptions},
    DcxType,
};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Where a file is in a binder, without its contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinderFileHeader {
    pub flags: FileFlags,
    /// -1 if the binder's format has no IDs.
    pub id: i32,
    /// None if the binder's format has no names.
    pub name: Option<String>,
    /// How to compress the file when writing it. Unknown until then: a header that was read always has Zlib.
    pub compression_type: DcxType,
    pub compressed_size: i64,
    /// -1 if the binder's format has no compression.
    pub uncompressed_size: i64,
    pub data_offset: i64,
}

impl BinderFileHeader {
    /// A header for a file whose data isn't written yet.
    pub(super) fn for_file(file: &BinderFile) -> Self {
        Self {
            flags: file.flags,
            id: file.id,
            name: file.name.clone(),
            compression_type: file.compression_type,
            compressed_size: -1,
            uncompressed_size: -1,
            data_offset: -1,
        }
    }

    pub(super) fn read_binder3(br: &mut Reader, format: Format, bit_big_endian: bool) -> Result<Self> {
        let flags = read_flags(br, bit_big_endian)?;
        let compressed_size = br.read_i32()?.into();
        let data_offset = if format.has_long_offsets() { br.read_i64()? } else { br.read_u32()?.into() };
        let id = if format.has_ids() { br.read_i32()? } else { -1 };
        let mut name = None;
        if format.has_names() {
            let offset = br.read_i32()?;
            name = Some(br.get_shift_jis(offset.into())?);
        }
        let uncompressed_size = if format.has_compression() { br.read_i32()?.into() } else { -1 };
        Ok(Self { flags, id, name, compression_type: DcxType::Zlib, compressed_size, uncompressed_size, data_offset })
    }

    pub(super) fn read_binder4(br: &mut Reader, format: Format, bit_big_endian: bool, unicode: bool) -> Result<Self> {
        let flags = read_flags(br, bit_big_endian)?;
        br.assert_i32(&[-1])?;
        let compressed_size = br.read_i64()?;
        let uncompressed_size = if format.has_compression() { br.read_i64()? } else { -1 };
        let data_offset = if format.has_long_offsets() { br.read_i64()? } else { br.read_u32()?.into() };
        let mut id = if format.has_ids() { br.read_i32()? } else { -1 };
        let mut name = None;
        if format.has_names() {
            let offset = br.read_u32()?.into();
            name = Some(if unicode { br.get_utf16(offset)? } else { br.get_shift_jis(offset)? });
        }
        // Only in PC save files. It isn't really an ID, but it is non-zero in some cases
        if format == Format::NAMES1 {
            id = br.read_i32()?;
            br.assert_i32(&[0])?;
        }
        Ok(Self { flags, id, name, compression_type: DcxType::Zlib, compressed_size, uncompressed_size, data_offset })
    }

    /// The file's data as it is stored, compressed or not.
    pub fn stored_bytes<'a>(&self, data: &'a [u8]) -> Result<&'a [u8]> {
        let size = usize::try_from(self.compressed_size).map_err(|_| {
            Error::invalid_data(format!("Unexpected size of a file in a binder: {}", self.compressed_size))
        })?;
        Reader::new(false, data).get_bytes(self.data_offset, size)
    }

    /// The file's contents, decompressed if necessary, and the compression they had.
    pub fn contents<'a>(&self, data: &'a [u8], options: &ReadOptions) -> Result<(Cow<'a, [u8]>, DcxType)> {
        self.unpack(self.stored_bytes(data)?, options)
    }

    /// The contents of a file from its data as it is stored, as [`contents`](Self::contents).
    pub fn unpack<'a>(&self, stored: &'a [u8], options: &ReadOptions) -> Result<(Cow<'a, [u8]>, DcxType)> {
        if self.flags.is_compressed() {
            let (contents, compression_type) = dcx::decompress_with(stored, options)?;
            Ok((Cow::Owned(contents), compression_type))
        } else {
            Ok((Cow::Borrowed(stored), DcxType::Zlib))
        }
    }

    pub(super) fn read_file(self, br: &Reader) -> Result<BinderFile> {
        let options = ReadOptions { ignore_asserts: br.ignore_asserts, dcx_fallback: inner_dcx_fallback() };
        let (bytes, compression_type) = self.contents(br.data(), &options)?;
        Ok(BinderFile { flags: self.flags, id: self.id, name: self.name, bytes: bytes.into_owned(), compression_type })
    }

    pub(super) fn write_binder3(&self, bw: &mut Writer, format: Format, bit_big_endian: bool, i: usize) -> Result<()> {
        write_flags(self.flags, bw, bit_big_endian);
        bw.reserve_i32(format!("FileCompressedSize{i}"))?;
        reserve_data_offset(bw, format, i)?;
        if format.has_ids() {
            bw.write_i32(self.id);
        }
        if format.has_names() {
            bw.reserve_i32(format!("FileNameOffset{i}"))?;
        }
        if format.has_compression() {
            bw.reserve_i32(format!("FileUncompressedSize{i}"))?;
        }
        Ok(())
    }

    pub(super) fn write_binder4(&self, bw: &mut Writer, format: Format, bit_big_endian: bool, i: usize) -> Result<()> {
        write_flags(self.flags, bw, bit_big_endian);
        bw.write_i32(-1);
        bw.reserve_i64(format!("FileCompressedSize{i}"))?;
        if format.has_compression() {
            bw.reserve_i64(format!("FileUncompressedSize{i}"))?;
        }
        reserve_data_offset(bw, format, i)?;
        if format.has_ids() {
            bw.write_i32(self.id);
        }
        if format.has_names() {
            bw.reserve_i32(format!("FileNameOffset{i}"))?;
        }
        if format == Format::NAMES1 {
            bw.write_i32(self.id);
            bw.write_i32(0);
        }
        Ok(())
    }

    pub(super) fn write_name(&self, bw: &mut Writer, format: Format, unicode: bool, i: usize) -> Result<()> {
        if format.has_names() {
            // As in SoulsFormats; only the hash table can't do without the name
            let name = self.name.as_deref().unwrap_or_default();
            bw.fill_i32(format!("FileNameOffset{i}"), narrow(bw.position())?)?;
            if unicode {
                bw.write_utf16(name, true);
            } else {
                bw.write_shift_jis(name, true);
            }
        }
        Ok(())
    }

    /// Writes the file's contents, compressed if its flags say so.
    pub(super) fn write_data(&mut self, bw: &mut Writer, bytes: &[u8]) -> Result<()> {
        if !bytes.is_empty() {
            bw.pad(0x10)?;
        }
        self.data_offset = bw.position();
        self.uncompressed_size = bytes.len() as i64;
        if self.flags.is_compressed() {
            let compressed = dcx::compress(bytes, self.compression_type)?;
            self.compressed_size = compressed.len() as i64;
            bw.write_bytes(&compressed);
        } else {
            self.compressed_size = bytes.len() as i64;
            bw.write_bytes(bytes);
        }
        Ok(())
    }

    pub(super) fn fill_binder3(&self, bw: &mut Writer, format: Format, i: usize) -> Result<()> {
        bw.fill_i32(format!("FileCompressedSize{i}"), narrow(self.compressed_size)?)?;
        if format.has_compression() {
            bw.fill_i32(format!("FileUncompressedSize{i}"), narrow(self.uncompressed_size)?)?;
        }
        self.fill_data_offset(bw, format, i)
    }

    pub(super) fn fill_binder4(&self, bw: &mut Writer, format: Format, i: usize) -> Result<()> {
        bw.fill_i64(format!("FileCompressedSize{i}"), self.compressed_size)?;
        if format.has_compression() {
            bw.fill_i64(format!("FileUncompressedSize{i}"), self.uncompressed_size)?;
        }
        self.fill_data_offset(bw, format, i)
    }

    fn fill_data_offset(&self, bw: &mut Writer, format: Format, i: usize) -> Result<()> {
        let name = format!("FileDataOffset{i}");
        if format.has_long_offsets() {
            bw.fill_i64(name, self.data_offset)
        } else {
            bw.fill_u32(name, narrow(self.data_offset)?)
        }
    }
}

fn read_flags(br: &mut Reader, bit_big_endian: bool) -> Result<FileFlags> {
    let flags = FileFlags::read(br, bit_big_endian)?;
    for _ in 0..3 {
        br.assert_u8(&[0])?;
    }
    Ok(flags)
}

fn write_flags(flags: FileFlags, bw: &mut Writer, bit_big_endian: bool) {
    flags.write(bw, bit_big_endian);
    bw.write_bytes(&[0; 3]);
}

fn reserve_data_offset(bw: &mut Writer, format: Format, i: usize) -> Result<()> {
    if format.has_long_offsets() {
        bw.reserve_i64(format!("FileDataOffset{i}"))
    } else {
        bw.reserve_u32(format!("FileDataOffset{i}"))
    }
}

/// SoulsFormats cuts these values off, which makes a binder that can't be read back.
pub(super) fn narrow<T: TryFrom<i64>>(value: i64) -> Result<T> {
    T::try_from(value).map_err(|_| Error::invalid_operation("The binder is too large for the offsets of its format."))
}
