use super::{
    current_version, hash_table, read_count, read_magic, reader::BinderData, BinderFile, BinderFileHeader,
    BinderReader, Format,
};
use crate::ReadOptions;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use std::path::Path;

/// A general-purpose file container used since DS2. `F` is what it holds: whole files, or only their headers in a
/// [`Bnd4Reader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bnd4<F = BinderFile> {
    pub files: Vec<F>,
    /// A timestamp or version number, 8 characters maximum.
    pub version: String,
    pub format: Format,
    pub unk04: bool,
    pub unk05: bool,
    pub big_endian: bool,
    pub bit_big_endian: bool,
    /// Whether to encode filenames as UTF-16 or Shift JIS.
    pub unicode: bool,
    /// Indicates presence of filename hash table (when it is 4).
    pub extended: u8,
}

/// Reads the files of a BND4 one by one.
pub type Bnd4Reader = BinderReader<Bnd4<BinderFileHeader>>;

impl Default for Bnd4 {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            version: current_version(),
            format: Format::DEFAULT,
            unk04: false,
            unk05: false,
            big_endian: false,
            bit_big_endian: false,
            unicode: true,
            extended: 4,
        }
    }
}

impl<F> Bnd4<F> {
    fn with_files<G>(self, convert: impl FnOnce(Vec<F>) -> Result<Vec<G>>) -> Result<Bnd4<G>> {
        Ok(Bnd4 {
            files: convert(self.files)?,
            version: self.version,
            format: self.format,
            unk04: self.unk04,
            unk05: self.unk05,
            big_endian: self.big_endian,
            bit_big_endian: self.bit_big_endian,
            unicode: self.unicode,
            extended: self.extended,
        })
    }

    fn write_header(&self, bw: &mut Writer, files: &[BinderFileHeader]) -> Result<()> {
        bw.big_endian = self.big_endian;

        bw.write_ascii("BND4", false);
        bw.write_bool(self.unk04);
        bw.write_bool(self.unk05);
        bw.write_bytes(&[0; 3]);
        bw.write_bool(self.big_endian);
        bw.write_bool(!self.bit_big_endian);
        bw.write_u8(0);

        bw.write_i32(super::count_i32(files.len())?);
        bw.write_i64(0x40);
        bw.write_fix_str(&self.version, 8, 0);
        bw.write_i64(self.format.bnd4_file_header_size());
        bw.reserve_i64("HeadersEnd")?;

        bw.write_bool(self.unicode);
        self.format.write(bw, self.bit_big_endian);
        bw.write_u8(self.extended);
        bw.write_u8(0);

        bw.write_i32(0);
        bw.reserve_i64("HashTableOffset")?;

        for (i, file) in files.iter().enumerate() {
            file.write_binder4(bw, self.format, self.bit_big_endian, i)?;
        }
        for (i, file) in files.iter().enumerate() {
            file.write_name(bw, self.format, self.unicode, i)?;
        }

        if self.extended == 4 {
            bw.pad(0x8)?;
            bw.fill_i64("HashTableOffset", bw.position())?;
            hash_table::write(bw, files)?;
        } else {
            bw.fill_i64("HashTableOffset", 0)?;
        }
        bw.fill_i64("HeadersEnd", bw.position())
    }
}

fn read_header(br: &mut Reader) -> Result<Bnd4<BinderFileHeader>> {
    br.assert_ascii(&["BND4"])?;

    let unk04 = br.read_bool()?;
    let unk05 = br.read_bool()?;
    br.assert_u8(&[0])?;
    br.assert_u8(&[0])?;

    br.assert_u8(&[0])?;
    let big_endian = br.read_bool()?;
    let bit_big_endian = !br.read_bool()?;
    br.assert_u8(&[0])?;

    br.big_endian = big_endian;

    let file_count = read_count(br)?;
    br.assert_i64(&[0x40])?; // Header size
    let version = br.read_fix_str(8)?;
    let file_header_size = br.read_i64()?;
    br.read_i64()?; // Headers end (includes hash table)

    let unicode = br.read_bool()?;
    let format = Format::read(br, bit_big_endian)?;
    let extended = br.assert_u8(&[0, 1, 4, 0x80])?;
    br.assert_u8(&[0])?;

    br.assert_i32(&[0])?;
    read_hash_table_offset(br, extended)?;
    check_file_header_size(format, file_header_size)?;

    let files = (0..file_count)
        .map(|_| BinderFileHeader::read_binder4(br, format, bit_big_endian, unicode))
        .collect::<Result<_>>()?;
    Ok(Bnd4 { files, version, format, unk04, unk05, big_endian, bit_big_endian, unicode, extended })
}

pub(super) fn read_hash_table_offset(br: &mut Reader, extended: u8) -> Result<()> {
    if extended == 4 {
        let offset = br.read_i64()?;
        br.at(offset, hash_table::skip)
    } else {
        br.assert_i64(&[0]).map(drop)
    }
}

pub(super) fn check_file_header_size(format: Format, size: i64) -> Result<()> {
    let expected = format.bnd4_file_header_size();
    if size == expected {
        return Ok(());
    }
    Err(Error::invalid_data(format!(
        "File header size for format {format:?} is expected to be 0x{expected:X}, but was 0x{size:X}"
    )))
}

impl SoulsFile for Bnd4 {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(read_magic(br) == Some(*b"BND4"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        read_header(br)?.with_files(|files| files.into_iter().map(|file| file.read_file(br)).collect())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let mut headers: Vec<_> = self.files.iter().map(BinderFileHeader::for_file).collect();
        self.write_header(bw, &headers)?;
        for (i, (header, file)) in headers.iter_mut().zip(&self.files).enumerate() {
            header.write_data(bw, &file.bytes)?;
            header.fill_binder4(bw, self.format, i)?;
        }
        Ok(())
    }
}

impl Bnd4Reader {
    pub fn open(path: &Path) -> Result<Self> {
        Self::new(BinderData::open(path)?, &ReadOptions::default())
    }

    /// The data can be inside a DCX.
    pub fn new(data: impl Into<BinderData>, options: &ReadOptions) -> Result<Self> {
        let (data, compression) = data.into().unwrap_dcx(options)?;
        Self::new_with(data, compression, options, read_header)
    }
}
