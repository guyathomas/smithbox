use std::ops::Range;

use super::Effort;
use crate::{GameFile, GameReadReport, ReadError};

/// The curves of one block of a spline compressed animation, stepped through as 1416756B0 does.
pub(super) struct Curves<'a, 'r> {
    pub file: GameFile<'a>,
    pub report: &'r mut GameReadReport,
    pub effort: &'r mut Effort,
    /// Where the data of all blocks starts in the file
    pub origin: i64,
    /// How much there is of it
    pub size: i64,
    /// Number of the block, for messages
    pub block: i32,
}

/// Why a block isn't read to its end.
enum Stop {
    /// What follows is meaningless after the last thing that was reported
    Reported,
    Error(ReadError),
}

impl From<ReadError> for Stop {
    fn from(error: ReadError) -> Self {
        Self::Error(error)
    }
}

/// 141673C40..141674190 for the six formats of rotations, as size and alignment: polar 32, three components in 40, 48 and
/// 24 bits, straight 16, whole.
const ROTATIONS: [(i64, i64); 6] = [(4, 4), (5, 1), (6, 2), (3, 1), (2, 2), (16, 4)];

/// Padding is to the address, not to the block's start.
fn align(at: i64, to: i64) -> i64 {
    (at + to - 1) / to * to
}

impl Curves<'_, '_> {
    /// Whether the block could be read, so that the next one means something too. All positions are from the origin, but
    /// `float_start`, which is from the start of the block.
    pub fn read(
        mut self,
        block: Range<i64>,
        tracks: i32,
        floats: i32,
        mask_size: i32,
        float_start: i64,
    ) -> Result<bool, ReadError> {
        match self.tracks(block, tracks.into(), floats.into(), mask_size, float_start) {
            Ok(()) => Ok(true),
            Err(Stop::Reported) => Ok(false),
            Err(Stop::Error(error)) => Err(error),
        }
    }

    fn tracks(
        &mut self,
        block: Range<i64>,
        tracks: i64,
        floats: i64,
        mask_size: i32,
        float_start: i64,
    ) -> Result<(), Stop> {
        let start = self.origin + block.start;
        let mut at = start + i64::from(mask_size);
        for track in 0..tracks {
            at = self.bone_track(at, start + track * 4, track)?;
        }

        let has_float_part = floats > 0 && float_start < block.end - block.start;
        let limit = self.origin + if has_float_part { block.start + float_start } else { block.end };
        if at > limit {
            self.report.wrong(
                "HKX-BlockOverrun",
                at,
                format!(
                    "The bone tracks of block {} take 0x{:X} bytes more than there are before the next part. The game reads \
                     other data as curves.",
                    self.block,
                    at - limit
                ),
            );
            return Err(Stop::Reported);
        }
        if floats == 0 {
            return Ok(());
        }

        at = start + float_start;
        for track in 0..floats {
            at = self.float_track(at, start + tracks * 4 + track, track)?;
        }
        let end = self.origin + block.end;
        if at > end {
            self.report.wrong(
                "HKX-BlockOverrun",
                at,
                format!(
                    "The float tracks of block {} go 0x{:X} bytes past its end. The game reads other data as curves.",
                    self.block,
                    at - end
                ),
            );
            return Err(Stop::Reported);
        }
        Ok(())
    }

    /// Reads the curves of a bone and gives the position after them. `head` is where its four bytes in the block's header
    /// are.
    fn bone_track(&mut self, at: i64, head: i64, track: i64) -> Result<i64, Stop> {
        self.effort.spend(16)?;
        let quantization = self.file.u8(head)?;
        let (position, rotation, scale) = (quantization & 3, quantization >> 2 & 0xF, quantization >> 6);
        // 1416758FD, 141675972, 141675AEA: any other number skips the track part without reading its data
        let rotation = ROTATIONS.get(usize::from(rotation)).filter(|_| position <= 1 && scale <= 1);
        let Some(rotation) = rotation else {
            self.bad_quantization("bone", track, head, quantization);
            return Err(Stop::Reported);
        };
        let at = self.vector(at, "position", track, self.file.u8(head + 1)?, position == 1)?;
        let at = self.rotation(at, track, self.file.u8(head + 2)?, *rotation)?;
        self.vector(at, "scale", track, self.file.u8(head + 3)?, scale == 1)
    }

    fn float_track(&mut self, at: i64, head: i64, track: i64) -> Result<i64, Stop> {
        self.effort.spend(16)?;
        let mask = self.file.u8(head)?;
        // 141675BD0
        if mask >> 1 & 3 > 1 {
            self.bad_quantization("float", track, head, mask);
            return Err(Stop::Reported);
        }
        self.vector(at, "value", track, mask & 0xF9, mask & 2 != 0)
    }

    fn bad_quantization(&mut self, kind: &str, track: i64, head: i64, value: u8) {
        self.report.wrong(
            "HKX-Quantization",
            head,
            format!(
                "Block {}, {kind} track {track} uses a compression the game doesn't have (0x{value:02X}). It skips it, and reads \
                 the wrong data for the tracks after it.",
                self.block
            ),
        );
    }

    /// Whether so many bytes are still in the data.
    fn take(&mut self, at: i64, bytes: i64, what: &str, track: i64) -> Result<(), Stop> {
        if at + bytes <= self.origin + self.size {
            return Ok(());
        }
        self.report.fatal(
            "HKX-BlockData",
            at,
            format!(
                "The {what} of track {track} in block {} goes past the end of the animation's data. The game reads whatever \
                 follows in memory.",
                self.block
            ),
        );
        Err(Stop::Reported)
    }

    // 141673550 (16 bit), 1416738E0 (8 bit)
    fn vector(&mut self, mut at: i64, what: &str, track: i64, mask: u8, is_wide: bool) -> Result<i64, Stop> {
        if mask != 0 {
            let points;
            (points, at) = if mask & 0xF0 != 0 { self.knots(at, what, track)? } else { (0, at) };
            at = align(at, 4);
            for axis in 0..3 {
                // One value that doesn't change, or the lowest and highest of a curve
                let values = match mask {
                    _ if mask & 1 << axis != 0 => 1,
                    _ if mask & 0x10 << axis != 0 => 2,
                    _ => 0,
                };
                self.take(at, values * 4, what, track)?;
                for _ in 0..values {
                    // Used as it is. The game's own c5800 has bones like this, so it can go unseen.
                    if !self.file.f32(at)?.is_finite() {
                        self.report.notice(
                            "HKX-CurveValue",
                            at,
                            format!(
                                "The {what} of track {track} in block {} is not a number, so the bone has no place.",
                                self.block
                            ),
                        );
                    }
                    at += 4;
                }
            }

            let bytes = points * i64::from((mask >> 4 & 7).count_ones()) * if is_wide { 2 } else { 1 };
            self.take(at, bytes, what, track)?;
            at += bytes;
        }
        Ok(align(at, 4))
    }

    fn rotation(&mut self, mut at: i64, track: i64, mask: u8, (size, to): (i64, i64)) -> Result<i64, Stop> {
        if mask != 0 {
            let points;
            (points, at) = if mask & 0xF0 != 0 { self.knots(at, "rotation", track)? } else { (1, at) };
            at = align(at, to);
            self.take(at, points * size, "rotation", track)?;
            at += points * size;
        }
        Ok(align(at, 4))
    }

    /// The start of a curve (141674D60): last point, degree, then the knots. Gives the number of points and the position after
    /// the knots.
    fn knots(&mut self, from: i64, what: &str, track: i64) -> Result<(i64, i64), Stop> {
        self.take(from, 3, what, track)?;
        let last = i64::from(self.file.u16(from)?);
        let degree = i64::from(self.file.u8(from + 2)?);
        let at = from + 3;
        if !(1..=3).contains(&degree) {
            let curve = format!("The {what} curve of track {track} in block {} has degree {degree}", self.block);
            if self.report.game.havok.build().skips_bad_degree {
                // DS3 141294DD6: nothing is written for the bone, and the reading goes on behind the curve
                self.report.wrong(
                    "HKX-CurveDegree",
                    from + 2,
                    format!("{curve}. The game only has functions for 1, 2 and 3, and leaves the curve out."),
                );
            } else {
                // The table of curve functions (143BD7E20) is empty at 0, and other functions follow 3
                self.report.fatal(
                    "HKX-CurveDegree",
                    from + 2,
                    format!("{curve}. The game only has functions for 1, 2 and 3, and crashes."),
                );
                return Err(Stop::Reported);
            }
        }

        if last < degree {
            self.report.wrong(
                "HKX-CurvePoints",
                from,
                format!(
                    "The {what} curve of track {track} in block {} has {} points, too few for degree {degree}. The game reads \
                     points from before the curve.",
                    self.block,
                    last + 1
                ),
            );
            return Err(Stop::Reported);
        }

        let count = last + degree + 2;
        self.take(at, count, what, track)?;
        self.effort.spend(count as usize)?;
        let backwards = self.file.span(at, count)?.windows(2).position(|pair| pair[1] < pair[0]);
        if let Some(index) = backwards {
            self.report.wrong(
                "HKX-CurveKnots",
                at + index as i64 + 1,
                format!(
                    "The knots of the {what} curve of track {track} in block {} go backwards. The game searches them in order, \
                     so it can pick the wrong part of the curve or never stop.",
                    self.block
                ),
            );
        }
        Ok((last + 1, at + count))
    }
}
