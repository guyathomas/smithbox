//! The zlib, deflate and Zstandard streams inside DCX files.

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use sb_io::{Error, Reader, Result, Writer};
use std::io::{ErrorKind, Read};

/// The most a file can decompress to, as in .NET. Damaged or crafted data could otherwise fill the memory.
const MAX_SIZE: usize = i32::MAX as usize;

fn too_large() -> Error {
    Error::invalid_data("The compressed data is larger than 2 GB.")
}

/// Decompresses a raw deflate stream onto the end of the output.
///
/// A stream that ends early gives what it had rather than an error, as .NET's DeflateStream does. SoulsFormats relies
/// on it: the streams it writes for empty files have no deflate blocks at all.
pub fn inflate(data: &[u8], out: &mut Vec<u8>) -> Result<()> {
    inflate_up_to(data, out, MAX_SIZE)
}

fn inflate_up_to(data: &[u8], out: &mut Vec<u8>, max_size: usize) -> Result<()> {
    let mut decompress = Decompress::new(false);
    let mut position = 0;
    loop {
        // More when there may be more to come than the space that is left
        out.try_reserve(((data.len() - position) * 4).clamp(0x1000, 0x40_0000)).map_err(|_| too_large())?;
        let before = (decompress.total_in(), decompress.total_out());
        let status = decompress
            .decompress_vec(&data[position..], out, FlushDecompress::None)
            .map_err(|e| Error::invalid_data(format!("The compressed data is damaged: {e}")))?;
        position += (decompress.total_in() - before.0) as usize;
        if out.len() > max_size {
            return Err(too_large());
        }
        if status == Status::StreamEnd || before == (decompress.total_in(), decompress.total_out()) {
            return Ok(());
        }
    }
}

/// Compresses to a raw deflate stream, as .NET does: with room for 8 KB at a time. With more, large files come out with
/// other bytes.
pub fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut compress = Compress::new(Compression::new(6), false);
    let mut out = Vec::with_capacity(data.len() / 2 + 64);
    let mut buffer = [0; 0x2000];
    loop {
        let (position, before) = (compress.total_in() as usize, compress.total_out());
        let status = compress
            .compress(&data[position..], &mut buffer, FlushCompress::Finish)
            .map_err(|e| Error::invalid_operation(format!("The data could not be compressed: {e}")))?;
        out.extend_from_slice(&buffer[..(compress.total_out() - before) as usize]);
        if status == Status::StreamEnd {
            return Ok(out);
        }
    }
}

/// Reads a zlib stream of the given size, header and checksum included. The checksum isn't verified.
pub fn read_zlib(br: &mut Reader, compressed_size: usize) -> Result<Vec<u8>> {
    br.assert_u8(&[0x78])?;
    br.assert_u8(&[0x01, 0x5E, 0x9C, 0xDA])?;
    let size = compressed_size
        .checked_sub(2)
        .ok_or_else(|| Error::invalid_data(format!("A zlib stream can't be {compressed_size} bytes long.")))?;
    let mut out = Vec::new();
    inflate(br.read_bytes(size)?, &mut out)?;
    Ok(out)
}

/// Writes a zlib stream and returns its size, header and checksum included. The checksum follows the writer's byte
/// order.
pub fn write_zlib(bw: &mut Writer, format_byte: u8, data: &[u8]) -> Result<i64> {
    let start = bw.position();
    bw.write_u8(0x78);
    bw.write_u8(format_byte);
    bw.write_bytes(&deflate(data)?);
    bw.write_u32(adler32(data));
    Ok(bw.position() - start)
}

/// Data that ends early gives what it had rather than an error, as in SoulsFormats.
pub fn read_zstd(br: &mut Reader, compressed_size: usize) -> Result<Vec<u8>> {
    decompress_zstd(br.read_bytes(compressed_size)?, MAX_SIZE)
}

fn decompress_zstd(compressed: &[u8], max_size: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let result = zstd::stream::read::Decoder::with_buffer(compressed)
        .and_then(|d| d.take(max_size as u64 + 1).read_to_end(&mut out));
    match result {
        _ if out.len() > max_size => Err(too_large()),
        Err(e) if e.kind() != ErrorKind::UnexpectedEof => {
            Err(Error::invalid_data(format!("The Zstandard data is damaged: {e}")))
        }
        _ => Ok(out),
    }
}

pub fn write_zstd(data: &[u8], level: i32) -> Result<Vec<u8>> {
    let compress = || {
        let mut compressor = zstd::bulk::Compressor::new(level)?;
        // As the games' own files have them
        compressor.include_contentsize(false)?;
        compressor.window_log(16)?;
        compressor.compress(data)
    };
    compress().map_err(|e: std::io::Error| Error::invalid_operation(format!("The data could not be compressed: {e}")))
}

pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // The most bytes that can be added up before the sums overflow
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adler32_does_not_overflow() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E60398);
        let data = vec![0xFF; 100_000];
        let (mut a, mut b) = (1u64, 0u64);
        for &byte in &data {
            a = (a + u64::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        assert_eq!(u64::from(adler32(&data)), b << 16 | a);
    }

    #[test]
    fn deflate_round_trips() {
        for data in
            [vec![], vec![7; 300_000], (0..200_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect()]
        {
            let mut out = Vec::new();
            inflate(&deflate(&data).unwrap(), &mut out).unwrap();
            assert!(out == data);
        }
    }

    /// The checksums are those of .NET 10's DeflateStream for the same data.
    #[test]
    fn large_data_compresses_as_in_dotnet() {
        for (size, compressed_size, checksum) in
            [(300000, 258949, 1447229923), (1000000, 864255, 2669328452), (3000000, 2592146, 3537531667)]
        {
            let mut x = 1u32;
            let data: Vec<u8> = (0..size)
                .map(|i: u32| {
                    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                    if (i / 1000).is_multiple_of(3) {
                        (x >> 24) as u8
                    } else {
                        ((x >> 28) + (i >> 9)) as u8
                    }
                })
                .collect();
            let deflated = deflate(&data).unwrap();
            assert_eq!((deflated.len(), adler32(&deflated)), (compressed_size, checksum), "{size} bytes");
        }
    }

    #[test]
    fn damaged_streams_fail() {
        assert!(inflate(&[0xFF; 20], &mut Vec::new()).is_err());
        assert!(read_zlib(&mut Reader::new(true, &[0x78, 0xDA, 0, 0]), 1).is_err());
        assert!(read_zstd(&mut Reader::new(true, &[1; 20]), 20).is_err());
    }

    #[test]
    fn decompressed_size_is_limited() {
        let data = vec![7; 100_000];
        let (deflated, zstd) = (deflate(&data).unwrap(), write_zstd(&data, 3).unwrap());
        let mut out = Vec::new();
        inflate_up_to(&deflated, &mut out, data.len()).unwrap();
        assert!(out == data && decompress_zstd(&zstd, data.len()).unwrap() == data);
        assert!(inflate_up_to(&deflated, &mut Vec::new(), data.len() - 1).is_err());
        assert!(decompress_zstd(&zstd, data.len() - 1).is_err());
    }
}
