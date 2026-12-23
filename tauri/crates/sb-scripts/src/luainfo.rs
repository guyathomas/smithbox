//! LUAINFO: the AI goals of a game's Lua scripts.

use crate::util::{count, has_magic, stored_count};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LuaInfo {
    pub big_endian: bool,
    /// Write with 64-bit offsets and UTF-16 strings, rather than 32-bit ones and Shift JIS.
    pub long_format: bool,
    pub goals: Vec<Goal>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub id: i32,
    pub name: String,
    /// Whether to trigger a battle interrupt.
    pub battle_interrupt: bool,
    /// Whether to trigger a logic interrupt.
    pub logic_interrupt: bool,
    /// Function name of the logic interrupt, if there is one.
    pub logic_interrupt_name: Option<String>,
}

impl LuaInfo {
    pub fn new(big_endian: bool, long_format: bool) -> Self {
        Self { big_endian, long_format, goals: Vec::new() }
    }
}

impl SoulsFile for LuaInfo {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_magic(br, &["LUAI"])
    }

    /// Fails on a file without goals: it doesn't tell which format it is in.
    fn read_from(br: &mut Reader) -> Result<Self> {
        let (goal_count, long_format) = read_header(br)?;
        let big_endian = br.big_endian;

        let mut goals = Vec::new();
        for _ in 0..count(goal_count)? {
            goals.push(Goal::read(br, long_format)?);
        }
        Ok(Self { big_endian, long_format, goals })
    }

    /// Refuses what would be read back in another format, or not at all: the files don't say which one they are in.
    fn validate(&self) -> Result<()> {
        let mut bw = Writer::new(false);
        self.write_to(&mut bw)?;
        let data = bw.finish()?;
        if !matches!(read_header(&mut Reader::new(false, &data)), Ok((_, long_format)) if long_format == self.long_format)
        {
            return Err(Error::invalid_operation(match self.goals.len() {
                0 => "A LUAINFO file without goals can't be read again.",
                _ => "This LUAINFO file couldn't be read again: its format can't be told from its first goals.",
            }));
        }
        Ok(())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.write_ascii("LUAI", false);
        bw.write_i32(1);
        bw.write_i32(stored_count(self.goals.len())?);
        bw.write_i32(0);

        for (i, goal) in self.goals.iter().enumerate() {
            goal.write(bw, self.long_format, i)?;
        }
        for (i, goal) in self.goals.iter().enumerate() {
            goal.write_strings(bw, self.long_format, i)?;
        }
        bw.pad(0x10)?;
        Ok(())
    }
}

/// Reads the header, and returns the goal count and whether the format is the long one.
fn read_header(br: &mut Reader) -> Result<(i32, bool)> {
    br.big_endian = false;
    br.assert_ascii(&["LUAI"])?;
    br.big_endian = br.assert_i32(&[1, 0x1000000])? == 0x1000000;
    let goal_count = br.read_i32()?;
    br.assert_i32(&[0])?;

    let long_format = if goal_count == 0 {
        return Err(Error::unsupported("LUAINFO format cannot be detected on files with 0 goals."));
    } else if goal_count >= 2 {
        br.get_i32(0x24)? == 0
    } else if br.get_i32(0x18)? == 0x10 + 0x18 {
        true
    } else if br.get_i32(0x14)? == 0x10 + 0x10 {
        false
    } else {
        return Err(Error::unsupported("Could not detect LUAINFO format."));
    };
    Ok((goal_count, long_format))
}

impl Goal {
    fn read(br: &mut Reader, long_format: bool) -> Result<Self> {
        let id = br.read_i32()?;
        if long_format {
            let battle_interrupt = br.read_bool()?;
            let logic_interrupt = br.read_bool()?;
            br.assert_i16(&[0])?;
            let name_offset = br.read_i64()?;
            let interrupt_name_offset = br.read_i64()?;

            let name = br.get_utf16(name_offset)?;
            let logic_interrupt_name = match interrupt_name_offset {
                0 => None,
                offset => Some(br.get_utf16(offset)?),
            };
            Ok(Self { id, name, battle_interrupt, logic_interrupt, logic_interrupt_name })
        } else {
            let name_offset = br.read_u32()?;
            let interrupt_name_offset = br.read_u32()?;
            let battle_interrupt = br.read_bool()?;
            let logic_interrupt = br.read_bool()?;
            br.assert_i16(&[0])?;

            let name = br.get_shift_jis(name_offset.into())?;
            let logic_interrupt_name = match interrupt_name_offset {
                0 => None,
                offset => Some(br.get_shift_jis(offset.into())?),
            };
            Ok(Self { id, name, battle_interrupt, logic_interrupt, logic_interrupt_name })
        }
    }

    fn write(&self, bw: &mut Writer, long_format: bool, index: usize) -> Result<()> {
        bw.write_i32(self.id);
        if long_format {
            bw.write_bool(self.battle_interrupt);
            bw.write_bool(self.logic_interrupt);
            bw.write_i16(0);
            bw.reserve_i64(format!("NameOffset{index}"))?;
            bw.reserve_i64(format!("LogicInterruptNameOffset{index}"))
        } else {
            bw.reserve_u32(format!("NameOffset{index}"))?;
            bw.reserve_u32(format!("LogicInterruptNameOffset{index}"))?;
            bw.write_bool(self.battle_interrupt);
            bw.write_bool(self.logic_interrupt);
            bw.write_i16(0);
            Ok(())
        }
    }

    fn write_strings(&self, bw: &mut Writer, long_format: bool, index: usize) -> Result<()> {
        write_string(bw, long_format, format!("NameOffset{index}"), Some(&self.name))?;
        let interrupt_name = self.logic_interrupt_name.as_deref();
        write_string(bw, long_format, format!("LogicInterruptNameOffset{index}"), interrupt_name)
    }
}

/// Writes a string and fills in its offset, which is 0 when there is none.
fn write_string(bw: &mut Writer, long_format: bool, reservation: String, text: Option<&str>) -> Result<()> {
    let offset = if text.is_some() { bw.position() } else { 0 };
    if long_format {
        bw.fill_i64(reservation, offset)?;
        bw.write_utf16(text.unwrap_or_default(), text.is_some());
    } else {
        bw.fill_u32(reservation, offset as u32)?;
        bw.write_shift_jis(text.unwrap_or_default(), text.is_some());
    }
    Ok(())
}
