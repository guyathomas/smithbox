//! EDD: names for the machines, states and commands of an ESD, published for DS2 and in a debug build of ER. The games
//! don't read it. Extension: .edd

use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The descriptions of an ESD. Can only be read: SoulsFormats doesn't write it either.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edd {
    /// Whether offsets and counts are 64-bit.
    pub long_format: bool,
    /// 1 for DS2, 2 for ER.
    pub version: i32,
    /// The built-in functions the ESD can use.
    pub function_specs: Vec<FunctionSpec>,
    /// The built-in commands the ESD can use.
    pub command_specs: Vec<CommandSpec>,
    pub machines: Vec<MachineDesc>,
    pub unk80: i32,
    pub unk_b0: [i32; 4],
}

/// A built-in function.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionSpec {
    /// What the ESD calls the function with.
    pub id: i32,
    pub name: String,
    pub unk06: u8,
    pub unk07: u8,
}

/// A built-in command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSpec {
    /// What the ESD calls the command with.
    pub id: i64,
    pub name: String,
    pub unk0e: i16,
}

/// A command in a state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandDesc {
    /// Often the name of the command's spec, but sometimes one of its own.
    pub name: String,
}

/// The commands in the pass block of a condition. Blocks with only the return command (bank 7, ID -1) don't seem to be
/// included, so there are few of these in DS2.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassCommandDesc {
    pub pass_commands: Vec<CommandDesc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDesc {
    pub id: i64,
    pub name: String,
    pub entry_commands: Vec<CommandDesc>,
    pub exit_commands: Vec<CommandDesc>,
    pub while_commands: Vec<CommandDesc>,
    pub pass_commands: Vec<PassCommandDesc>,
    /// The number of conditions; there is nothing to know about each.
    pub condition_count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineDesc {
    pub id: i32,
    pub name: String,
    pub unk06: i16,
    /// The parameters of a machine that others can call.
    pub param_names: [Option<String>; 8],
    pub states: Vec<StateDesc>,
}

/// The strings of the file, which everything refers to by index.
struct Names {
    strings: Vec<String>,
    /// The bytes that may still be copied. Names are meant to be shared, but in a damaged file a few bytes could stand
    /// for a long name each time.
    copies_left: usize,
}

impl Names {
    fn get(&mut self, index: i16) -> Result<String> {
        let name = usize::try_from(index)
            .ok()
            .and_then(|i| self.strings.get(i))
            .ok_or_else(|| Error::invalid_data(format!("String {index} doesn't exist")))?;
        self.copies_left = self
            .copies_left
            .checked_sub(name.len())
            .ok_or_else(|| Error::invalid_data("The names are too long for the size of the file"))?;
        Ok(name.clone())
    }

    fn read(&mut self, br: &mut Reader) -> Result<String> {
        let index = br.read_i16()?;
        self.get(index)
    }
}

/// Things by their offset. Each is taken out once.
type ByOffset<T> = HashMap<i64, T>;

/// Where a list's items are.
struct Span {
    offset: i64,
    count: i64,
}

impl Span {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self { offset: br.read_varint()?, count: br.read_varint()? })
    }

    fn take<T>(self, items: &mut ByOffset<T>, item_size: i32) -> Result<Vec<T>> {
        self.offsets(item_size).map(|offset| items.remove(&offset).ok_or_else(|| missing(offset))).collect()
    }

    fn offsets(&self, item_size: i32) -> impl Iterator<Item = i64> {
        let first = self.offset;
        (0..self.count).map(move |i| first.wrapping_add(i.wrapping_mul(item_size.into())))
    }
}

fn missing(offset: i64) -> Error {
    Error::invalid_data(format!("There is no description at 0x{offset:X}, or it is used twice"))
}

impl SoulsFile for Edd {
    /// SoulsFormats can't tell.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("EDD files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        let long_format = br.assert_ascii(&["fSSL", "fsSL"])? == "fsSL";
        br.varint_long = long_format;
        let either = |long: i32, short: i32| if long_format { long } else { short };

        br.assert_i32(&[1])?;
        let version = br.assert_i32(&[1, 2])?;
        br.assert_i32(&[version])?;
        br.assert_i32(&[0x7C])?;
        let data_size = br.read_i32()?;
        br.assert_i32(&[11])?;

        // The sizes and counts of each kind of item. Negative counts are the same as none
        br.assert_i32(&[either(0x58, 0x34)])?;
        br.assert_i32(&[1])?;
        br.assert_i32(&[either(0x10, 8)])?;
        let string_count = br.read_i32()?;
        br.assert_i32(&[4])?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[8])?;
        let function_spec_count = br.read_i32()?;
        let condition_size = br.assert_i32(&[either(0x10, 8)])?;
        let condition_count = br.read_i32()?;
        br.assert_i32(&[either(0x10, 8)])?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[either(0x18, 0x10)])?;
        let command_spec_count = br.read_i32()?;
        let command_size = br.assert_i32(&[4])?;
        let command_count = br.read_i32()?;
        let pass_command_size = br.assert_i32(&[either(0x10, 8)])?;
        let pass_command_count = br.read_i32()?;
        let state_size = br.assert_i32(&[either(0x78, 0x3C)])?;
        let state_count = br.read_i32()?;
        br.assert_i32(&[either(0x48, 0x30)])?;
        let machine_count = br.read_i32()?;

        let strings_offset = br.read_i32()?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[strings_offset])?;
        let unk80 = br.read_i32()?;
        br.assert_i32(&[data_size])?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[data_size])?;
        br.assert_i32(&[0])?;

        let data_start = br.position();
        br.assert_varint(&[0])?;
        br.read_varint()?; // Command spec offset
        br.assert_varint(&[command_spec_count.into()])?;
        br.read_varint()?; // Function spec offset
        br.assert_varint(&[function_spec_count.into()])?;
        br.read_varint()?; // Machine offset
        br.assert_i32(&[machine_count])?;
        let unk_b0 = [br.read_i32()?, br.read_i32()?, br.read_i32()?, br.read_i32()?];
        if long_format {
            br.assert_i32(&[0])?;
        }
        br.assert_varint(&[either(0x58, 0x34).into()])?;
        br.assert_varint(&[string_count.into()])?;

        let mut names = Names { strings: Vec::new(), copies_left: br.data().len().saturating_mul(64) };
        let mut strings_left = br.data().len().saturating_mul(8);
        for _ in 0..string_count {
            let string_offset = br.read_varint()?;
            br.read_varint()?; // Length, which isn't needed since they are terminated
            let string = br.get_utf16(data_start.saturating_add(string_offset))?;
            strings_left = strings_left
                .checked_sub(string.len())
                .ok_or_else(|| Error::invalid_data("The strings overlap too much for the size of the file"))?;
            names.strings.push(string);
        }

        let function_specs =
            (0..function_spec_count).map(|_| FunctionSpec::read(br, &mut names)).collect::<Result<_>>()?;

        let mut conditions = HashSet::new();
        for _ in 0..condition_count {
            conditions.insert(br.position() - data_start);
            br.assert_varint(&[-1])?;
            br.assert_varint(&[0])?;
        }

        let command_specs =
            (0..command_spec_count).map(|_| CommandSpec::read(br, &mut names)).collect::<Result<_>>()?;

        let mut commands = ByOffset::new();
        for _ in 0..command_count {
            commands.insert(br.position() - data_start, CommandDesc::read(br, &mut names)?);
        }
        if long_format {
            br.pad_relative(data_start, 8)?;
        }

        let mut pass_commands = ByOffset::new();
        for _ in 0..pass_command_count {
            let offset = br.position() - data_start;
            let pass_command = PassCommandDesc { pass_commands: Span::read(br)?.take(&mut commands, command_size)? };
            pass_commands.insert(offset, pass_command);
        }

        let mut states = ByOffset::new();
        for _ in 0..state_count {
            let offset = br.position() - data_start;
            let id = br.read_varint()?;
            let name_index_offset = br.read_varint()?;
            br.assert_varint(&[1])?;
            let entry = Span::read(br)?;
            let exit = Span::read(br)?;
            let r#while = Span::read(br)?;
            let pass = Span::read(br)?;
            let state_conditions = Span::read(br)?;
            br.assert_varint(&[-1])?;
            br.assert_varint(&[0])?;

            let mut state = StateDesc {
                id,
                name: names.get(br.get_i16(data_start.saturating_add(name_index_offset))?)?,
                entry_commands: entry.take(&mut commands, command_size)?,
                exit_commands: exit.take(&mut commands, command_size)?,
                while_commands: r#while.take(&mut commands, command_size)?,
                pass_commands: pass.take(&mut pass_commands, pass_command_size)?,
                condition_count: 0,
            };
            for offset in state_conditions.offsets(condition_size) {
                if !conditions.remove(&offset) {
                    return Err(missing(offset));
                }
                state.condition_count += 1;
            }
            states.insert(offset, state);
        }

        let mut machines = Vec::new();
        for _ in 0..machine_count {
            machines.push(MachineDesc::read(br, &mut names, &mut states, state_size, version, data_start)?);
        }

        if !(conditions.is_empty() && commands.is_empty() && pass_commands.is_empty() && states.is_empty()) {
            return Err(Error::invalid_data("There are ESD descriptions that nothing uses"));
        }
        Ok(Self { long_format, version, function_specs, command_specs, machines, unk80, unk_b0 })
    }

    fn write_to(&self, _bw: &mut Writer) -> Result<()> {
        Err(Error::unsupported("EDD files can only be read"))
    }
}

impl FunctionSpec {
    fn read(br: &mut Reader, names: &mut Names) -> Result<Self> {
        Ok(Self { id: br.read_i32()?, name: names.read(br)?, unk06: br.read_u8()?, unk07: br.read_u8()? })
    }
}

impl CommandSpec {
    fn read(br: &mut Reader, names: &mut Names) -> Result<Self> {
        let id = br.read_varint()?;
        br.assert_varint(&[-1])?;
        br.assert_i32(&[0])?;
        Ok(Self { id, name: names.read(br)?, unk0e: br.read_i16()? })
    }
}

impl CommandDesc {
    fn read(br: &mut Reader, names: &mut Names) -> Result<Self> {
        let name = names.read(br)?;
        br.assert_u8(&[1])?;
        br.assert_u8(&[0xFF])?;
        Ok(Self { name })
    }
}

impl MachineDesc {
    fn read(
        br: &mut Reader,
        names: &mut Names,
        states: &mut ByOffset<StateDesc>,
        state_size: i32,
        version: i32,
        data_start: i64,
    ) -> Result<Self> {
        let id = br.read_i32()?;
        let name = names.read(br)?;
        let unk06 = br.read_i16()?;

        let mut param_indices = [-1; 8];
        if version >= 2 {
            // Up to 8 indices elsewhere, instead of always 8 here
            let params = Span::read(br)?;
            for (index, offset) in param_indices.iter_mut().zip(params.offsets(2)) {
                *index = br.get_i16(data_start.saturating_add(offset))?;
            }
        } else {
            for index in &mut param_indices {
                *index = br.read_i16()?;
            }
        }
        for value in [-1, 0, -1, 0] {
            br.assert_varint(&[value])?;
        }
        let states = Span::read(br)?.take(states, state_size)?;

        let mut param_names = [const { None }; 8];
        for (name, index) in param_names.iter_mut().zip(param_indices) {
            if index >= 0 {
                *name = Some(names.get(index)?);
            }
        }
        Ok(Self { id, name, unk06, param_names, states })
    }
}
