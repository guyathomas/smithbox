use std::collections::HashSet;

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

const MTD: u32 = 0x2044_544D;

/// The names of the types, with the case (14193AED0): four in a row for each of `KINDS`, which take one to four values.
const TYPES: [&str; 12] =
    ["bool", "bool2", "bool3", "bool4", "int", "int2", "int3", "int4", "float", "float2", "float3", "float4"];

/// What values are stored as.
const KINDS: [&str; 3] = ["on/off values", "whole numbers", "decimal numbers"];

/// A material definition. Addresses are Dark Souls III's; Dark Souls Remastered, Dark Souls II and Sekiro have the same
/// library. 141934C80 reads the whole tree of chunks, and drops the file when a read comes up short. Nothing else is
/// checked: neither the lengths of the chunks nor the marker bytes after each value.
pub(crate) struct MtdGameReader;

impl GameFileReader for MtdGameReader {
    fn name(&self) -> &'static str {
        "MtdGameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        let is_mtd = file.has(0x2C, 4) && file.u32(0x2C)? == MTD && file.u32(0)? == 0;
        Ok(is_mtd || without_end(name, ".mtd").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        // Later games ship the files, but have no code for them
        if !report.game.reads_mtd {
            return Ok(());
        }

        match (Walk { file, at: 0, report: &mut *report }).file() {
            Ok(()) => {}
            Err(Stop::Read(ReadError::OutOfBounds { offset, .. })) => report.fatal(
                "MTD-Short",
                offset,
                "The material file ends too early, or a count or text length in it is wrong. The game drops the file, \
                 and the material has no shader.",
            ),
            Err(Stop::Read(error)) => return Err(error),
            // 141938510 creates what the file names, and 141934E50 then uses it as what belongs there
            Err(Stop::Chunk { offset, found, wanted }) => report.fatal(
                "MTD-Chunk",
                offset,
                format!(
                    "Part 0x{found:X} is where part 0x{wanted:X} belongs. The game reads the one as the other, which \
                     gives garbage or a crash."
                ),
            ),
        }
        Ok(())
    }
}

/// Why the rest of a file can't be read.
enum Stop {
    Read(ReadError),
    Chunk { offset: i64, found: u32, wanted: u32 },
}

impl From<ReadError> for Stop {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

struct Walk<'a, 'r> {
    file: GameFile<'a>,
    at: i64,
    report: &'r mut GameReadReport,
}

impl<'a> Walk<'a, '_> {
    /// Where the next number is (141936400).
    fn aligned(&self) -> i64 {
        (self.at + 3) & !3
    }

    fn number(&mut self) -> Result<u32, ReadError> {
        let at = self.aligned();
        self.at = at + 4;
        self.file.u32(at)
    }

    /// The byte that names the kind of the next value. Only looked at for values the game doesn't know.
    fn marker(&mut self) -> Result<(), ReadError> {
        self.bytes(1)?;
        Ok(())
    }

    fn bytes(&mut self, length: i64) -> Result<&'a [u8], ReadError> {
        let bytes = self.file.span(self.at, length)?;
        self.at += length;
        Ok(bytes)
    }

    /// The bytes of a text. They are only compared with ASCII names.
    fn text(&mut self) -> Result<&'a [u8], ReadError> {
        let length = self.number()?;
        let text = self.bytes(length.into())?;
        self.marker()?;
        Ok(text)
    }

    /// The start of a chunk: byte order, length (never used), what it is, and how many values follow (14193CB90). Gives
    /// the last two.
    fn chunk(&mut self, wanted: &[u32]) -> Result<(u32, u32), Stop> {
        let start = self.aligned();
        let order = self.number()?;
        if order & 1 != 0 {
            // Read as big endian, as on consoles
            return Err(Stop::Chunk { offset: start, found: order, wanted: 0 });
        }
        self.number()?;
        let id = self.number()?;
        let values = self.number()?;
        if !wanted.contains(&id) {
            return Err(Stop::Chunk { offset: start + 8, found: id, wanted: wanted[0] });
        }
        self.marker()?;
        Ok((id, values))
    }

    fn file(&mut self) -> Result<(), Stop> {
        self.chunk(&[0])?;
        self.chunk(&[1])?;
        self.text()?; // "MTD "
        self.number()?; // 1000
        self.marker()?;
        self.chunk(&[2])?;
        let shader_at = self.aligned();
        let shader = self.text()?.rsplit(|byte| matches!(byte, b'\\' | b'/')).next();
        // 14002DD60 looks the shader up by this name
        if shader.is_none_or(|name| name.is_empty() || name[0] == b'.') {
            self.report.fatal(
                "MTD-Shader",
                shader_at,
                "The material has no shader name. The game cannot build the material without one.",
            );
        }
        self.text()?;

        let sets = self.number()?;
        // 141934820
        if sets == 0 {
            self.report.wrong(
                "MTD-NoValues",
                self.at - 4,
                "The material has no list of parameters and textures. The game uses none.",
            );
        }
        for _ in 0..sets {
            self.chunk(&[3])?;
            self.number()?;
            self.marker()?;
            let mut seen = HashSet::new();
            for i in 0..self.number()? {
                self.param(&mut seen, i)?;
            }
            self.marker()?;
            for i in 0..self.number()? {
                self.texture(i)?;
            }
            self.marker()?;
            self.number()?;
        }
        Ok(())
    }

    fn param(&mut self, seen: &mut HashSet<&'a [u8]>, index: u32) -> Result<(), Stop> {
        let start = self.aligned();
        self.chunk(&[4])?;
        let name = self.text()?;
        let label = if name.is_empty() { format!("Parameter {index}") } else { latin1(name) };
        // 141934510 stops at the first
        if !seen.insert(name) {
            self.report.wrong(
                "MTD-Duplicate",
                start,
                format!(
                    "{label} is in the material more than once. Where the game looks it up by name, it only finds the \
                     first."
                ),
            );
        }
        let type_at = self.aligned();
        let type_name = self.text()?;
        let kind = TYPES.iter().position(|known| known.as_bytes() == type_name);
        if kind.is_none() {
            let message =
                format!("{label} has the unknown type \"{}\". The game gets no value for it.", latin1(type_name));
            self.report.wrong("MTD-ParamType", type_at, message);
        }

        let lists = self.number()?;
        // 141934E50 returns without a value
        if lists == 0 {
            self.report.wrong("MTD-NoValue", self.at - 4, format!("{label} has no value."));
        }
        for list in 0..lists {
            let value_at = self.aligned();
            let (stored, _) = self.chunk(&[0x1000, 0x1001, 0x1002])?;
            let stored = (stored - 0x1000) as usize;
            let count = self.number()?;
            let first = self.at;
            self.bytes(i64::from(count) * if stored == 0 { 1 } else { 4 })?;
            // Only the first is used
            if let (0, Some(kind)) = (list, kind) {
                self.value(name, &label, kind, stored, count, [value_at, first])?;
            }
        }
        self.marker()?;
        self.number()?;
        Ok(())
    }

    /// Compares a value with its type. `at` is where its chunk and its first number are.
    fn value(
        &mut self,
        name: &[u8],
        label: &str,
        kind: usize,
        stored: usize,
        count: u32,
        at: [i64; 2],
    ) -> Result<(), ReadError> {
        let (type_name, [value_at, first]) = (TYPES[kind], at);
        // A float list read as numbers, or read past its end as bytes
        if stored != kind / 4 {
            self.report.fatal(
                "MTD-ValueKind",
                value_at,
                format!(
                    "{label} has the type {type_name}, but its value is stored as {}. The game reads one as the other.",
                    KINDS[stored]
                ),
            );
        } else if (count as usize) < kind % 4 + 1 {
            self.report.wrong(
                "MTD-ValueCount",
                first - 4,
                format!(
                    "{label} has the type {type_name}, but only {count} values. The game uses whatever is in memory \
                     for the rest."
                ),
            );
        } else if name == b"g_BlendMode" && type_name == "int" {
            let (mode, game) = (self.file.i32(first)?, self.report.game);
            if !game.mtd_blend_modes.contains(&mode) {
                self.report.notice(
                    "MTD-BlendMode",
                    first,
                    format!("g_BlendMode is {mode}. None of {}'s own materials use that mode.", game.name),
                );
            }
        }
        Ok(())
    }

    fn texture(&mut self, index: u32) -> Result<(), Stop> {
        let start = self.aligned();
        let (_, values) = self.chunk(&[0x2000])?;
        if self.text()?.is_empty() {
            self.report.wrong(
                "MTD-TextureName",
                start,
                format!("Texture {index} has no name, so nothing in the shader uses it."),
            );
        }
        self.number()?;
        self.marker()?;
        self.number()?;
        // Sekiro adds a path and a list of numbers
        if values >= 4 {
            self.marker()?;
            self.text()?;
            let count = self.number()?;
            self.bytes(i64::from(count) * 4)?;
        }
        Ok(())
    }
}

fn latin1(text: &[u8]) -> String {
    text.iter().copied().map(char::from).collect()
}
