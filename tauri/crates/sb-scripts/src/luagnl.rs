//! LUAGNL: the names of the global variables of a game's Lua scripts.

use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LuaGnl {
    pub big_endian: bool,
    /// Write with 64-bit offsets and UTF-16 strings, rather than 32-bit ones and Shift JIS.
    pub long_format: bool,
    pub globals: Vec<String>,
}

impl LuaGnl {
    pub fn new(big_endian: bool, long_format: bool) -> Self {
        Self { big_endian, long_format, globals: Vec::new() }
    }
}

impl SoulsFile for LuaGnl {
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("LUAGNL files have no signature to recognise them by."))
    }

    /// A file without globals always reads as big-endian and long, having nothing to tell the format by.
    fn read_from(br: &mut Reader) -> Result<Self> {
        let big_endian = br.get_i16(0)? == 0;
        br.big_endian = big_endian;
        let long_format = br.get_i32(if big_endian { 0 } else { 4 })? == 0;

        let mut globals = Vec::new();
        loop {
            let offset = if long_format { br.read_i64()? } else { br.read_u32()?.into() };
            if offset == 0 {
                break;
            }
            globals.push(if long_format { br.get_utf16(offset)? } else { br.get_shift_jis(offset)? });
        }
        Ok(Self { big_endian, long_format, globals })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        for i in 0..self.globals.len() {
            if self.long_format {
                bw.reserve_i64(format!("Offset{i}"))?;
            } else {
                bw.reserve_u32(format!("Offset{i}"))?;
            }
        }
        if self.long_format {
            bw.write_i64(0);
        } else {
            bw.write_u32(0);
        }

        for (i, global) in self.globals.iter().enumerate() {
            if self.long_format {
                bw.fill_i64(format!("Offset{i}"), bw.position())?;
                bw.write_utf16(global, true);
            } else {
                bw.fill_u32(format!("Offset{i}"), bw.position() as u32)?;
                bw.write_shift_jis(global, true);
            }
        }
        bw.pad(0x10)?;
        Ok(())
    }
}
