//! Clips whose values are quantized frame by frame or in blocks. They are decoded into whole poses at once.

pub mod des;
pub mod hk2014;

use crate::QsTransform;
use sb_io::{Error, Result};

/// Every frame of a clip.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Poses {
    /// Frame by frame: a frame's transform for a track is at frame * transform tracks + track.
    pub transforms: Vec<QsTransform>,
    /// Frame by frame, as the transforms. Empty for the clips of Havok 5.x.
    pub floats: Vec<f32>,
}

/// The most numbers a clip may decode to: 5 minutes at 30 frames a second with 600 tracks. A few damaged bytes can ask
/// for billions of frames without any data behind them.
const MAX_VALUES: u64 = 1 << 26;

fn check_size(frames: usize, values_per_frame: usize) -> Result<()> {
    if (frames as u64).saturating_mul(values_per_frame as u64) > MAX_VALUES {
        return Err(Error::invalid_data(format!(
            "The animation has {frames} frames of {values_per_frame} values, more than any clip needs. It is likely \
             damaged."
        )));
    }
    Ok(())
}

fn ends_early() -> Error {
    Error::invalid_data("The quantized animation data ends early.")
}

/// Little-endian bytes at a position that comes from the file.
fn bytes_at<const N: usize>(data: &[u8], position: i64) -> Result<[u8; N]> {
    let start = usize::try_from(position).map_err(|_| ends_early())?;
    data.get(start..).and_then(|rest| rest.first_chunk()).copied().ok_or_else(ends_early)
}

fn u16_at(data: &[u8], position: i64) -> Result<u16> {
    bytes_at(data, position).map(u16::from_le_bytes)
}

fn f32_at(data: &[u8], position: i64) -> Result<f32> {
    bytes_at(data, position).map(f32::from_le_bytes)
}
