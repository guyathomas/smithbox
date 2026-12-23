//! DCX, the compressed wrapper around a single file.

use crate::{
    deflate::{deflate, inflate, read_zlib, read_zstd, write_zlib, write_zstd},
    oodle, Game, ReadOptions,
};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// How a file is compressed. The numbers in the names are header values that differ between games.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DcxType {
    /// A DCX that isn't recognized.
    #[default]
    Unknown,
    /// Not compressed.
    None,
    /// A plain zlib stream; not really DCX, but used for files in binders.
    Zlib,
    /// DCP header, chunked deflate. Used in ACE:R's TPFs. Can only be read.
    #[serde(rename = "DCP_EDGE")]
    DcpEdge,
    /// DCP header, deflate. Used in DeS's test maps.
    #[serde(rename = "DCP_DFLT")]
    DcpDflt,
    /// Zstandard. Used in the regulation of ER and NR.
    #[serde(rename = "DCX_ZSTD")]
    DcxZstd,
    /// DCX header, chunked deflate. Used in DeS.
    #[serde(rename = "DCX_EDGE")]
    DcxEdge,
    /// Deflate. Used in DS1 and DS2.
    #[serde(rename = "DCX_DFLT_10000_24_9")]
    DcxDflt10000_24_9,
    /// Deflate. Used in BB and DS3.
    #[serde(rename = "DCX_DFLT_10000_44_9")]
    DcxDflt10000_44_9,
    /// Deflate. Used for the backup regulation in DS3 saves.
    #[serde(rename = "DCX_DFLT_11000_44_8")]
    DcxDflt11000_44_8,
    /// Deflate. Used in Sekiro.
    #[serde(rename = "DCX_DFLT_11000_44_9")]
    DcxDflt11000_44_9,
    /// Deflate. Used in the regulation of ER and AC6.
    #[serde(rename = "DCX_DFLT_11000_44_9_15")]
    DcxDflt11000_44_9_15,
    /// Oodle Kraken. Used in Sekiro and ER.
    #[serde(rename = "DCX_KRAK")]
    DcxKrak,
    /// Oodle Kraken, higher level. Used in AC6 and NR.
    #[serde(rename = "DCX_KRAK_MAX")]
    DcxKrakMax,
}

impl DcxType {
    pub const ALL: [Self; 14] = [
        Self::Unknown,
        Self::None,
        Self::Zlib,
        Self::DcpEdge,
        Self::DcpDflt,
        Self::DcxZstd,
        Self::DcxEdge,
        Self::DcxDflt10000_24_9,
        Self::DcxDflt10000_44_9,
        Self::DcxDflt11000_44_8,
        Self::DcxDflt11000_44_9,
        Self::DcxDflt11000_44_9_15,
        Self::DcxKrak,
        Self::DcxKrakMax,
    ];

    /// The type most files of a game have.
    pub fn default_for(game: Game) -> Option<Self> {
        match game {
            Game::Des => Some(Self::DcxEdge),
            Game::Ds1 | Game::Ds1r | Game::Ds2 | Game::Ds2s => Some(Self::DcxDflt10000_24_9),
            Game::Bb | Game::Ds3 => Some(Self::DcxDflt10000_44_9),
            Game::Sdt | Game::Er => Some(Self::DcxKrak),
            Game::Ac6 => Some(Self::DcxKrakMax),
            Game::Nr | Game::DbNt | Game::Db => None,
        }
    }

    /// The type to read a DCX with an unknown header as, when the project asks for that.
    pub fn fallback_for(game: Game) -> Option<Self> {
        match game {
            Game::Ds1 | Game::Ds1r | Game::Ds2 | Game::Ds2s => Some(Self::DcxDflt10000_24_9),
            Game::Bb | Game::Ds3 => Some(Self::DcxDflt10000_44_9),
            Game::Sdt => Some(Self::DcxDflt11000_44_9),
            Game::Er => Some(Self::DcxDflt11000_44_9_15),
            _ => None,
        }
    }
}

/// The header values that differ between the variants of the DCX header.
struct Variant {
    unk04: i32,
    unk10: i32,
    unk14: i32,
    format: &'static str,
    level: u8,
    unk38: u8,
}

impl Variant {
    fn dflt(dcx_type: DcxType) -> Option<Self> {
        let (unk04, unk10, level, unk38) = match dcx_type {
            DcxType::DcxDflt10000_24_9 => (0x10000, 0x24, 9, 0),
            DcxType::DcxDflt10000_44_9 => (0x10000, 0x44, 9, 0),
            DcxType::DcxDflt11000_44_8 => (0x11000, 0x44, 8, 0),
            DcxType::DcxDflt11000_44_9 => (0x11000, 0x44, 9, 0),
            DcxType::DcxDflt11000_44_9_15 => (0x11000, 0x44, 9, 15),
            _ => return None,
        };
        Some(Self { unk04, unk10, unk14: unk10 + 8, format: "DFLT", level, unk38 })
    }

    fn zstd() -> Self {
        Self { unk04: 0x11000, unk10: 0x44, unk14: 0x4C, format: "ZSTD", level: 15, unk38: 0 }
    }

    fn krak(level: u8) -> Self {
        Self { unk04: 0x11000, unk10: 0x44, unk14: 0x4C, format: "KRAK", level, unk38: 0 }
    }

    /// Reads everything up to the DCA section and returns the uncompressed and compressed sizes.
    fn read(&self, br: &mut Reader) -> Result<(usize, usize)> {
        br.assert_ascii(&["DCX\0"])?;
        br.assert_i32(&[self.unk04])?;
        br.assert_i32(&[0x18])?;
        br.assert_i32(&[0x24])?;
        br.assert_i32(&[self.unk10])?;
        br.assert_i32(&[self.unk14])?;

        br.assert_ascii(&["DCS\0"])?;
        let uncompressed_size = br.read_u32()?;
        let compressed_size = br.read_u32()?;

        br.assert_ascii(&["DCP\0"])?;
        br.assert_ascii(&[self.format])?;
        br.assert_i32(&[0x20])?;
        if self.format == "ZSTD" {
            br.read_u8()?;
        } else {
            br.assert_u8(&[self.level])?;
        }
        for _ in 0..3 {
            br.assert_u8(&[0])?;
        }
        br.assert_i32(&[0])?;
        br.assert_u8(&[self.unk38])?;
        for _ in 0..3 {
            br.assert_u8(&[0])?;
        }
        br.assert_i32(&[0])?;
        // These look suspiciously like flags
        br.assert_i32(&[0x00010100])?;
        Ok((uncompressed_size as usize, compressed_size as usize))
    }

    fn write(&self, bw: &mut Writer, uncompressed_size: i32, compressed: &[u8]) -> Result<()> {
        bw.write_ascii("DCX\0", false);
        bw.write_i32(self.unk04);
        bw.write_i32(0x18);
        bw.write_i32(0x24);
        bw.write_i32(self.unk10);
        bw.write_i32(self.unk14);

        bw.write_ascii("DCS\0", false);
        bw.write_i32(uncompressed_size);
        bw.write_i32(size_i32(compressed.len())?);

        bw.write_ascii("DCP\0", false);
        bw.write_ascii(self.format, false);
        bw.write_i32(0x20);
        bw.write_bytes(&[self.level, 0, 0, 0]);
        bw.write_i32(0);
        bw.write_bytes(&[self.unk38, 0, 0, 0]);
        bw.write_i32(0);
        bw.write_i32(0x00010100);

        bw.write_ascii("DCA\0", false);
        bw.write_i32(8);
        bw.write_bytes(compressed);
        Ok(())
    }
}

/// Whether the data starts like a DCX file. A plain zlib stream isn't recognized, though it can be decompressed.
pub fn is_dcx(data: &[u8]) -> bool {
    matches!(data.get(..4), Some(b"DCP\0" | b"DCX\0"))
}

/// Decompresses a DCX file and returns the type it had. Fails if the data isn't one.
pub fn decompress(data: &[u8]) -> Result<(Vec<u8>, DcxType)> {
    decompress_with(data, &ReadOptions::default())
}

pub fn decompress_with(data: &[u8], options: &ReadOptions) -> Result<(Vec<u8>, DcxType)> {
    let mut br = Reader::new(true, data);
    br.ignore_asserts = options.ignore_asserts;
    let br = &mut br;

    let mut dcx_type = detect_type(br)?;
    if dcx_type == DcxType::Unknown {
        dcx_type = options.dcx_fallback.ok_or_else(|| Error::invalid_data("Unknown DCX format."))?;
    }

    let data = match dcx_type {
        DcxType::Zlib => read_zlib(br, data.len())?,
        DcxType::DcpEdge => decompress_dcp_edge(br)?,
        DcxType::DcpDflt => decompress_dcp_dflt(br)?,
        DcxType::DcxEdge => decompress_dcx_edge(br)?,
        DcxType::DcxZstd => {
            let (_, compressed_size) = Variant::zstd().read(br)?;
            br.assert_ascii(&["DCA\0"])?;
            br.assert_i32(&[8])?;
            read_zstd(br, compressed_size)?
        }
        DcxType::DcxKrak => decompress_dcx_krak(br, 6)?,
        DcxType::DcxKrakMax => decompress_dcx_krak(br, 9)?,
        DcxType::Unknown | DcxType::None => return Err(Error::invalid_data("Unknown DCX format.")),
        DcxType::DcxDflt10000_24_9
        | DcxType::DcxDflt10000_44_9
        | DcxType::DcxDflt11000_44_8
        | DcxType::DcxDflt11000_44_9
        | DcxType::DcxDflt11000_44_9_15 => decompress_dcx_dflt(br, dcx_type)?,
    };
    Ok((data, dcx_type))
}

/// Decompresses the data if it is a DCX file, or returns it as it is with [`DcxType::None`].
pub fn unwrap_dcx<'a>(data: &'a [u8], options: &ReadOptions) -> Result<(Cow<'a, [u8]>, DcxType)> {
    if is_dcx(data) {
        let (data, dcx_type) = decompress_with(data, options)?;
        Ok((Cow::Owned(data), dcx_type))
    } else {
        Ok((Cow::Borrowed(data), DcxType::None))
    }
}

fn detect_type(br: &mut Reader) -> Result<DcxType> {
    let magic = br.get_bytes(0, 4)?;
    Ok(match magic {
        b"DCP\0" => match br.get_bytes(4, 4)? {
            b"DFLT" => DcxType::DcpDflt,
            b"EDGE" => DcxType::DcpEdge,
            // Not known to exist, and refused when the DCX header isn't found
            b"ZSTD" => DcxType::DcxZstd,
            _ => DcxType::Unknown,
        },
        b"DCX\0" => match br.get_bytes(0x28, 4)? {
            b"EDGE" => DcxType::DcxEdge,
            b"DFLT" => {
                let mut unk04 = br.get_i32(0x4)?;
                let unk10 = br.get_i32(0x10)?;
                let unk30 = br.get_u8(0x30)?;
                let unk38 = br.get_u8(0x38)?;
                if br.ignore_asserts && unk04 != 0x11000 {
                    unk04 = 0x10000;
                }
                match (unk04, unk10, unk30, unk38) {
                    (0x10000, 0x24, 9, 0) => DcxType::DcxDflt10000_24_9,
                    (0x10000, 0x44, 9, 0) => DcxType::DcxDflt10000_44_9,
                    (0x11000, 0x44, 8, 0) => DcxType::DcxDflt11000_44_8,
                    (0x11000, 0x44, 9, 0) => DcxType::DcxDflt11000_44_9,
                    (0x11000, 0x44, 9, 15) => DcxType::DcxDflt11000_44_9_15,
                    _ => DcxType::Unknown,
                }
            }
            b"KRAK" if br.get_u8(0x30)? == 9 => DcxType::DcxKrakMax,
            b"KRAK" => DcxType::DcxKrak,
            b"ZSTD" => DcxType::DcxZstd,
            _ => DcxType::Unknown,
        },
        [0x78, 0x01 | 0x5E | 0x9C | 0xDA, ..] => DcxType::Zlib,
        _ => DcxType::Unknown,
    })
}

fn decompress_dcp_dflt(br: &mut Reader) -> Result<Vec<u8>> {
    br.assert_ascii(&["DCP\0"])?;
    br.assert_ascii(&["DFLT"])?;
    br.assert_i32(&[0x20])?;
    br.assert_i32(&[0x9000000])?;
    br.assert_i32(&[0])?;
    br.assert_i32(&[0])?;
    br.assert_i32(&[0])?;
    br.assert_i32(&[0x00010100])?;

    br.assert_ascii(&["DCS\0"])?;
    br.read_i32()?; // Uncompressed size
    let compressed_size = read_size(br)?;

    let decompressed = read_zlib(br, compressed_size)?;

    br.assert_ascii(&["DCA\0"])?;
    br.assert_i32(&[8])?;
    Ok(decompressed)
}

fn decompress_dcp_edge(br: &mut Reader) -> Result<Vec<u8>> {
    br.assert_ascii(&["DCP\0"])?;
    br.assert_ascii(&["EDGE"])?;
    br.assert_i32(&[0x20])?;
    br.assert_i32(&[0x9000000])?;
    br.assert_i32(&[0x10000])?;
    br.assert_i32(&[0x0])?;
    br.assert_i32(&[0x0])?;
    br.assert_i32(&[0x00100100])?;

    br.assert_ascii(&["DCS\0"])?;
    let uncompressed_size = read_size(br)?;
    let compressed_size = read_size(br)?;
    br.assert_i32(&[0])?;
    let data_start = br.position();
    br.skip(compressed_size as i64);

    br.assert_ascii(&["DCA\0"])?;
    br.read_i32()?; // DCA size
    br.assert_ascii(&["EgdT"])?;
    br.assert_i32(&[0x00010000])?;
    br.assert_i32(&[0x20])?;
    br.assert_i32(&[0x10])?;
    br.assert_i32(&[0x10000])?;
    let egdt_size = br.read_i32()?;
    let chunk_count = br.read_i32()?;
    br.assert_i32(&[0x100000])?;

    if i64::from(egdt_size) != 0x20 + i64::from(chunk_count) * 0x10 {
        return Err(Error::invalid_data("Unexpected EgdT size in EDGE DCX."));
    }
    read_edge_chunks(br, data_start, chunk_count, uncompressed_size)
}

fn decompress_dcx_edge(br: &mut Reader) -> Result<Vec<u8>> {
    br.assert_ascii(&["DCX\0"])?;
    br.assert_i32(&[0x10000])?;
    br.assert_i32(&[0x18])?;
    br.assert_i32(&[0x24])?;
    br.assert_i32(&[0x24])?;
    let unk1 = br.read_i32()?;

    br.assert_ascii(&["DCS\0"])?;
    let uncompressed_size = read_size(br)?;
    br.read_i32()?; // Compressed size

    br.assert_ascii(&["DCP\0"])?;
    br.assert_ascii(&["EDGE"])?;
    br.assert_i32(&[0x20])?;
    br.assert_i32(&[0x9000000])?;
    br.assert_i32(&[0x10000])?;
    br.assert_i32(&[0x0])?;
    br.assert_i32(&[0x0])?;
    br.assert_i32(&[0x00100100])?;

    let dca_start = br.position();
    br.assert_ascii(&["DCA\0"])?;
    let dca_size = br.read_i32()?;
    br.assert_ascii(&["EgdT"])?;
    br.assert_i32(&[0x00010100])?;
    br.assert_i32(&[0x24])?;
    br.assert_i32(&[0x10])?;
    br.assert_i32(&[0x10000])?;
    // Uncompressed size of the last chunk
    br.assert_i32(&[(uncompressed_size % 0x10000) as i32, 0x10000])?;
    let egdt_size = br.read_i32()?;
    let chunk_count = br.read_i32()?;
    br.assert_i32(&[0x100000])?;

    if i64::from(unk1) != 0x50 + i64::from(chunk_count) * 0x10 {
        return Err(Error::invalid_data("Unexpected unk1 value in EDGE DCX."));
    }
    if i64::from(egdt_size) != 0x24 + i64::from(chunk_count) * 0x10 {
        return Err(Error::invalid_data("Unexpected EgdT size in EDGE DCX."));
    }
    read_edge_chunks(br, dca_start + i64::from(dca_size), chunk_count, uncompressed_size)
}

fn read_edge_chunks(br: &mut Reader, data_start: i64, chunk_count: i32, size: usize) -> Result<Vec<u8>> {
    let mut decompressed = Vec::new();
    for _ in 0..chunk_count {
        br.assert_i32(&[0])?;
        let offset = br.read_i32()?;
        let chunk_size = read_size(br)?;
        let compressed = br.assert_i32(&[0, 1])? == 1;
        let chunk = br.get_bytes(data_start + i64::from(offset), chunk_size)?;
        if compressed {
            inflate(chunk, &mut decompressed)?;
        } else {
            decompressed.extend_from_slice(chunk);
        }
        if decompressed.len() > size {
            return Err(Error::invalid_data("The chunks of an EDGE DCX are larger than its uncompressed size."));
        }
    }
    // Chunks that hold less than the header says leave zeroes at the end, as in SoulsFormats. Deflate can't make data
    // more than 1032 times smaller, so a size beyond that is damaged and not worth the memory
    if size / 1032 > br.data().len() {
        return Err(Error::invalid_data(format!("Unexpected uncompressed size in EDGE DCX: 0x{size:X}")));
    }
    decompressed.resize(size, 0);
    Ok(decompressed)
}

fn decompress_dcx_dflt(br: &mut Reader, dcx_type: DcxType) -> Result<Vec<u8>> {
    let variant = Variant::dflt(dcx_type).ok_or_else(|| Error::invalid_data("Unknown DCX format."))?;
    let (_, compressed_size) = variant.read(br)?;
    br.assert_ascii(&["DCA\0"])?;
    br.read_i32()?; // Compressed header length
    read_zlib(br, compressed_size)
}

fn decompress_dcx_krak(br: &mut Reader, level: u8) -> Result<Vec<u8>> {
    let (uncompressed_size, compressed_size) = Variant::krak(level).read(br)?;
    br.assert_ascii(&["DCA\0"])?;
    br.assert_i32(&[8])?;
    oodle::decompress(br.read_bytes(compressed_size)?, uncompressed_size)
}

fn read_size(br: &mut Reader) -> Result<usize> {
    let size = br.read_i32()?;
    usize::try_from(size).map_err(|_| Error::invalid_data(format!("Unexpected negative size in DCX: {size}")))
}

fn size_i32(size: usize) -> Result<i32> {
    i32::try_from(size).map_err(|_| Error::invalid_operation("A DCX can't hold more than 2 GB."))
}

/// Compresses data to a DCX file. [`DcxType::DcpEdge`] can't be written.
pub fn compress(data: &[u8], dcx_type: DcxType) -> Result<Vec<u8>> {
    let size = size_i32(data.len())?;
    let mut bw = Writer::new(true);
    match dcx_type {
        DcxType::Zlib => {
            write_zlib(&mut bw, 0xDA, data)?;
        }
        DcxType::DcxZstd => {
            let variant = Variant::zstd();
            variant.write(&mut bw, size, &write_zstd(data, variant.level.into())?)?;
            bw.pad(0x10)?;
        }
        DcxType::DcpDflt => compress_dcp_dflt(data, size, &mut bw)?,
        DcxType::DcxEdge => compress_dcx_edge(data, size, &mut bw)?,
        DcxType::DcxKrak | DcxType::DcxKrakMax => {
            let variant = Variant::krak(if dcx_type == DcxType::DcxKrakMax { 9 } else { 6 });
            variant.write(&mut bw, size, &oodle::compress(data)?)?;
            bw.pad(0x10)?;
        }
        DcxType::DcxDflt10000_24_9
        | DcxType::DcxDflt10000_44_9
        | DcxType::DcxDflt11000_44_8
        | DcxType::DcxDflt11000_44_9
        | DcxType::DcxDflt11000_44_9_15 => {
            let variant = Variant::dflt(dcx_type).ok_or_else(|| Error::invalid_operation("Unknown DCX format."))?;
            let mut zlib = Writer::new(true);
            write_zlib(&mut zlib, 0xDA, data)?;
            variant.write(&mut bw, size, zlib.data())?;
        }
        DcxType::Unknown => {
            return Err(Error::invalid_operation("You cannot compress a DCX with an unknown type."));
        }
        DcxType::None | DcxType::DcpEdge => {
            return Err(Error::unsupported("Compression for the given type is not implemented."));
        }
    }
    bw.finish()
}

fn compress_dcp_dflt(data: &[u8], size: i32, bw: &mut Writer) -> Result<()> {
    bw.write_ascii("DCP\0", false);
    bw.write_ascii("DFLT", false);
    bw.write_i32(0x20);
    bw.write_i32(0x9000000);
    bw.write_i32(0);
    bw.write_i32(0);
    bw.write_i32(0);
    bw.write_i32(0x00010100);

    bw.write_ascii("DCS\0", false);
    bw.write_i32(size);
    bw.reserve_i32("CompressedSize")?;

    let compressed_size = write_zlib(bw, 0xDA, data)?;
    bw.fill_i32("CompressedSize", size_i32(compressed_size as usize)?)?;

    bw.write_ascii("DCA\0", false);
    bw.write_i32(8);
    Ok(())
}

/// Differs from SoulsFormats where that writes files nothing can read: it gives the last chunk no data when the size is
/// a multiple of 0x10000, and stores the whole file in place of any chunk that doesn't get smaller.
fn compress_dcx_edge(data: &[u8], size: i32, bw: &mut Writer) -> Result<()> {
    let chunks: Vec<&[u8]> = data.chunks(0x10000).collect();
    // At most 0x8000, since the size fits in an i32
    let chunk_count = chunks.len() as i32;

    bw.write_ascii("DCX\0", false);
    bw.write_i32(0x10000);
    bw.write_i32(0x18);
    bw.write_i32(0x24);
    bw.write_i32(0x24);
    bw.write_i32(0x50 + chunk_count * 0x10);

    bw.write_ascii("DCS\0", false);
    bw.write_i32(size);
    bw.reserve_i32("CompressedSize")?;

    bw.write_ascii("DCP\0", false);
    bw.write_ascii("EDGE", false);
    bw.write_i32(0x20);
    bw.write_i32(0x9000000);
    bw.write_i32(0x10000);
    bw.write_i32(0);
    bw.write_i32(0);
    bw.write_i32(0x00100100);

    bw.write_ascii("DCA\0", false);
    bw.write_i32(0x2C + chunk_count * 0x10);
    bw.write_ascii("EgdT", false);
    bw.write_i32(0x00010100);
    bw.write_i32(0x24);
    bw.write_i32(0x10);
    bw.write_i32(0x10000);
    bw.write_i32(chunks.last().map_or(0, |chunk| chunk.len() as i32));
    bw.write_i32(0x24 + chunk_count * 0x10);
    bw.write_i32(chunk_count);
    bw.write_i32(0x100000);

    for i in 0..chunks.len() {
        bw.write_i32(0);
        bw.reserve_i32(format!("ChunkOffset{i}"))?;
        bw.reserve_i32(format!("ChunkSize{i}"))?;
        bw.reserve_i32(format!("ChunkCompressed{i}"))?;
    }

    let data_start = bw.position();
    let mut compressed_size = 0;
    for (i, chunk) in chunks.into_iter().enumerate() {
        let compressed = deflate(chunk)?;
        let is_smaller = compressed.len() < chunk.len();
        let stored = if is_smaller { compressed.as_slice() } else { chunk };

        compressed_size += stored.len();
        bw.fill_i32(format!("ChunkOffset{i}"), size_i32((bw.position() - data_start) as usize)?)?;
        bw.fill_i32(format!("ChunkSize{i}"), size_i32(stored.len())?)?;
        bw.fill_i32(format!("ChunkCompressed{i}"), is_smaller.into())?;
        bw.write_bytes(stored);
        bw.pad(0x10)?;
    }
    bw.fill_i32("CompressedSize", size_i32(compressed_size)?)
}
