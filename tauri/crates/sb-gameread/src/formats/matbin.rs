use std::fmt;

use crate::checker::{file_name, without_end};
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

const MAB: u32 = 0x0042_414D;

/// Size of the values that each type takes: 1 to 4 on/off bytes, 1 to 4 integers, 1 to 5 floats (141C4AE60).
const TYPE_SIZES: [i64; 13] = [1, 2, 3, 4, 4, 8, 12, 16, 4, 8, 12, 16, 20];

const TABLES_AT: i64 = 0x38;
const PARAM_SIZE: i64 = 0x28;
const SAMPLER_SIZE: i64 = 0x30;

/// A material binder file. 140B76580 checks the start, 141B80A20 copies the file and turns every offset into a pointer
/// without checking it, and 141A18460 builds the material from it.
pub(crate) struct MatbinGameReader;

impl GameFileReader for MatbinGameReader {
    fn name(&self) -> &'static str {
        "MatbinGameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        Ok(file.len() >= 4 && file.u32(0)? == MAB || without_end(name, ".matbin").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        // 140B76580
        if file.len() < TABLES_AT || file.u32(0)? != MAB {
            report.fatal(
                "MATBIN-Magic",
                0,
                "This is not a MATBIN file. The game refuses it, and the material is missing.",
            );
            return Ok(());
        }
        let version = file.u32(4)?;
        if version < 2 {
            let message = format!(
                "The version is {version}. The game then reads all names as single-byte text. {}'s own files have \
                 version 2.",
                report.game.name
            );
            report.notice("MATBIN-Version", 4, message);
        }

        let (param_count, sampler_count) = (file.u32(0x1C)?, file.u32(0x20)?);
        let samplers = TABLES_AT + i64::from(param_count) * PARAM_SIZE;
        let end = samplers + i64::from(sampler_count) * SAMPLER_SIZE;
        // 141B80AB0 writes into every row
        if !file.has(TABLES_AT, end - TABLES_AT) {
            report.fatal(
                "MATBIN-Counts",
                0x1C,
                format!(
                    "The file says it has {param_count} parameters and {sampler_count} textures, but they do not fit \
                     in it. The game writes past the end of its copy."
                ),
            );
            return Ok(());
        }

        let mut material = Material { file, report, end, is_wide: version >= 2 };
        material.check_shader()?;
        for i in 0..param_count {
            material.check_param(i, TABLES_AT + i64::from(i) * PARAM_SIZE)?;
        }
        for i in 0..sampler_count {
            material.check_sampler(i, samplers + i64::from(i) * SAMPLER_SIZE)?;
        }
        Ok(())
    }
}

struct Material<'a> {
    file: GameFile<'a>,
    report: &'a mut GameReadReport,
    /// Where the tables end
    end: i64,
    /// Whether text is UTF-16 (141B806D0)
    is_wide: bool,
}

impl Material<'_> {
    fn check_shader(&mut self) -> Result<(), ReadError> {
        let Some(path) = self.text(8, format_args!("the shader name"))? else { return Ok(()) };
        // 141AF22D0 drops the folders and extension. 141C46800 needs a shader with that name, and the game ships those
        let shader = file_name(&path);
        if shader.rsplit_once('.').map_or(shader, |(name, _)| name).is_empty() {
            self.report.fatal(
                "MATBIN-Shader",
                8,
                "The material has no shader name. The game cannot build the material without one.",
            );
        }
        Ok(())
    }

    fn check_param(&mut self, i: u32, at: i64) -> Result<(), ReadError> {
        let name = self.text(at, format_args!("the name of parameter {i}"))?;
        let label = name.unwrap_or_else(|| format!("Parameter {i}"));
        let kind = self.file.u8(at + 0x14)?; // 141B808F0 reads one byte
        let Some(size) = TYPE_SIZES.get(usize::from(kind)) else {
            let message = format!("{label} has the unknown type {kind}. The game gets no value for it.");
            self.report.wrong("MATBIN-ParamType", at + 0x14, message);
            return Ok(());
        };
        let value = self.offset(at + 8, format_args!("the value of {label}"))?;
        if value.is_some_and(|value| !self.file.has(value, *size)) {
            let message = format!("The value of {label} runs past the end of the file.");
            self.report.fatal("MATBIN-Offset", at + 8, message);
        }
        Ok(())
    }

    fn check_sampler(&mut self, i: u32, at: i64) -> Result<(), ReadError> {
        let kind = self.text(at, format_args!("the type of texture {i}"))?;
        let label = kind.unwrap_or_else(|| format!("texture {i}"));
        self.text(at + 8, format_args!("the path of {label}"))?;
        Ok(())
    }

    /// The offset in a field, unless it is below the end of the tables: there it points at numbers, not at text or
    /// values.
    fn offset(&mut self, field: i64, what: fmt::Arguments) -> Result<Option<i64>, ReadError> {
        let at = self.file.i64(field)?;
        if at >= self.end && self.file.has(at, 1) {
            return Ok(Some(at));
        }
        let message = format!(
            "The offset of {what} (0x{at:X}) does not point at the file's text or values. The game reads it anyway."
        );
        self.report.fatal("MATBIN-Offset", field, message);
        Ok(None)
    }

    /// The text that a field points at, or None for a wrong offset.
    fn text(&mut self, field: i64, what: fmt::Arguments) -> Result<Option<String>, ReadError> {
        let Some(at) = self.offset(field, what)? else { return Ok(None) };
        Ok(Some(if self.is_wide { self.file.utf16(at)? } else { self.file.ascii(at)? }))
    }
}
