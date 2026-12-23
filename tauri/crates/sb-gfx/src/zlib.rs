use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use sb_io::{Error, Result};

/// The most a movie can decompress to, as in .NET.
const MAX_SIZE: usize = i32::MAX as usize;

/// Decompresses a zlib stream. What follows it is ignored, and a stream that ends early gives what it had, as in .NET.
pub(crate) fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut zlib = Decompress::new(true);
    let mut position = 0;
    loop {
        out.try_reserve(((data.len() - position) * 4).clamp(0x1000, 0x40_0000))
            .map_err(|_| Error::invalid_data("The compressed movie is too large."))?;
        let before = (zlib.total_in(), zlib.total_out());
        let status = zlib
            .decompress_vec(&data[position..], &mut out, FlushDecompress::None)
            .map_err(|e| Error::invalid_data(format!("The compressed movie is damaged: {e}")))?;
        position += (zlib.total_in() - before.0) as usize;
        if out.len() > MAX_SIZE {
            return Err(Error::invalid_data("The compressed movie is larger than 2 GB."));
        }
        if status == Status::StreamEnd || before == (zlib.total_in(), zlib.total_out()) {
            return Ok(out);
        }
    }
}

/// Compresses as .NET does, with room for 8 KB at a time: with more, large movies come out with other bytes.
pub(crate) fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut zlib = Compress::new(Compression::new(6), true);
    let mut out = Vec::with_capacity(data.len() / 2 + 64);
    let mut buffer = [0; 0x2000];
    loop {
        let (position, before) = (zlib.total_in() as usize, zlib.total_out());
        let status = zlib
            .compress(&data[position..], &mut buffer, FlushCompress::Finish)
            .map_err(|e| Error::invalid_operation(format!("The movie could not be compressed: {e}")))?;
        out.extend_from_slice(&buffer[..(zlib.total_out() - before) as usize]);
        if status == Status::StreamEnd {
            return Ok(out);
        }
    }
}
