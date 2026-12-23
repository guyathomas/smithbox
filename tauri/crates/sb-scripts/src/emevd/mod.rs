//! EMEVD: a list of game area logic events, each with a script. Extensions: .evd, .emevd

pub mod args;
pub mod catalog;

use crate::emeld::{self, Emeld};
use crate::util::{count, has_magic, stored_count};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub use args::{arg_offsets, decode, pack_args, unpack_args, ArgType, ArgValue, DecodedArg};
pub use catalog::{ArgDef, ArgRole, ClassDef, EmevdCatalog, EnumDef, EnumValue, InstrDef};

/// The format an EMEVD or EMELD is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Game {
    /// Dark Souls 1 and 2 on PC.
    DarkSouls1,
    /// Dark Souls 1 and 2 on PS3 and Xbox 360.
    DarkSouls1BE,
    /// Bloodborne, and Scholar of the First Sin on all platforms.
    Bloodborne,
    DarkSouls3,
    /// Sekiro and later.
    Sekiro,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Emevd {
    pub format: Game,
    pub events: Vec<Event>,
    /// Offsets in the string data to linked file names, used from Bloodborne on.
    pub linked_file_offsets: Vec<i64>,
    /// Raw string data referenced by linked files and some instructions.
    pub string_data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    pub instructions: Vec<Instruction>,
    /// Parameters to be passed to this event.
    pub parameters: Vec<Parameter>,
    pub rest_behavior: RestBehaviorType,
    /// Stored separately, in an EMELD file.
    pub name: Option<String>,
    /// The parameters offset written when the event has no parameters. Usually -1, but some vanilla SDT and AC6 events
    /// store 0.
    pub empty_parameters_offset: i64,
}

/// What the event does when the player rests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RestBehaviorType {
    #[default]
    Default = 0,
    Restart = 1,
    End = 2,
    /// Used by Duskbloods events.
    Unknown3 = 3,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instruction {
    pub bank: i32,
    pub id: i32,
    /// The arguments as raw bytes; `unpack_args` and `args::decode` give their values.
    pub arg_data: Vec<u8>,
    /// Causes the instruction to only run in certain ceremonies.
    pub layer: Option<u32>,
}

/// Tells the game to substitute bytes in the arguments of an instruction with ones passed to the event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parameter {
    /// The index into the event's instruction list.
    pub instruction_index: i64,
    /// Index of the starting byte in the instruction's arguments.
    pub target_start_byte: i64,
    /// Index of the starting byte in the event's parameters.
    pub source_start_byte: i64,
    pub byte_count: i32,
    /// Always 0 before Sekiro, generally counts up from 1 for each parameter in an event.
    pub unk_id: i32,
}

#[derive(Default)]
struct Offsets {
    instructions: i64,
    layers: i64,
    parameters: i64,
    arguments: i64,
}

impl Default for Emevd {
    fn default() -> Self {
        Self::new(Game::DarkSouls1)
    }
}

impl Emevd {
    pub fn new(format: Game) -> Self {
        Self { format, events: Vec::new(), linked_file_offsets: Vec::new(), string_data: Vec::new() }
    }

    /// Whether instruction arguments are big-endian.
    pub fn big_endian(&self) -> bool {
        self.format == Game::DarkSouls1BE
    }

    /// Takes event names from an EMELD file, replacing existing names if `overwrite` is set.
    pub fn import_emeld(&mut self, eld: &Emeld, overwrite: bool) {
        // A name that comes later wins, for an ID listed twice
        let names: HashMap<i64, &str> = eld.events.iter().map(|e| (e.id, e.name.as_str())).collect();
        for event in &mut self.events {
            if overwrite || event.name.is_none() {
                if let Some(&name) = names.get(&event.id) {
                    event.name = Some(name.to_owned());
                }
            }
        }
    }

    /// The names of the events that have one, as an EMELD file.
    pub fn export_emeld(&self) -> Emeld {
        let named = self.events.iter().filter_map(|e| Some(emeld::Event { id: e.id, name: e.name.clone()? }));
        Emeld { format: self.format, events: named.collect() }
    }
}

impl SoulsFile for Emevd {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_magic(br, &["EVD\0"])
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_ascii(&["EVD\0"])?;
        let big_endian = br.read_bool()?;
        let is_64_bit = br.assert_i8(&[0, -1])? == -1;
        let unk06 = br.read_bool()?;
        let unk07 = br.assert_i8(&[0, -1])? == -1;
        br.big_endian = big_endian;
        br.varint_long = is_64_bit;

        let version = br.assert_i32(&[0xCC, 0xCD])?;
        br.read_i32()?; // File size

        let format = match (big_endian, is_64_bit, unk06, unk07, version) {
            (false, false, false, false, 0xCC) => Game::DarkSouls1,
            (true, false, false, false, 0xCC) => Game::DarkSouls1BE,
            (false, true, false, false, 0xCC) => Game::Bloodborne,
            (false, true, true, false, 0xCD) => Game::DarkSouls3,
            (false, true, true, true, 0xCD) => Game::Sekiro,
            _ => {
                return Err(Error::unsupported(format!(
                    "Unknown EMEVD format: BigEndian={big_endian} Is64Bit={is_64_bit} Unicode={unk06} Unk07={unk07} \
                     Version=0x{version:X}"
                )))
            }
        };

        let event_count = count(br.read_varint()?)?;
        let events_offset = br.read_varint()?;
        br.read_varint()?; // Instruction count
        let instructions = br.read_varint()?;
        br.assert_varint(&[0])?; // Unknown struct count
        br.read_varint()?; // Unknown struct offset
        br.read_varint()?; // Layer count
        let layers = br.read_varint()?;
        br.read_varint()?; // Parameter count
        let parameters = br.read_varint()?;
        let linked_file_count = br.read_varint()?;
        let linked_files_offset = br.read_varint()?;
        br.read_varint()?; // Argument data length
        let arguments = br.read_varint()?;
        let strings_length = br.read_varint()?;
        let strings_offset = br.read_varint()?;
        if !is_64_bit {
            br.assert_i32(&[0])?;
        }
        let offsets = Offsets { instructions, layers, parameters, arguments };

        br.set_position(events_offset);
        let mut events = Vec::new();
        for _ in 0..event_count {
            events.push(Event::read(br, format, &offsets)?);
        }

        // Empty sections can start past the end of the file, as in AC6 m01 and m99_05_21_00
        let mut linked_file_offsets = Vec::new();
        if linked_file_count > 0 {
            linked_file_offsets = br.get_varints(linked_files_offset, count(linked_file_count)?)?;
        }
        let mut string_data = Vec::new();
        if strings_length > 0 {
            string_data = br.get_bytes(strings_offset, count(strings_length)?)?.to_vec();
        }

        Ok(Self { format, events, linked_file_offsets, string_data })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let is_64_bit = self.format >= Game::Bloodborne;
        let instructions = || self.events.iter().flat_map(|e| &e.instructions);

        // Every layer in use, in the order they first appear
        let mut layer_offsets: HashMap<u32, i64> = HashMap::new();
        let mut layers = Vec::new();
        for layer in instructions().filter_map(|i| i.layer) {
            if layer_offsets.insert(layer, 0).is_none() {
                layers.push(layer);
            }
        }

        bw.write_ascii("EVD\0", false);
        bw.write_bool(self.big_endian());
        bw.write_i8(if is_64_bit { -1 } else { 0 });
        bw.write_bool(self.format >= Game::DarkSouls3);
        bw.write_i8(if self.format >= Game::Sekiro { -1 } else { 0 });
        bw.big_endian = self.big_endian();
        bw.varint_long = is_64_bit;

        bw.write_i32(if self.format < Game::DarkSouls3 { 0xCC } else { 0xCD });
        bw.reserve_i32("FileSize")?;

        bw.write_varint(stored_count(self.events.len())?.into());
        bw.reserve_varint("EventsOffset")?;
        bw.write_varint(stored_count(instructions().count())?.into());
        bw.reserve_varint("InstructionsOffset")?;
        bw.write_varint(0);
        bw.reserve_varint("Offset3")?;
        bw.write_varint(stored_count(layers.len())?.into());
        bw.reserve_varint("LayersOffset")?;
        bw.write_varint(stored_count(self.events.iter().map(|e| e.parameters.len()).sum())?.into());
        bw.reserve_varint("ParametersOffset")?;
        bw.write_varint(stored_count(self.linked_file_offsets.len())?.into());
        bw.reserve_varint("LinkedFilesOffset")?;
        bw.reserve_varint("ArgumentsLength")?;
        bw.reserve_varint("ArgumentsOffset")?;
        bw.write_varint(stored_count(self.string_data.len())?.into());
        bw.reserve_varint("StringsOffset")?;
        if !is_64_bit {
            bw.write_i32(0);
        }

        let mut offsets = Offsets::default();
        bw.fill_varint("EventsOffset", bw.position())?;
        for (i, event) in self.events.iter().enumerate() {
            event.write(bw, self.format, i)?;
        }

        offsets.instructions = bw.position();
        bw.fill_varint("InstructionsOffset", bw.position())?;
        for (i, event) in self.events.iter().enumerate() {
            event.write_instructions(bw, self.format, &offsets, i)?;
        }

        bw.fill_varint("Offset3", bw.position())?;

        offsets.layers = bw.position();
        bw.fill_varint("LayersOffset", bw.position())?;
        for layer in layers {
            layer_offsets.insert(layer, bw.position() - offsets.layers);
            write_layer(bw, layer);
        }
        for (i, event) in self.events.iter().enumerate() {
            for (j, instruction) in event.instructions.iter().enumerate() {
                let offset = instruction.layer.map_or(-1, |layer| layer_offsets[&layer]);
                let name = format!("Event{i}Instr{j}LayerOffset");
                if self.format < Game::DarkSouls3 {
                    bw.fill_i32(name, offset as i32)?;
                } else {
                    bw.fill_i64(name, offset)?;
                }
            }
        }

        offsets.arguments = bw.position();
        bw.fill_varint("ArgumentsOffset", bw.position())?;
        for (i, event) in self.events.iter().enumerate() {
            for (j, instruction) in event.instructions.iter().enumerate() {
                instruction.write_args(bw, self.format, &offsets, i, j)?;
            }
        }
        bw.pad_relative(offsets.arguments, 0x10)?;
        bw.fill_varint("ArgumentsLength", bw.position() - offsets.arguments)?;

        offsets.parameters = bw.position();
        bw.fill_varint("ParametersOffset", bw.position())?;
        for (i, event) in self.events.iter().enumerate() {
            event.write_parameters(bw, self.format, &offsets, i)?;
        }

        bw.fill_varint("LinkedFilesOffset", bw.position())?;
        for &offset in &self.linked_file_offsets {
            // Cut to 32 bits in the 64-bit formats as well, as in SoulsFormats
            bw.write_varint((offset as i32).into());
        }

        bw.fill_varint("StringsOffset", bw.position())?;
        bw.write_bytes(&self.string_data);

        bw.fill_i32("FileSize", bw.position() as i32)
    }
}

fn read_layer(br: &mut Reader) -> Result<u32> {
    br.assert_i32(&[2])?;
    let layer = br.read_u32()?;
    br.assert_varint(&[0])?;
    br.assert_varint(&[-1])?;
    br.assert_varint(&[1])?;
    Ok(layer)
}

fn write_layer(bw: &mut Writer, layer: u32) {
    bw.write_i32(2);
    bw.write_u32(layer);
    bw.write_varint(0);
    bw.write_varint(-1);
    bw.write_varint(1);
}

impl Default for Event {
    fn default() -> Self {
        Self::new(0, RestBehaviorType::Default)
    }
}

impl Event {
    pub fn new(id: i64, rest_behavior: RestBehaviorType) -> Self {
        Self {
            id,
            instructions: Vec::new(),
            parameters: Vec::new(),
            rest_behavior,
            name: None,
            empty_parameters_offset: -1,
        }
    }

    fn read(br: &mut Reader, format: Game, offsets: &Offsets) -> Result<Self> {
        let id = br.read_varint()?;
        let instruction_count = count(br.read_varint()?)?;
        let instructions_offset = br.read_varint()?;
        let parameter_count = count(br.read_varint()?)?;
        let parameters_offset = br.read_varint()?;
        let rest_behavior = match br.read_u32()? {
            0 => RestBehaviorType::Default,
            1 => RestBehaviorType::Restart,
            2 => RestBehaviorType::End,
            3 => RestBehaviorType::Unknown3,
            v => return Err(Error::invalid_data(format!("Unknown rest behavior of event {id}: 0x{v:X}"))),
        };
        br.assert_i32(&[0])?;

        let mut event = Self::new(id, rest_behavior);
        if instruction_count > 0 {
            br.at(offsets.instructions.saturating_add(instructions_offset), |br| {
                for _ in 0..instruction_count {
                    event.instructions.push(Instruction::read(br, format, offsets)?);
                }
                Ok(())
            })?;
        }
        if parameter_count == 0 {
            event.empty_parameters_offset = parameters_offset;
        } else {
            br.at(offsets.parameters.saturating_add(parameters_offset), |br| {
                for _ in 0..parameter_count {
                    event.parameters.push(Parameter::read(br)?);
                }
                Ok(())
            })?;
        }
        Ok(event)
    }

    fn write(&self, bw: &mut Writer, format: Game, index: usize) -> Result<()> {
        bw.write_varint(self.id);
        bw.write_varint(stored_count(self.instructions.len())?.into());
        bw.reserve_varint(format!("Event{index}InstrsOffset"))?;
        bw.write_varint(stored_count(self.parameters.len())?.into());
        reserve_offset(bw, format!("Event{index}ParamsOffset"), format < Game::Bloodborne, format < Game::DarkSouls3)?;
        bw.write_u32(self.rest_behavior as u32);
        bw.write_i32(0);
        Ok(())
    }

    fn write_instructions(&self, bw: &mut Writer, format: Game, offsets: &Offsets, index: usize) -> Result<()> {
        let offset = if self.instructions.is_empty() { -1 } else { bw.position() - offsets.instructions };
        bw.fill_varint(format!("Event{index}InstrsOffset"), offset)?;
        for (i, instruction) in self.instructions.iter().enumerate() {
            instruction.write(bw, format, index, i)?;
        }
        Ok(())
    }

    fn write_parameters(&self, bw: &mut Writer, format: Game, offsets: &Offsets, index: usize) -> Result<()> {
        let offset =
            if self.parameters.is_empty() { self.empty_parameters_offset } else { bw.position() - offsets.parameters };
        let name = format!("Event{index}ParamsOffset");
        if format < Game::DarkSouls3 {
            bw.fill_i32(name, offset as i32)?;
        } else {
            bw.fill_i64(name, offset)?;
        }
        for parameter in &self.parameters {
            parameter.write(bw);
        }
        Ok(())
    }
}

/// Reserves an offset that some 64-bit formats still store as 32 bits followed by zeroes, even when it is -1.
fn reserve_offset(bw: &mut Writer, name: String, short: bool, zero_extended: bool) -> Result<()> {
    if short {
        bw.reserve_i32(name)
    } else if zero_extended {
        bw.reserve_i32(name)?;
        bw.write_i32(0);
        Ok(())
    } else {
        bw.reserve_i64(name)
    }
}

impl Instruction {
    pub fn new(bank: i32, id: i32, arg_data: Vec<u8>) -> Self {
        Self { bank, id, arg_data, layer: None }
    }

    /// The arguments' values, given their types.
    pub fn unpack_args(&self, types: &[ArgType], big_endian: bool) -> Result<Vec<ArgValue>> {
        args::unpack_args(&self.arg_data, types, big_endian)
    }

    fn read(br: &mut Reader, format: Game, offsets: &Offsets) -> Result<Self> {
        let bank = br.read_i32()?;
        let id = br.read_i32()?;
        let args_length = br.read_varint()?;
        let args_offset = br.read_varint()?;
        let layer_offset = if format < Game::DarkSouls3 {
            let offset = br.read_i32()?;
            br.assert_i32(&[0])?;
            offset.into()
        } else {
            br.read_i64()?
        };

        let mut arg_data = Vec::new();
        if args_length > 0 {
            arg_data = br.get_bytes(offsets.arguments.saturating_add(args_offset), count(args_length)?)?.to_vec();
        }
        let mut layer = None;
        if layer_offset != -1 {
            layer = Some(br.at(offsets.layers.saturating_add(layer_offset), read_layer)?);
        }
        Ok(Self { bank, id, arg_data, layer })
    }

    fn write(&self, bw: &mut Writer, format: Game, event: usize, index: usize) -> Result<()> {
        bw.write_i32(self.bank);
        bw.write_i32(self.id);
        bw.write_varint(stored_count(self.arg_data.len())?.into());
        let args_offset = format!("Event{event}Instr{index}ArgsOffset");
        reserve_offset(bw, args_offset, format < Game::Bloodborne, format < Game::Sekiro)?;
        let layer_offset = format!("Event{event}Instr{index}LayerOffset");
        reserve_offset(bw, layer_offset, false, format < Game::DarkSouls3)
    }

    fn write_args(&self, bw: &mut Writer, format: Game, offsets: &Offsets, event: usize, index: usize) -> Result<()> {
        let offset = if self.arg_data.is_empty() { -1 } else { bw.position() - offsets.arguments };
        let name = format!("Event{event}Instr{index}ArgsOffset");
        if format < Game::Sekiro {
            bw.fill_i32(name, offset as i32)?;
        } else {
            bw.fill_i64(name, offset)?;
        }
        bw.write_bytes(&self.arg_data);
        bw.pad(4)?;
        Ok(())
    }
}

impl Parameter {
    fn read(br: &mut Reader) -> Result<Self> {
        Ok(Self {
            instruction_index: br.read_varint()?,
            target_start_byte: br.read_varint()?,
            source_start_byte: br.read_varint()?,
            byte_count: br.read_i32()?,
            unk_id: br.read_i32()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_varint(self.instruction_index);
        bw.write_varint(self.target_start_byte);
        bw.write_varint(self.source_start_byte);
        bw.write_i32(self.byte_count);
        bw.write_i32(self.unk_id);
    }
}
