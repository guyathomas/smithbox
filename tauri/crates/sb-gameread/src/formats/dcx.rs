use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

const DCX: u32 = 0x44435800;
const DCS: u32 = 0x44435300;
const DCP: u32 = 0x44435000;

/// The compressed wrapper, on the raw file. The game finds it with `DCXFileInterpreter` (141FA41A0) and reads the headers in
/// 141F115B0. The compressed data itself isn't unpacked here.
pub(crate) struct DcxGameReader;

fn be(file: GameFile, offset: i64) -> Result<u32, ReadError> {
    Ok(file.u32(offset)?.swap_bytes())
}

impl GameFileReader for DcxGameReader {
    fn name(&self) -> &'static str {
        "DcxGameReader"
    }

    fn handles(&self, _: &str, file: GameFile) -> Result<bool, ReadError> {
        Ok(file.has(0, 4) && be(file, 0)? == DCX)
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        // 141F115E9
        if file.len() < 0x4C {
            report.fatal("DCX-Header", 0, "The compressed file is shorter than its own headers. The game refuses it.");
            return Ok(());
        }
        // 141FA41A0, 141F115B0
        let version = be(file, 4)?;
        if version > 0x11000 {
            report.fatal(
                "DCX-Header",
                4,
                format!("The compression header has version 0x{version:X}. The game refuses anything above 0x11000."),
            );
        }
        // The offsets in the header are not used for these two: the game expects them right here
        if be(file, 0x18)? != DCS || be(file, 0x24)? != DCP {
            report.fatal(
                "DCX-Header",
                0x18,
                "The size and method blocks are not where the game expects them (0x18 and 0x24). It refuses the file.",
            );
            return Ok(());
        }

        let method = sb_io::encoding::decode_ascii(file.span(0x28, 4)?);
        let (level, variant, oodle) = (i32::from(file.u8(0x30)?), file.u8(0x31)?, report.game.oodle_levels);
        // Each decoder looks at the method and level itself, and a file that none takes is refused (141F47DF0)
        let (known, levels) = match method.as_str() {
            "DFLT" | "EDGE" => (true, (1..=9).contains(&level)), // 141F8E670, 141F90760
            "ZSTD" => (report.game.zstd, (1..=22).contains(&level)), // 141F91930
            "KRAK" => (oodle >= 0 && variant == 0, level <= oodle), // 142407CE0, for these four
            "MRMD" => (oodle >= 0 && variant == 1, level <= oodle),
            "SLKE" => (oodle >= 0 && variant == 2, level <= oodle),
            "LEVI" => (oodle >= 0 && variant == 3, level <= oodle),
            _ => (false, true),
        };
        if !known {
            report.fatal(
                "DCX-Method",
                0x28,
                format!("The file is compressed with \"{method}\" (variant {variant}), which the game cannot unpack."),
            );
        } else if !levels {
            report.fatal(
                "DCX-Level",
                0x30,
                format!(
                    "The file says it was compressed with {method} at level {level}. The game does not accept that level \
                     and refuses the file."
                ),
            );
        }

        let dca = 0x24 + i64::from(be(file, 0x2C)?.max(0x20));
        if !file.has(dca, 8) {
            report.fatal("DCX-Data", 0x2C, "The method block runs past the end of the file. The game refuses it.");
            return Ok(());
        }
        let dca_size = be(file, dca + 4)?;
        // 141F118F8: data starts after this gap
        let gap = i64::from(be(file, 0x14)?) - i64::from(be(file, 0x10)?) - i64::from(dca_size);
        if gap < 0 {
            report.fatal(
                "DCX-Data",
                0x10,
                "The header sizes do not add up, so the game cannot find where the compressed data starts. It refuses the \
                 file.",
            );
            return Ok(());
        }
        let start = dca + i64::from(dca_size.max(8)) + gap;
        let size = be(file, 0x20)?;
        if !file.has(start, size.into()) {
            report.fatal(
                "DCX-Data",
                0x20,
                format!(
                    "The header says there are 0x{size:X} bytes of compressed data, but only 0x{:X} are in the file. It \
                     cannot be unpacked in full.",
                    (file.len() - start).max(0)
                ),
            );
        }
        Ok(())
    }
}
