//! hkaSplineCompressedAnimation: clips whose tracks are B-splines, in blocks of up to 256 frames.
//!
//! A block is one 4-byte mask for each transform track (how its values are quantized, then which components of its
//! position, rotation and scale are splines, static or left out), one byte for each float track, then each transform
//! track's position, rotation and scale, each padded to 4 bytes. The float tracks start at an offset of their own.

mod decode;
mod encode;
pub mod layout;

pub use decode::{FloatTrack, RotationTrack, SplineBlocks, TransformTrack, VectorTrack};
pub use encode::{encode, ClipShape, EncodedClip, RotationFormat, SplineEncodeSettings};

use sb_io::{Error, Result};

/// The components of a position or scale that are stored once, in the low bits, and as splines, in the high bits.
const STATIC_X: u8 = 0x01;
const SPLINE_X: u8 = 0x10;
const ANY_SPLINE_AXIS: u8 = 0x70;

/// Float track masks: a static value, 16-bit rather than 8-bit spline values, and a spline.
const FLOAT_STATIC: u8 = 0x01;
const FLOAT_BITS16: u8 = 0x02;
const FLOAT_SPLINE: u8 = 0x10;

/// The numbers of the ways to store a rotation.
const POLAR32: u8 = 0;
const THREE_COMP40: u8 = 1;
const THREE_COMP48: u8 = 2;
const UNCOMPRESSED: u8 = 5;

/// The alignment and size of a stored rotation: POLAR32, THREECOMP40, THREECOMP48, THREECOMP24, STRAIGHT16 and
/// UNCOMPRESSED.
fn rotation_format(quantization: u8) -> Result<(usize, usize)> {
    match quantization {
        0 => Ok((4, 4)),
        1 => Ok((1, 5)),
        2 => Ok((2, 6)),
        3 => Ok((1, 3)),
        4 => Ok((2, 2)),
        5 => Ok((4, 16)),
        _ => Err(Error::unsupported(format!("Rotation quantization {quantization}"))),
    }
}

/// Counts what the blocks of a clip take from its data. Every block of a sound file has its own data, but a damaged one
/// could have thousands that all start at the same place.
struct Budget {
    left: i64,
}

impl Budget {
    fn new(data: &[u8]) -> Self {
        Self { left: data.len() as i64 * 2 + (1 << 16) }
    }

    fn take(&mut self, size: i64) -> Result<()> {
        self.left -= size;
        if self.left < 0 {
            return Err(Error::invalid_data("The clip's blocks overlap too much. It is likely damaged."));
        }
        Ok(())
    }
}
