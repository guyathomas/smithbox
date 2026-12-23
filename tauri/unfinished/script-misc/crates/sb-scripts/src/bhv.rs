//! BHV: behavior state machines, introduced in AC6. They are in chr behbnds: basenormal.bhv, weapon.bhv and wNNN.bhv.
//!
//! Offsets in the file are relative to 0x20, and the data is always in the same order: header, preamble, states, state
//! data, transitions, transition params, conditions, condition data, animations, struct C, struct D, struct DA, strings.
//! Data of a variable length has no length stored, only where the next one starts.

use crate::util::{count, stored_count, ReadLimit};
use sb_io::{encoding, Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

const DATA_START: i64 = 0x20;
const HEADER_END: i64 = 0x40;
const TRANSITION_SIZE: i64 = 0x20;
const CONDITION_SIZE: i64 = 0x10;
const STRUCT_D_SIZE: i64 = 0x20;

/// Which state machine a [`Bhv`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BhvKind {
    /// No preamble and no data; weapon.bhv.
    Empty,
    /// Weapon state machine; wNNN.bhv.
    Weapon,
    /// Body state machine; basenormal.bhv.
    Base,
    /// A preamble size not seen in the game files.
    Unknown,
}

/// A behavior state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bhv {
    /// 5 and 6 (launch-era), 10 and 12. Decides the size of states, animations and struct DA.
    pub version: i16,
    /// Always 3.
    pub unk02: i16,
    /// 0xE0 bytes in basenormal.bhv, 0x40 bytes in wNNN.bhv (starting with the weapon number as a short), absent in
    /// weapon.bhv.
    pub preamble: Vec<u8>,
    pub states: Vec<State>,
    /// Animation records, which the states refer to by index (see [`v12::BODY_ANIMATION_INDEX`]). Each has
    /// [`Bhv::animation_size`] bytes and starts with a TAE animation ID.
    pub animations: Vec<Vec<u8>>,
    /// Size of each struct C; stored even when there are none, and differs between behbnds.
    pub struct_c_size: i16,
    /// Templates for working buffers. The game allocates one for each at load, of a size it chooses, and copies the
    /// record into it.
    pub struct_cs: Vec<Vec<u8>>,
    pub struct_ds: Vec<StructD>,
    /// Name table at the end of the file; only in basenormal.bhv.
    pub strings: Option<Vec<String>>,
}

/// A state of the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Unique within a file, often but not always equal to the state's index.
    pub id: i16,
    /// Looks like a kind of state. Decides the layout of `data`, together with fields in `body`.
    pub kind: i16,
    /// 0x10 bytes less than [`Bhv::state_size`].
    pub body: Vec<u8>,
    /// Often empty.
    pub data: Vec<u8>,
    /// Transitions out of this state, checked in order.
    pub transitions: Vec<Transition>,
}

/// A transition to another state, taken when its conditions are met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transition {
    pub target_state_index: i32,
    pub conditions: Vec<Condition>,
    /// Byte 1 is a type: 1 (0x1C bytes) in versions 5 and 6, 3 (0x20 bytes) or 4 (0x34 bytes) in versions 10 and 12.
    pub params: Vec<u8>,
}

/// A condition of a transition.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    /// Decides the layout of `data`. The numbers mean other things in other versions.
    pub r#type: u8,
    /// 0 or 1.
    pub unk02: u8,
    /// 0 or 1, usually 1.
    pub unk03: u8,
    /// 0 or 1.
    pub unk08: u8,
    /// 0 or 1, rarely 1.
    pub unk0b: u8,
    /// Arguments of the condition; may be empty.
    pub data: Vec<u8>,
}

/// Unknown record owning a list of struct DA.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructD {
    pub unk10: i32,
    /// [`Bhv::struct_da_size`] bytes each.
    pub struct_das: Vec<Vec<u8>>,
}

/// Offsets of fields in [`State::body`], [`Condition::data`], the animation records and the preamble, for version 12.
/// They were found by matching values against the game's enums in all AC6 files; earlier versions have other layouts.
pub mod v12 {
    /// Weapon states: LOCAL_ACTION_TYPE_ENUM, u8.
    pub const WEAPON_BODY_LOCAL_ACTION_TYPE: usize = 0x5F;
    /// Weapon states: four ATK_ACTION_TYPE_ENUM slots, u8 each.
    pub const WEAPON_BODY_ATK_ACTION_TYPES: usize = 0x60;
    /// Base states: ACTION_AI_TYPE_ENUM, u8.
    pub const BASE_BODY_ACTION_AI_TYPE: usize = 0x5E;
    /// Base states: ACTION_SOUND_TYPE_ENUM, u8.
    pub const BASE_BODY_ACTION_SOUND_TYPE: usize = 0x5F;
    /// Base states: four ACTION_TYPE_ENUM slots, u8 each.
    pub const BASE_BODY_ACTION_TYPES: usize = 0x61;
    /// Condition type 30: ACTION_TYPE_ENUM, u8.
    pub const CONDITION30_ACTION_TYPE: usize = 0x0;
    /// Condition type 57: ATK_ACTION_TYPE_ENUM, u8.
    pub const CONDITION57_ATK_ACTION_TYPE: usize = 0x2;
    /// Condition type 48: LOCAL_ACTION_TYPE_ENUM, u8.
    pub const CONDITION48_LOCAL_ACTION_TYPE: usize = 0x18;
    /// Both kinds of states: index of the animation record, i16 (-1 for none). In all versions.
    pub const BODY_ANIMATION_INDEX: usize = 0x0;
    /// Weapon states: two more indices of animation records, i16 each (0x52 and 0x54).
    pub const WEAPON_BODY_ANIMATION_INDEX2: usize = 0x52;
    /// Animation record: TAE animation ID, i32 (-1 for none). Also in versions 5 and 10.
    pub const ANIMATION_ID: usize = 0x0;
    /// Animation record: three more TAE animation IDs, i32 each (-1 for none).
    pub const ANIMATION_EXTRA_IDS: usize = 0xC;
    /// Animation record: f32, 0.2 in almost every record; probably the blend time.
    pub const ANIMATION_BLEND_TIME: usize = 0x20;
    /// Weapon animation records: four pairs of an i16 part (15 to 18) and i16 value (25 to 100), 0xFFFF when unused.
    /// Probably blend weights of body parts in percent.
    pub const ANIMATION_PART_WEIGHTS: usize = 0x44;
    /// Weapon preamble: i16 state indices at 0x2, 0x6, 0x8, 0xA and 0x16.
    pub const WEAPON_PREAMBLE_STATE_INDEX: usize = 0x8;
    /// Base preamble: i16 state indices at 0xCC, 0xCE and 0xD0, and 0xD4 from version 11.
    pub const BASE_PREAMBLE_STATE_INDICES: usize = 0xCC;
    /// Base preamble: u8 flag which decides whether the u8 value after it is used.
    pub const BASE_PREAMBLE_FLAG: usize = 0xA4;
    /// Condition type 43: SpEffectParam row ID, i32. Also in versions 5 and 6.
    pub const CONDITION43_SP_EFFECT_ID: usize = 0x4;
    /// Transition params (types 3 and 4): BehaviorChangeStateMatrixParam row ID, i32. Also in version 10.
    pub const PARAMS_CHANGE_STATE_MATRIX_ID: usize = 0x4;
}

impl Default for Bhv {
    fn default() -> Self {
        Self {
            version: 12,
            unk02: 3,
            preamble: vec![0; 0x40],
            states: Vec::new(),
            animations: Vec::new(),
            struct_c_size: 0,
            struct_cs: Vec::new(),
            struct_ds: Vec::new(),
            strings: None,
        }
    }
}

impl Default for State {
    /// A state for versions 10 and 12.
    fn default() -> Self {
        Self::new(0xA0)
    }
}

impl Default for Transition {
    /// A transition to the first state, with params of type 3.
    fn default() -> Self {
        let mut params = vec![0; 0x20];
        params[1] = 3;
        Self { target_state_index: 0, conditions: Vec::new(), params }
    }
}

impl Bhv {
    /// Told by the size of the preamble. Base and weapon states have different bodies.
    pub fn kind(&self) -> BhvKind {
        match self.preamble.len() {
            0 => BhvKind::Empty,
            0x40 => BhvKind::Weapon,
            0xE0 => BhvKind::Base,
            _ => BhvKind::Unknown,
        }
    }

    /// Size of a state in this version.
    pub fn state_size(&self) -> usize {
        if self.version >= 10 {
            0xA0
        } else {
            0x80
        }
    }

    /// Size of an animation record in this version.
    pub fn animation_size(&self) -> usize {
        match self.version {
            7.. => 0x60,
            6 => 0x50,
            4 | 5 => 0x40,
            _ => 0x30,
        }
    }

    /// Size of a struct DA in this version.
    pub fn struct_da_size(&self) -> usize {
        if self.version >= 8 {
            0x30
        } else {
            0x20
        }
    }
}

/// Offsets of data that follows other data of its kind, whose lengths aren't stored.
#[derive(Default)]
struct Payloads {
    offsets: Vec<i32>,
}

impl Payloads {
    /// Each runs to the next one, and the last to the nearest of the boundaries, which may be where it starts itself.
    fn read(&self, br: &mut Reader, boundaries: &[&[i32]]) -> Result<Vec<Vec<u8>>> {
        let mut data = Vec::with_capacity(self.offsets.len());
        for (i, &start) in self.offsets.iter().enumerate() {
            let end = match self.offsets.get(i + 1) {
                Some(&next) => next,
                None => boundaries.iter().copied().flatten().copied().filter(|&b| b >= start).min().unwrap_or(i32::MAX),
            };
            let length = i64::from(end) - i64::from(start);
            data.push(read_record(br, DATA_START + i64::from(start), count(length)?)?);
        }
        Ok(data)
    }
}

fn read_record(br: &mut Reader, position: i64, size: usize) -> Result<Vec<u8>> {
    Ok(br.get_bytes(position, size)?.to_vec())
}

fn read_records(br: &mut Reader, offset: i32, count: usize, size: usize) -> Result<Vec<Vec<u8>>> {
    let start = DATA_START + i64::from(offset);
    (0..count).map(|i| read_record(br, start + (i * size) as i64, size)).collect()
}

impl SoulsFile for Bhv {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= HEADER_END
            && matches!(br.get_i16(0)?, 5 | 6 | 10 | 12)
            && br.get_i16(2)? == 3
            && i64::from(br.get_i32(4)?) == br.length())
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        let version = br.assert_i16(&[5, 6, 10, 12])?;
        let unk02 = br.read_i16()?;
        let length = i32::try_from(br.length()).map_err(|_| Error::invalid_data("The file is too large for a BHV"))?;
        br.assert_i32(&[length])?;
        br.assert_pattern(0x18, 0)?;

        let states_offset = br.read_i32()?;
        let state_count = count(br.read_i32()?)?;
        let animations_offset = br.read_i32()?;
        let animation_count = count(br.read_i32()?)?;
        let struct_cs_offset = br.read_i32()?;
        let struct_c_count = count(br.read_i16()?)?;
        let struct_c_size = br.read_i16()?;
        let struct_ds_offset = br.read_i32()?;
        let struct_d_count = count(br.read_i32()?)?;

        let preamble_size = count(DATA_START + i64::from(states_offset) - HEADER_END)?;
        let mut bhv = Self {
            version,
            unk02,
            preamble: read_record(br, HEADER_END, preamble_size)?,
            struct_c_size,
            ..Self::default()
        };

        let mut state_data = Payloads::default();
        let mut params = Payloads::default();
        let mut condition_data = Payloads::default();
        // A state or transition with nothing to point at still has the position the writer was at, which can be where
        // the next kind of data starts
        let mut transition_bounds = Vec::new();
        let mut condition_bounds = Vec::new();
        let mut limit = ReadLimit::new(br);

        for i in 0..state_count {
            br.set_position(DATA_START + i64::from(states_offset) + (i * bhv.state_size()) as i64);
            let (id, kind) = (br.read_i16()?, br.read_i16()?);
            state_data.offsets.push(br.read_i32()?);
            let transitions_offset = br.read_i32()?;
            let transition_count = count(br.read_i32()?)?;
            let body = br.read_bytes(bhv.state_size() - 0x10)?.to_vec();
            transition_bounds.push(transitions_offset);
            limit.take(transition_count, TRANSITION_SIZE as usize)?;

            let mut transitions = Vec::new();
            for t in 0..transition_count as i64 {
                br.set_position(DATA_START + i64::from(transitions_offset) + t * TRANSITION_SIZE);
                let target_state_index = br.read_i32()?;
                let conditions_offset = br.read_i32()?;
                let condition_count = count(br.read_i32()?)?;
                params.offsets.push(br.read_i32()?);
                br.assert_pattern(0x10, 0)?;
                condition_bounds.push(conditions_offset);
                limit.take(condition_count, CONDITION_SIZE as usize)?;

                let mut conditions = Vec::new();
                for c in 0..condition_count as i64 {
                    br.set_position(DATA_START + i64::from(conditions_offset) + c * CONDITION_SIZE);
                    let (condition, data_offset) = Condition::read(br)?;
                    conditions.push(condition);
                    condition_data.offsets.push(data_offset);
                }
                transitions.push(Transition { target_state_index, conditions, params: Vec::new() });
            }
            bhv.states.push(State { id, kind, body, data: Vec::new(), transitions });
        }

        bhv.animations = read_records(br, animations_offset, animation_count, bhv.animation_size())?;
        if struct_c_count > 0 {
            bhv.struct_cs = read_records(br, struct_cs_offset, struct_c_count, count(struct_c_size)?)?;
        }

        // The strings come after everything else, wherever that ends
        let mut strings_offset =
            i64::from(struct_cs_offset) + bhv.struct_cs.iter().map(|record| record.len() as i64).sum::<i64>();
        for i in 0..struct_d_count as i64 {
            let offset = i64::from(struct_ds_offset) + i * STRUCT_D_SIZE;
            br.set_position(DATA_START + offset);
            let struct_das_offset = br.read_i32()?;
            let struct_da_count = count(br.read_i32()?)?;
            br.assert_i32(&[0])?;
            br.assert_i32(&[0])?;
            let unk10 = br.read_i32()?;
            br.assert_pattern(0xC, 0)?;
            limit.take(struct_da_count, bhv.struct_da_size())?;
            let struct_das = read_records(br, struct_das_offset, struct_da_count, bhv.struct_da_size())?;

            let struct_das_end = i64::from(struct_das_offset) + (struct_da_count * bhv.struct_da_size()) as i64;
            strings_offset = strings_offset.max(offset + STRUCT_D_SIZE).max(struct_das_end);
            bhv.struct_ds.push(StructD { unk10, struct_das });
        }
        // C# has the sum wrap around to a negative position
        let strings_position = i32::try_from(DATA_START + strings_offset)
            .map_err(|_| Error::invalid_data(format!("The strings can't start at 0x{strings_offset:X}")))?;

        let later_bounds = [animations_offset, struct_cs_offset, length - 0x20, strings_position - 0x20];
        let mut state_data =
            state_data.read(br, &[&transition_bounds, &params.offsets, &condition_bounds, &later_bounds])?.into_iter();
        let mut params = params.read(br, &[&condition_bounds, &later_bounds])?.into_iter();
        let mut condition_data = condition_data.read(br, &[&later_bounds])?.into_iter();
        for state in &mut bhv.states {
            state.data = state_data.next().unwrap_or_default();
            for transition in &mut state.transitions {
                transition.params = params.next().unwrap_or_default();
                for condition in &mut transition.conditions {
                    condition.data = condition_data.next().unwrap_or_default();
                }
            }
        }

        if strings_position < length {
            br.set_position(strings_position.into());
            let string_count = count(br.read_i16()?)?;
            let offsets = br.read_i16s(string_count)?;
            let start = br.position();
            let strings =
                offsets.into_iter().map(|offset| limit.at(br, start + i64::from(offset), |br, _| br.read_shift_jis()));
            bhv.strings = Some(strings.collect::<Result<_>>()?);
        }
        Ok(bhv)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_i16(self.version);
        bw.write_i16(self.unk02);
        bw.reserve_i32("FileSize")?;
        bw.write_pattern(0x18, 0);

        bw.reserve_i32("StatesOffset")?;
        bw.write_i32(stored_count(self.states.len())?);
        bw.reserve_i32("OffsetB")?;
        bw.write_i32(stored_count(self.animations.len())?);
        bw.reserve_i32("OffsetC")?;
        bw.write_i16(short_count(self.struct_cs.len(), "struct C")?);
        bw.write_i16(self.struct_c_size);
        bw.reserve_i32("OffsetD")?;
        bw.write_i32(stored_count(self.struct_ds.len())?);
        bw.write_bytes(&self.preamble);

        fill_position(bw, "StatesOffset")?;
        for (i, state) in self.states.iter().enumerate() {
            bw.write_i16(state.id);
            bw.write_i16(state.kind);
            bw.reserve_i32(format!("StateData{i}"))?;
            bw.reserve_i32(format!("StateTransitions{i}"))?;
            bw.write_i32(stored_count(state.transitions.len())?);
            write_fixed(bw, &state.body, self.state_size() - 0x10, "state body")?;
        }
        for (i, state) in self.states.iter().enumerate() {
            fill_position(bw, format!("StateData{i}"))?;
            bw.write_bytes(&state.data);
        }

        let transitions = || self.states.iter().flat_map(|state| &state.transitions).enumerate();
        let mut index = 0;
        for (i, state) in self.states.iter().enumerate() {
            fill_position(bw, format!("StateTransitions{i}"))?;
            for transition in &state.transitions {
                bw.write_i32(transition.target_state_index);
                bw.reserve_i32(format!("TransitionConditions{index}"))?;
                bw.write_i32(stored_count(transition.conditions.len())?);
                bw.reserve_i32(format!("TransitionParams{index}"))?;
                bw.write_pattern(0x10, 0);
                index += 1;
            }
        }
        for (i, transition) in transitions() {
            fill_position(bw, format!("TransitionParams{i}"))?;
            bw.write_bytes(&transition.params);
        }

        let conditions = || transitions().flat_map(|(_, transition)| &transition.conditions).enumerate();
        let mut index = 0;
        for (i, transition) in transitions() {
            fill_position(bw, format!("TransitionConditions{i}"))?;
            for condition in &transition.conditions {
                condition.write(bw, index)?;
                index += 1;
            }
        }
        for (i, condition) in conditions() {
            fill_position(bw, format!("ConditionData{i}"))?;
            bw.write_bytes(&condition.data);
        }

        fill_position(bw, "OffsetB")?;
        for animation in &self.animations {
            write_fixed(bw, animation, self.animation_size(), "animation")?;
        }
        fill_position(bw, "OffsetC")?;
        for struct_c in &self.struct_cs {
            write_fixed(bw, struct_c, count(self.struct_c_size)?, "struct C")?;
        }

        // weapon.bhv, which has nothing in it, leaves this offset at 0
        if self.struct_ds.is_empty() && self.preamble.is_empty() {
            bw.fill_i32("OffsetD", 0)?;
        } else {
            fill_position(bw, "OffsetD")?;
        }
        for (i, struct_d) in self.struct_ds.iter().enumerate() {
            bw.reserve_i32(format!("StructDAs{i}"))?;
            bw.write_i32s(&[stored_count(struct_d.struct_das.len())?, 0, 0, struct_d.unk10]);
            bw.write_pattern(0xC, 0);
        }
        for (i, struct_d) in self.struct_ds.iter().enumerate() {
            fill_position(bw, format!("StructDAs{i}"))?;
            for struct_da in &struct_d.struct_das {
                write_fixed(bw, struct_da, self.struct_da_size(), "struct DA")?;
            }
        }

        if let Some(strings) = &self.strings {
            bw.write_i16(short_count(strings.len(), "strings")?);
            let mut offset = 0;
            for string in strings {
                bw.write_i16(short_count(offset, "bytes of strings")?);
                offset += encoding::encode_shift_jis(string).len() + 1;
            }
            strings.iter().for_each(|string| bw.write_shift_jis(string, true));
        }
        let size = i32::try_from(bw.position()).map_err(|_| too_large())?;
        bw.fill_i32("FileSize", size)
    }
}

fn too_large() -> Error {
    Error::invalid_operation("The file is too large for the format")
}

/// Fills an offset with the current position.
fn fill_position(bw: &mut Writer, name: impl Into<String>) -> Result<()> {
    let offset = i32::try_from(bw.position() - DATA_START).map_err(|_| too_large())?;
    bw.fill_i32(name, offset)
}

/// C# cuts these to 16 bits, which breaks the file.
fn short_count(length: usize, what: &str) -> Result<i16> {
    i16::try_from(length).map_err(|_| Error::invalid_operation(format!("Too many {what} for a BHV: {length}")))
}

fn write_fixed(bw: &mut Writer, bytes: &[u8], size: usize, what: &str) -> Result<()> {
    if bytes.len() != size {
        return Err(Error::invalid_operation(format!("A {what} must be 0x{size:X} bytes, not 0x{:X}", bytes.len())));
    }
    bw.write_bytes(bytes);
    Ok(())
}

impl State {
    /// A state with an empty body, for a state size (see [`Bhv::state_size`]).
    pub fn new(state_size: usize) -> Self {
        Self {
            id: 0,
            kind: 0,
            body: vec![0; state_size.saturating_sub(0x10)],
            data: Vec::new(),
            transitions: Vec::new(),
        }
    }
}

impl Condition {
    /// Returns the offset of the data as well.
    fn read(br: &mut Reader) -> Result<(Self, i32)> {
        let r#type = br.read_u8()?;
        br.assert_u8(&[0])?;
        let (unk02, unk03) = (br.read_u8()?, br.read_u8()?);
        let data_offset = br.read_i32()?;
        let unk08 = br.read_u8()?;
        br.assert_u8(&[0])?;
        br.assert_u8(&[0])?;
        let unk0b = br.read_u8()?;
        br.assert_i32(&[0])?;
        Ok((Self { r#type, unk02, unk03, unk08, unk0b, data: Vec::new() }, data_offset))
    }

    fn write(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.write_bytes(&[self.r#type, 0, self.unk02, self.unk03]);
        bw.reserve_i32(format!("ConditionData{index}"))?;
        bw.write_bytes(&[self.unk08, 0, 0, self.unk0b]);
        bw.write_i32(0);
        Ok(())
    }
}
