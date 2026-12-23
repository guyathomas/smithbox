use std::collections::HashSet;

use crate::checker::{file_name, without_end};
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, GameReadSeverity, ReadError};

/// How a game finds a row by its ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParamLookup {
    /// In a list it sorts itself, with one entry for each ID (ER 1426D0AC0)
    #[default]
    Sorted,
    /// The same, but the list is taken to be as long as the file has rows (DS3 140316CC0, 140E24FF0)
    SortedFileCount,
    /// In the rows of the file, which must be in order (DS2S 14003E8F0)
    FileOrder,
}

/// Params as the games read them. Elden Ring: 142681790 (copies the file), 1426D0AC0 (sorts the IDs), 140D25B80 (finds a
/// row), 140D25E20 (its data). What the fields of a row mean is not checked: the file doesn't say.
pub(crate) struct ParamGameReader;

impl GameFileReader for ParamGameReader {
    fn name(&self) -> &'static str {
        "ParamGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(without_end(name, ".param").is_some())
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let (game, name) = (report.game, file_name(name));
        if !file.has(0, 0x30) || file.u8(0x2C)? != 0 {
            report.fatal(
                "PARAM-Format",
                0,
                format!("This is not a param of {}. The game doesn't check this and will likely crash.", game.name),
            );
            return Ok(());
        }

        let flags = file.u8(0x2D)?;
        let version = flags & 0x7F;
        let wide = version >= 4 && file.u8(0x2E)? & 2 != 0 && (version == 4 || flags >= 0x80);
        let own_rows = (if version == 2 { 0x30 } else { 0x40 }, if wide { 24 } else { 12 });
        let (start, size) = game.param_rows.unwrap_or(own_rows);

        if game.param_rows.is_none() && !(2..=5).contains(&version) {
            let is_unused = game.params_unused.as_ref().is_some_and(|files| files.is_match(name));
            report.add(
                "PARAM-Format",
                if is_unused { GameReadSeverity::Notice } else { GameReadSeverity::Fatal },
                0x2D,
                format!(
                    "The param has format version {version}, which {} doesn't know. It would find no rows.",
                    game.name
                ),
            );
            return Ok(());
        }

        let count = file.u16(0xA)?;
        if !file.has(start, i64::from(count) * size) {
            report.fatal(
                "PARAM-Rows",
                0xA,
                format!("The param says it has {count} rows, but they do not fit in the file."),
            );
            return Ok(());
        }

        // Older versions have the type in the header itself
        if game.param_rows.is_none() && version == 5 {
            let kind = if flags >= 0x80 && wide { file.i64(0x10)? } else { file.u32(0xC)?.into() };
            if kind == 0 || !file.has(kind, 1) {
                add_missing_type(report);
            }
        }
        check_rows(name, file, start, count, size, report)
    }
}

fn add_missing_type(report: &mut GameReadReport) {
    let (severity, outcome) = if report.game.param_type_checked {
        (GameReadSeverity::Notice, "The game notices, and some of its own have none.")
    } else {
        (GameReadSeverity::Fatal, "The game uses it without checking and will likely crash.")
    };
    report.add("PARAM-Type", severity, 0x10, format!("The name of the param's type is missing. {outcome}"));
}

fn check_rows(
    name: &str,
    file: GameFile,
    start: i64,
    count: u16,
    size: i64,
    report: &mut GameReadReport,
) -> Result<(), ReadError> {
    let game = report.game;
    // The game's own params have them too: lists with several rows for one ID, or mistakes
    let may_share =
        game.param_ids_are_shared || game.params_with_shared_ids.as_ref().is_some_and(|files| files.is_match(name));
    let end = start + i64::from(count) * size;
    let mut seen = HashSet::with_capacity(count.into());
    // Compared unsigned
    let mut last = 0;

    for i in 0..i64::from(count) {
        let row = start + i * size;
        let id = file.u32(row)?;
        let data = if size == 24 { file.i64(row + 8)? } else { file.u32(row + 4)?.into() };

        if data < end || !file.has(data, 1) {
            report.fatal(
                "PARAM-RowData",
                row,
                format!(
                    "Row {} has its data outside the file. The game doesn't check this and will likely crash when it uses \
                     the row.",
                    id as i32
                ),
            );
        }

        if !seen.insert(id) {
            let outcome = match game.param_lookup {
                ParamLookup::Sorted => "The game only finds the first of them.",
                ParamLookup::SortedFileCount => {
                    "The game only finds the first of them, and may not find rows with high IDs."
                }
                ParamLookup::FileOrder => "The game only finds one of them.",
            };
            report.add(
                "PARAM-SharedId",
                if may_share { GameReadSeverity::Notice } else { GameReadSeverity::Wrong },
                row,
                format!("Two rows have the ID {}. {outcome}", id as i32),
            );
        } else if game.param_lookup == ParamLookup::FileOrder && id < last {
            report.wrong(
                "PARAM-Order",
                row,
                format!(
                    "Row {} comes after row {}. The game needs the rows in order of ID, and may not find this one or others.",
                    id as i32, last as i32
                ),
            );
        }
        last = id;
    }
    Ok(())
}
