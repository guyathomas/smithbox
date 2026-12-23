use super::{
    current_version, has_magic, read_count, reader::BinderData, BinderFile, BinderFileHeader, BinderReader, Format,
};
use crate::{file::with_dcx_fallback, DcxType, ReadOptions};
use sb_io::{Reader, Result, Writer};
use std::path::Path;

/// A general-purpose file container in two parts, used before DS2. `F` is what it holds: whole files, or only their
/// headers in a [`Bxf3Reader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bxf3<F = BinderFile> {
    pub files: Vec<F>,
    /// A timestamp or version number, 8 characters maximum.
    pub version: String,
    pub format: Format,
    pub big_endian: bool,
    pub bit_big_endian: bool,
}

/// Reads the files of a BXF3 one by one.
pub type Bxf3Reader = BinderReader<Bxf3<BinderFileHeader>>;

impl Default for Bxf3 {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            version: current_version(),
            format: Format::DEFAULT,
            big_endian: false,
            bit_big_endian: false,
        }
    }
}

impl<F> Bxf3<F> {
    fn with_files<G>(self, convert: impl FnOnce(Vec<F>) -> Result<Vec<G>>) -> Result<Bxf3<G>> {
        Ok(Bxf3 {
            files: convert(self.files)?,
            version: self.version,
            format: self.format,
            big_endian: self.big_endian,
            bit_big_endian: self.bit_big_endian,
        })
    }

    fn write_bhf_header(&self, bw: &mut Writer, files: &[BinderFileHeader]) -> Result<()> {
        bw.big_endian = self.big_endian || self.format.forces_big_endian();

        bw.write_ascii("BHF3", false);
        bw.write_fix_str(&self.version, 8, 0);

        self.format.write(bw, self.bit_big_endian);
        // SoulsFormats doesn't write the two big-endian bytes, so a header that has them set can only be read back if
        // the format forces big-endian. Kept as it is, to write the same files
        bw.write_bytes(&[0; 3]);

        bw.write_i32(super::count_i32(files.len())?);
        bw.write_i32(0);
        bw.write_i32(0);
        bw.write_i32(0);

        for (i, file) in files.iter().enumerate() {
            file.write_binder3(bw, self.format, self.bit_big_endian, i)?;
        }
        for (i, file) in files.iter().enumerate() {
            file.write_name(bw, self.format, false, i)?;
        }
        Ok(())
    }
}

fn read_bdf_header(br: &mut Reader) -> Result<()> {
    br.assert_ascii(&["BDF3"])?;
    br.read_fix_str(8)?; // Version
    br.assert_i32(&[0])?;
    Ok(())
}

fn read_bhf_header(br: &mut Reader) -> Result<Bxf3<BinderFileHeader>> {
    br.assert_ascii(&["BHF3"])?;
    let version = br.read_fix_str(8)?;

    let bit_big_endian = br.get_bool(0xE)?;
    let format = Format::read(br, bit_big_endian)?;
    let big_endian = br.read_bool()?;
    br.assert_bool(bit_big_endian)?;
    br.assert_u8(&[0])?;

    br.big_endian = big_endian || format.forces_big_endian();

    let file_count = read_count(br)?;
    br.assert_i32(&[0])?;
    br.assert_i32(&[0])?;
    br.assert_i32(&[0])?;

    let files =
        (0..file_count).map(|_| BinderFileHeader::read_binder3(br, format, bit_big_endian)).collect::<Result<_>>()?;
    Ok(Bxf3 { files, version, format, big_endian, bit_big_endian })
}

impl Bxf3 {
    pub fn is_bhd(data: &[u8]) -> bool {
        has_magic(data, b"BHF3").unwrap_or(false)
    }

    pub fn is_bdt(data: &[u8]) -> bool {
        has_magic(data, b"BDF3").unwrap_or(false)
    }

    /// Reads a header (BHD) and its data (BDT).
    pub fn read(bhd: &[u8], bdt: &[u8]) -> Result<Self> {
        Self::read_with(bhd, bdt, &ReadOptions::default())
    }

    pub fn read_with(bhd: &[u8], bdt: &[u8], options: &ReadOptions) -> Result<Self> {
        let (mut bhd, mut bdt) = (Reader::new(false, bhd), Reader::new(false, bdt));
        bhd.ignore_asserts = options.ignore_asserts;
        bdt.ignore_asserts = options.ignore_asserts;
        with_dcx_fallback(options.dcx_fallback, || Self::read_from(&mut bhd, &mut bdt))
    }

    pub fn read_from(bhd: &mut Reader, bdt: &mut Reader) -> Result<Self> {
        read_bdf_header(bdt)?;
        read_bhf_header(bhd)?.with_files(|files| files.into_iter().map(|file| file.read_file(bdt)).collect())
    }

    /// Writes the header (BHD) and its data (BDT).
    pub fn write(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        let (mut bhd, mut bdt) = (Writer::new(false), Writer::new(false));
        bdt.write_ascii("BDF3", false);
        bdt.write_fix_str(&self.version, 8, 0);
        bdt.write_i32(0);

        let mut headers: Vec<_> = self.files.iter().map(BinderFileHeader::for_file).collect();
        self.write_bhf_header(&mut bhd, &headers)?;
        for (i, (header, file)) in headers.iter_mut().zip(&self.files).enumerate() {
            header.write_data(&mut bdt, &file.bytes)?;
            header.fill_binder3(&mut bhd, self.format, i)?;
        }
        Ok((bhd.finish()?, bdt.finish()?))
    }
}

impl Bxf3Reader {
    pub fn open(bhd_path: &Path, bdt_path: &Path) -> Result<Self> {
        Self::new(&std::fs::read(bhd_path)?, BinderData::open(bdt_path)?, &ReadOptions::default())
    }

    pub fn new(bhd: &[u8], bdt: impl Into<BinderData>, options: &ReadOptions) -> Result<Self> {
        Self::new_with(bdt.into(), DcxType::None, options, |bdt| {
            read_bdf_header(bdt)?;
            let mut br = Reader::new(false, bhd);
            br.ignore_asserts = options.ignore_asserts;
            read_bhf_header(&mut br)
        })
    }
}
