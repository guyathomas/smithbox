//! The zlib streams of arrays, fed and drained in the steps of .NET's `ZLibStream`: the steps decide about the bytes
//! that come out, and about whether damage near the end of a stream is noticed.

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use sb_io::{Error, Result};

/// The size of .NET's buffer for compressed data.
const BUFFER_SIZE: usize = 0x2000;

/// The most bytes that one byte of a deflate stream can stand for.
const MAX_RATIO: usize = 1032;

/// The first `size` bytes of a compressed array. What follows them in the stream doesn't matter.
pub fn decompress(data: &[u8], size: usize) -> Result<Vec<u8>> {
    if size == 0 {
        return Ok(Vec::new());
    }
    let too_short =
        || Error::invalid_data(format!("A compressed array has less than the {size} bytes it should have."));
    if size / MAX_RATIO > data.len() {
        return Err(too_short());
    }

    let mut out = vec![0; size];
    let mut filled = 0;
    let mut inflater = Decompress::new(true);
    for mut chunk in data.chunks(BUFFER_SIZE) {
        while !chunk.is_empty() {
            let before = (inflater.total_in(), inflater.total_out());
            let status = inflater
                .decompress(chunk, &mut out[filled..], FlushDecompress::None)
                .map_err(|e| Error::invalid_data(format!("A compressed array is damaged: {e}")))?;
            let read = (inflater.total_in() - before.0) as usize;
            let written = (inflater.total_out() - before.1) as usize;
            chunk = &chunk[read..];
            filled += written;
            if filled == size {
                return Ok(out);
            }
            if status == Status::StreamEnd || (read == 0 && written == 0) {
                return Err(too_short());
            }
        }
    }
    Err(too_short())
}

/// Compresses an array. An empty one gives no bytes at all, as in .NET.
pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    if data.is_empty() {
        return Ok(out);
    }
    let mut deflater = Compress::new(Compression::new(6), true);
    let mut buffer = [0; BUFFER_SIZE];
    loop {
        let (position, before) = (deflater.total_in() as usize, deflater.total_out());
        let flush = if position < data.len() { FlushCompress::None } else { FlushCompress::Finish };
        let status = deflater
            .compress(&data[position..], &mut buffer, flush)
            .map_err(|e| Error::invalid_operation(format!("An array could not be compressed: {e}")))?;
        out.extend_from_slice(&buffer[..(deflater.total_out() - before) as usize]);
        if status == Status::StreamEnd {
            return Ok(out);
        }
    }
}
