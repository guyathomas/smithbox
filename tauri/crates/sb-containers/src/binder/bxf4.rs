use super::{
    bnd4::{check_file_header_size, read_hash_table_offset},
    current_version, has_magic, hash_table, read_count, BinderFile, BinderFileHeader, BinderReader, Format,
};
use crate::{file::with_dcx_fallback, DcxType, ReadOptions};
use sb_io::{Reader, Result, Writer};
use std::path::Path;

/// A general-purpose file container in two parts, used since DS2. `F` is what it holds: whole files, or only their
/// headers in a [`Bxf4Reader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bxf4<F = BinderFile> {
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
    /// Whether a header with a hash table ends on a 0x10 boundary: not in Bloodborne, but in the later games.
    pub pad_header_end: bool,
}

/// Reads the files of a BXF4 one by one.
pub type Bxf4Reader = BinderReader<Bxf4<BinderFileHeader>>;

impl Default for Bxf4 {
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
            pad_header_end: true,
        }
    }
}

impl<F> Bxf4<F> {
    fn with_files<G>(self, convert: impl FnOnce(Vec<F>) -> Result<Vec<G>>) -> Result<Bxf4<G>> {
        Ok(Bxf4 {
            files: convert(self.files)?,
            version: self.version,
            format: self.format,
            unk04: self.unk04,
            unk05: self.unk05,
            big_endian: self.big_endian,
            bit_big_endian: self.bit_big_endian,
            unicode: self.unicode,
            extended: self.extended,
            pad_header_end: self.pad_header_end,
        })
    }

    fn write_bdf_header(&self, bw: &mut Writer) {
        bw.big_endian = self.big_endian;
        bw.write_ascii("BDF4", false);
        bw.write_bool(self.unk04);
        bw.write_bool(self.unk05);
        bw.write_bytes(&[0; 3]);
        bw.write_bool(self.big_endian);
        bw.write_bool(!self.bit_big_endian);
        bw.write_u8(0);
        bw.write_i32(0);
        bw.write_i64(0x30);
        bw.write_fix_str(&self.version, 8, 0);
        bw.write_i64(0);
        bw.write_i64(0);
    }

    fn write_bhf_header(&self, bw: &mut Writer, files: &[BinderFileHeader]) -> Result<()> {
        bw.big_endian = self.big_endian;

        bw.write_ascii("BHF4", false);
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
        bw.write_i64(0);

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
            if self.pad_header_end {
                bw.pad(0x10)?;
            }
            Ok(())
        } else {
            bw.fill_i64("HashTableOffset", 0)
        }
    }
}

/// The values of this header don't always match those of the BHF, but nothing uses them, so they aren't kept.
fn read_bdf_header(br: &mut Reader) -> Result<()> {
    br.assert_ascii(&["BDF4"])?;
    br.read_bool()?; // Unk04
    br.read_bool()?; // Unk05
    br.assert_u8(&[0])?;
    br.assert_u8(&[0])?;
    br.assert_u8(&[0])?;
    br.big_endian = br.read_bool()?;
    br.read_bool()?; // Not bit-big-endian
    br.assert_u8(&[0])?;
    br.assert_i32(&[0])?;
    br.assert_i64(&[0x30, 0x40])?; // Header size, pretty sure 0x40 is just a mistake
    br.read_fix_str(8)?; // Version
    br.assert_i64(&[0])?;
    br.assert_i64(&[0])?;
    Ok(())
}

fn read_bhf_header(br: &mut Reader) -> Result<Bxf4<BinderFileHeader>> {
    br.assert_ascii(&["BHF4"])?;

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
    br.assert_i64(&[0])?;

    let unicode = br.read_bool()?;
    let format = Format::read(br, bit_big_endian)?;
    let extended = br.assert_u8(&[0, 4])?;
    br.assert_u8(&[0])?;

    check_file_header_size(format, file_header_size)?;
    br.assert_i32(&[0])?;
    read_hash_table_offset(br, extended)?;

    let files = (0..file_count)
        .map(|_| BinderFileHeader::read_binder4(br, format, bit_big_endian, unicode))
        .collect::<Result<_>>()?;
    Ok(Bxf4 {
        files,
        version,
        format,
        unk04,
        unk05,
        big_endian,
        bit_big_endian,
        unicode,
        extended,
        // One that ends off a 0x10 boundary wasn't padded; one that ends on it was, or didn't need it
        pad_header_end: br.length() % 0x10 == 0,
    })
}

impl Bxf4 {
    pub fn is_bhd(data: &[u8], options: &ReadOptions) -> bool {
        has_magic(data, b"BHF4", options)
    }

    pub fn is_bdt(data: &[u8], options: &ReadOptions) -> bool {
        has_magic(data, b"BDF4", options)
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
        self.write_bdf_header(&mut bdt);
        let mut headers: Vec<_> = self.files.iter().map(BinderFileHeader::for_file).collect();
        self.write_bhf_header(&mut bhd, &headers)?;
        for (i, (header, file)) in headers.iter_mut().zip(&self.files).enumerate() {
            header.write_data(&mut bdt, &file.bytes)?;
            header.fill_binder4(&mut bhd, self.format, i)?;
        }
        Ok((bhd.finish()?, bdt.finish()?))
    }
}

impl Bxf4<BinderFileHeader> {
    /// Reads only a header (BHD), for data (BDT) that is too large to be read whole.
    pub fn read_header(bhd: &[u8], options: &ReadOptions) -> Result<Self> {
        let mut br = Reader::new(false, bhd);
        br.ignore_asserts = options.ignore_asserts;
        read_bhf_header(&mut br)
    }
}

impl Bxf4Reader {
    pub fn open(bhd_path: &Path, bdt_path: &Path, options: &ReadOptions) -> Result<Self> {
        Self::new(&std::fs::read(bhd_path)?, std::fs::read(bdt_path)?, options)
    }

    pub fn new(bhd: &[u8], bdt: Vec<u8>, options: &ReadOptions) -> Result<Self> {
        Self::new_with(bdt, DcxType::None, options, |bdt| {
            read_bdf_header(bdt)?;
            Bxf4::read_header(bhd, options)
        })
    }
}
