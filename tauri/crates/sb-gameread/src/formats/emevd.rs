use std::collections::HashSet;

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::work::Work;
use crate::{GameFile, GameReadReport, ReadError};

const EVD: u32 = 0x00445645;

/// An event file. 140CE3D10 copies it into a block with room for an index of the events (140CE37A0), and events, instructions
/// and arguments are then read from the copy by offset. Neither the magic, the version nor any offset is checked.
/// Dark Souls Remastered (1407D5EF0) does the same with 32-bit offsets.
pub(crate) struct EmevdGameReader;

impl GameFileReader for EmevdGameReader {
    fn name(&self) -> &'static str {
        "EmevdGameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        Ok(file.len() >= 4 && file.u32(0)? == EVD || without_end(name, ".emevd").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        if !report.game.reads_emevd {
            return Ok(());
        }
        let wide = report.game.wide_files;
        if !file.has(0, 0x10 + 16 * if wide { 8 } else { 4 }) || file.u32(0)? != EVD {
            report.fatal(
                "EMEVD-Format",
                0,
                "This is not an event file. The game reads it as one anyway, and will likely crash.",
            );
            return Ok(());
        }
        if file.u8(4)? != 0 || file.u8(5)? != if wide { 0xFF } else { 0 } {
            let game = report.game.name;
            report.fatal(
                "EMEVD-Format",
                4,
                format!(
                    "The event file is in the format of another game. {game} doesn't check this and will likely crash."
                ),
            );
            return Ok(());
        }

        // The index goes where the file says it ends, in a block measured by where it does end
        let length = file.u32(0xC)?;
        if up(length.into()) != up(file.len()) {
            report.fatal(
                "EMEVD-Size",
                0xC,
                format!(
                    "The file says it is 0x{length:X} bytes long, but it is 0x{:X}. The game writes its list of events over \
                     the file or past its end.",
                    file.len()
                ),
            );
        }
        EventFile::new(file, report, wide)?.check()
    }
}

/// The next multiple of 16, or the number itself.
fn up(x: i64) -> i64 {
    (x + 15) & !15
}

/// An offset, or another number that is as large as one.
fn value(file: GameFile, wide: bool, at: i64) -> Result<i64, ReadError> {
    if wide {
        file.i64(at)
    } else {
        Ok(file.u32(at)?.into())
    }
}

/// The instructions of an event: how many, and where the first is.
#[derive(Clone, Copy)]
struct Instructions {
    count: i64,
    start: i64,
}

struct EventFile<'a> {
    file: GameFile<'a>,
    report: &'a mut GameReadReport,
    work: Work,
    wide: bool,
    /// How many bytes an offset takes
    size: i64,
    event_size: i64,
    instruction_size: i64,
    parameter_size: i64,
    instructions: i64,
    parameters: i64,
    arguments: i64,
}

impl<'a> EventFile<'a> {
    fn new(file: GameFile<'a>, report: &'a mut GameReadReport, wide: bool) -> Result<Self, ReadError> {
        let (size, event_size, instruction_size, parameter_size) =
            if wide { (8, 0x30, 0x20, 0x20) } else { (4, 0x1C, 0x18, 0x14) };
        let header = |index: i64| value(file, wide, 0x10 + index * size);
        Ok(Self {
            file,
            report,
            work: Work::new(file),
            wide,
            size,
            event_size,
            instruction_size,
            parameter_size,
            instructions: header(3)?,
            parameters: header(9)?,
            arguments: header(13)?,
        })
    }

    fn value(&self, at: i64) -> Result<i64, ReadError> {
        value(self.file, self.wide, at)
    }

    fn header(&self, index: i64) -> Result<i64, ReadError> {
        self.value(0x10 + index * self.size)
    }

    fn check(mut self) -> Result<(), ReadError> {
        let file = self.file;
        let count = i64::from(file.u32(0x10)?);
        let events = self.header(1)?;
        if !file.has(events, count * self.event_size) {
            self.report.fatal(
                "EMEVD-Events",
                0x10,
                format!("The file says it has {count} events, but they do not fit in it."),
            );
            return Ok(());
        }

        self.linked_files()?;

        let mut seen = HashSet::new();
        for i in 0..count {
            let event = events + i * self.event_size;
            let id = file.u32(event)?; // Only 32 bits are compared (140CE36E0)
            if !seen.insert(id) {
                self.report.wrong(
                    "EMEVD-Duplicate",
                    event,
                    format!("Event {id} is in the file more than once. Only one of them runs."),
                );
            }
            self.event(event, id)?;
        }
        Ok(())
    }

    fn linked_files(&mut self) -> Result<(), ReadError> {
        let file = self.file;
        let count = i64::from(file.u32(0x10 + 10 * self.size)?);
        let (table, strings) = (self.header(11)?, self.header(15)?);
        // A name ends at the next terminator, so there is one unless the last of the even or the odd places is before it
        let last_ends = [0, 1].map(|odd| {
            let places = (odd..file.data.len().saturating_sub(1)).step_by(2);
            places.rev().find(|at| file.data[*at..at + 2] == [0, 0]).map(|at| at as i64)
        });
        let ends = |at: i64| at >= 0 && last_ends[(at & 1) as usize].is_some_and(|last| at <= last);

        for i in 0..count {
            // 140CE39D0 reads 32 bits of the offset
            let at = table.wrapping_add(i * self.size);
            if !file.has(at, self.size) || !ends(strings.wrapping_add(file.u32(at)?.into())) {
                self.report.fatal(
                    "EMEVD-Link",
                    at,
                    format!(
                        "The name of linked file {i} is outside the file. The game reads it when it loads the events."
                    ),
                );
                break;
            }
        }
        Ok(())
    }

    fn event(&mut self, event: i64, id: u32) -> Result<(), ReadError> {
        let (file, size) = (self.file, self.size);
        let count = i64::from(file.u32(event + size)?);
        let offset = self.value(event + 2 * size)?;
        let lines = Instructions { count, start: self.instructions.wrapping_add(offset) };
        if count > 0 && (offset < 0 || !file.has(lines.start, count * self.instruction_size)) {
            self.report.fatal(
                "EMEVD-Instructions",
                event,
                format!("The instructions of event {id} are outside the file."),
            );
            return Ok(());
        }
        self.work.take(count)?;
        for line in 0..count {
            let at = lines.start + line * self.instruction_size;
            let length = i64::from(file.u32(at + 8)?);
            let arguments = if self.wide { file.i64(at + 0x10)? } else { file.u32(at + 0xC)?.into() };
            if length > 0 && (arguments < 0 || !file.has(self.arguments.wrapping_add(arguments), length)) {
                self.report.fatal(
                    "EMEVD-Arguments",
                    at,
                    format!("The arguments of instruction {line} in event {id} are outside the file."),
                );
            }
        }

        let count = i64::from(file.u32(event + 3 * size)?);
        let offset = self.value(event + 4 * size)?;
        let start = self.parameters.wrapping_add(offset);
        if count > 0 && (offset < 0 || !file.has(start, count * self.parameter_size)) {
            self.report.fatal("EMEVD-Parameters", event, format!("The parameters of event {id} are outside the file."));
            return Ok(());
        }
        self.work.take(count)?;
        for i in 0..count {
            self.parameter(start + i * self.parameter_size, id, lines)?;
        }
        Ok(())
    }

    /// 1405861F0 copies them over the arguments, without a check
    fn parameter(&mut self, at: i64, id: u32, lines: Instructions) -> Result<(), ReadError> {
        let file = self.file;
        let line = i64::from(file.u32(at)?);
        let target = self.value(at + self.size)?;
        let end = target.wrapping_add(file.u32(at + 3 * self.size)?.into());
        if line >= lines.count {
            self.report.wrong(
                "EMEVD-ParameterLine",
                at,
                format!(
                    "A parameter of event {id} is for instruction {line}, which the event doesn't have. The game ignores it."
                ),
            );
            return Ok(());
        }
        let length = i64::from(file.u32(lines.start + line * self.instruction_size + 8)?);
        if length == 0 {
            self.report.wrong(
                "EMEVD-ParameterLine",
                at,
                format!(
                    "A parameter of event {id} is for instruction {line}, which has no arguments. The game ignores it."
                ),
            );
        } else if target < 0 || end > up(length) {
            self.report.fatal(
                "EMEVD-ParameterRange",
                at,
                format!(
                    "A parameter of event {id} is written past the end of the arguments of instruction {line}. The game \
                     overwrites other memory, and can crash."
                ),
            );
        } else if end > length {
            self.report.wrong(
                "EMEVD-ParameterRange",
                at,
                format!(
                    "A parameter of event {id} is written past the end of the arguments of instruction {line}, where nothing \
                     reads it."
                ),
            );
        }
        Ok(())
    }
}
