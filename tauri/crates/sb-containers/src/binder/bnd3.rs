use super::{
    current_version, file_header::narrow, read_count, read_magic, reader::BinderData, BinderFile, BinderFileHeader,
    BinderReader, Format,
};
use crate::ReadOptions;
use sb_io::{Reader, Result, SoulsFile, Writer};
use std::path::Path;

/// A general-purpose file container used before DS2. `F` is what it holds: whole files, or only their headers in a
/// [`Bnd3Reader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bnd3<F = BinderFile> {
    pub files: Vec<F>,
    /// A timestamp or version number, 8 characters maximum.
    pub version: String,
    pub format: Format,
    pub big_endian: bool,
    pub bit_big_endian: bool,
    /// Unknown; always 0 except in DeS where it's occasionally 0x80000000 (probably a byte).
    pub unk18: i32,
}

/// Reads the files of a BND3 one by one.
pub type Bnd3Reader = BinderReader<Bnd3<BinderFileHeader>>;

impl Default for Bnd3 {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            version: current_version(),
            format: Format::DEFAULT,
            big_endian: false,
            bit_big_endian: false,
            unk18: 0,
        }
    }
}

impl<F> Bnd3<F> {
    fn with_files<G>(self, convert: impl FnOnce(Vec<F>) -> Result<Vec<G>>) -> Result<Bnd3<G>> {
        Ok(Bnd3 {
            files: convert(self.files)?,
            version: self.version,
            format: self.format,
            big_endian: self.big_endian,
            bit_big_endian: self.bit_big_endian,
            unk18: self.unk18,
        })
    }

    fn write_header(&self, bw: &mut Writer, files: &[BinderFileHeader]) -> Result<()> {
        bw.big_endian = self.big_endian || self.format.forces_big_endian();

        bw.write_ascii("BND3", false);
        bw.write_fix_str(&self.version, 8, 0);

        // SoulsFormats passes the big-endian byte here where it reads with the bit one, so a binder in which they
        // differ can't always be read back. Kept as it is, to write the same files
        self.format.write(bw, self.big_endian);
        bw.write_bool(self.big_endian);
        bw.write_bool(self.bit_big_endian);
        bw.write_u8(0);

        bw.write_i32(super::count_i32(files.len())?);
        bw.reserve_i32("FileHeadersEnd")?;
        bw.write_i32(self.unk18);
        bw.write_i32(0);

        for (i, file) in files.iter().enumerate() {
            file.write_binder3(bw, self.format, self.bit_big_endian, i)?;
        }
        for (i, file) in files.iter().enumerate() {
            file.write_name(bw, self.format, false, i)?;
        }
        bw.fill_i32("FileHeadersEnd", narrow(bw.position())?)
    }
}

fn read_header(br: &mut Reader) -> Result<Bnd3<BinderFileHeader>> {
    br.assert_ascii(&["BND3"])?;
    let version = br.read_fix_str(8)?;

    let bit_big_endian = br.get_bool(0xE)?;
    let format = Format::read(br, bit_big_endian)?;
    let big_endian = br.read_bool()?;
    br.assert_bool(bit_big_endian)?;
    br.assert_u8(&[0])?;

    br.big_endian = big_endian || format.forces_big_endian();

    let file_count = read_count(br)?;
    br.read_i32()?; // End of file headers, not including padding before data
    let unk18 = br.assert_i32(&[0, i32::MIN])?;
    br.assert_i32(&[0])?;

    let files =
        (0..file_count).map(|_| BinderFileHeader::read_binder3(br, format, bit_big_endian)).collect::<Result<_>>()?;
    Ok(Bnd3 { files, version, format, big_endian, bit_big_endian, unk18 })
}

impl SoulsFile for Bnd3 {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(read_magic(br) == Some(*b"BND3"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        read_header(br)?.with_files(|files| files.into_iter().map(|file| file.read_file(br)).collect())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let mut headers: Vec<_> = self.files.iter().map(BinderFileHeader::for_file).collect();
        self.write_header(bw, &headers)?;
        for (i, (header, file)) in headers.iter_mut().zip(&self.files).enumerate() {
            header.write_data(bw, &file.bytes)?;
            header.fill_binder3(bw, self.format, i)?;
        }
        Ok(())
    }
}

impl Bnd3Reader {
    pub fn open(path: &Path) -> Result<Self> {
        Self::new(BinderData::open(path)?, &ReadOptions::default())
    }

    /// The data can be inside a DCX.
    pub fn new(data: impl Into<BinderData>, options: &ReadOptions) -> Result<Self> {
        let (data, compression) = data.into().unwrap_dcx(options)?;
        Self::new_with(data, compression, options, read_header)
    }
}
