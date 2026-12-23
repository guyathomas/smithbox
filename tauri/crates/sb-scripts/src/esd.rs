//! ESD: a state machine used for gameplay, menus and dialog throughout the series.

use crate::util::{count, has_magic, stored_count};
use indexmap::IndexMap;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Esd {
    /// Write in the 64-bit format if set, otherwise in the 32-bit one.
    pub long_format: bool,
    /// 1 for DS1/DSR, 2 for DS2/SotFS/BB, 3 for DS3.
    pub dark_souls_count: i32,
    /// Name and/or brief description of the file.
    pub name: Option<String>,
    /// Unknown; not bytecode, not floats, not text. Perhaps a hash of something, but if so it isn't checked.
    pub unk70: i32,
    pub unk74: i32,
    pub unk78: i32,
    pub unk7c: i32,
    /// The groups by ID, each with its states by ID. They are written in this order, not sorted.
    pub state_groups: IndexMap<i64, IndexMap<i64, State>>,
    /// Every condition of the file. States and conditions refer to them by their place here, as one condition can be
    /// used in several places. Only those a state leads to are written.
    pub conditions: Vec<Condition>,
    /// Alignment the file's end is padded to, or 0 for none. Vanilla files of every game end right after the data,
    /// except DS2/SotFS, which pad to 16.
    pub end_alignment: i32,
    /// The padding bytes as read. DS2 fills them with leftover memory, so they're written back when the data still
    /// needs the same amount of padding; otherwise zeroes are written.
    pub padding: Vec<u8>,
}

/// The place of a condition in `Esd::conditions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConditionId(pub usize);

/// A node in the state graph.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Possible transitions to other states.
    pub conditions: Vec<ConditionId>,
    /// Commands to be executed when the state is entered.
    pub entry_commands: Vec<CommandCall>,
    /// Commands to be executed when the state is exited.
    pub exit_commands: Vec<CommandCall>,
    /// Unknown. Speculation: commands to be executed constantly while in the state.
    pub while_commands: Vec<CommandCall>,
}

/// A transition between states when certain conditions are met.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    /// The state to enter if the condition passes, in the same group, or None if there are subconditions.
    pub target_state: Option<i64>,
    /// Commands to be executed if the condition passes.
    pub pass_commands: Vec<CommandCall>,
    /// If there are any and this condition passes, evaluation continues to them.
    pub subconditions: Vec<ConditionId>,
    /// Bytecode which determines whether the condition passes.
    pub evaluator: Vec<u8>,
}

/// A function to be called when certain conditions are met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandCall {
    /// Speculation: some kind of command bank a la emevd. 1, 5, 6 or 7.
    pub command_bank: i32,
    pub command_id: i32,
    /// Bytecode expressions to evaluate and pass as arguments to the command.
    pub arguments: Vec<Vec<u8>>,
}

impl Default for Esd {
    fn default() -> Self {
        Self::new(false, 1)
    }
}

impl Default for CommandCall {
    fn default() -> Self {
        Self::new(1, 0, Vec::new())
    }
}

impl CommandCall {
    pub fn new(command_bank: i32, command_id: i32, arguments: Vec<Vec<u8>>) -> Self {
        Self { command_bank, command_id, arguments }
    }
}

/// A state as read, with conditions that still are offsets.
struct RawState {
    id: i64,
    condition_offsets: Vec<i64>,
    state: State,
}

struct RawCondition {
    state_offset: i64,
    condition_offsets: Vec<i64>,
    condition: Condition,
}

/// The place of a group's states in the file.
struct RawGroup {
    id: i64,
    states_offset: i64,
    state_count: i64,
}

/// A condition to be written, with the group it was first reached from.
struct ListedCondition<'a> {
    group: i64,
    condition: &'a Condition,
}

impl Esd {
    pub fn new(long_format: bool, dark_souls_count: i32) -> Self {
        Self {
            long_format,
            dark_souls_count,
            name: None,
            unk70: 0,
            unk74: 0,
            unk78: 0,
            unk7c: 0,
            state_groups: IndexMap::new(),
            conditions: Vec::new(),
            end_alignment: 0,
            padding: Vec::new(),
        }
    }

    pub fn condition(&self, id: ConditionId) -> Option<&Condition> {
        self.conditions.get(id.0)
    }

    pub fn condition_mut(&mut self, id: ConditionId) -> Option<&mut Condition> {
        self.conditions.get_mut(id.0)
    }

    /// Adds a condition, for a state or another condition to refer to.
    pub fn add_condition(&mut self, condition: Condition) -> ConditionId {
        self.conditions.push(condition);
        ConditionId(self.conditions.len() - 1)
    }

    fn state_size(&self) -> i64 {
        if self.long_format {
            0x48
        } else {
            0x24
        }
    }

    fn require(&self, id: ConditionId) -> Result<&Condition> {
        self.condition(id).ok_or_else(|| Error::invalid_operation(format!("There is no condition {}.", id.0)))
    }

    /// Every state with the ID of its group, in the order they are written.
    fn states(&self) -> impl Iterator<Item = (i64, i64, &State)> {
        self.state_groups.iter().flat_map(|(&group, states)| states.iter().map(move |(&id, state)| (group, id, state)))
    }

    /// Every condition the states lead to, in FromSoftware's order: breadth first over the whole file. First every
    /// state's own conditions (group by group, state by state), then the subconditions of each listed condition in
    /// turn. A condition reached twice is listed once, under the group that reached it first. Also returns the place
    /// in the list by ID.
    fn listed_conditions<'a>(&'a self) -> Result<(Vec<ListedCondition<'a>>, HashMap<ConditionId, usize>)> {
        let mut listed = Vec::new();
        let mut places = HashMap::new();
        let mut list = |listed: &mut Vec<ListedCondition<'a>>, group: i64, ids: &[ConditionId]| -> Result<()> {
            for &id in ids {
                let condition = self.require(id)?;
                places.entry(id).or_insert_with(|| {
                    listed.push(ListedCondition { group, condition });
                    listed.len() - 1
                });
            }
            Ok(())
        };
        for (group, _, state) in self.states() {
            list(&mut listed, group, &state.conditions)?;
        }
        let mut i = 0;
        while i < listed.len() {
            let ListedCondition { group, condition } = listed[i];
            list(&mut listed, group, &condition.subconditions)?;
            i += 1;
        }
        Ok((listed, places))
    }
}

impl SoulsFile for Esd {
    fn matches(br: &mut Reader) -> Result<bool> {
        has_magic(br, &["fSSL", "fsSL"])
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;

        let long_format = br.assert_ascii(&["fSSL", "fsSL"])? == "fsSL";
        br.varint_long = long_format;
        let sized = |long: i32, short: i32| if long_format { long } else { short };

        br.assert_i32(&[1])?;
        let dark_souls_count = br.assert_i32(&[1, 2, 3])?;
        br.assert_i32(&[dark_souls_count])?;
        br.assert_i32(&[0x54])?;
        let data_size = br.read_i32()?;
        br.assert_i32(&[6])?;
        br.assert_i32(&[sized(0x48, 0x2C)])?;
        br.assert_i32(&[1])?;
        br.assert_i32(&[sized(0x20, 0x10)])?;
        let state_group_count = br.read_i32()?;
        br.assert_i32(&[sized(0x48, 0x24)])?;
        let state_count = br.read_i32()?;
        br.assert_i32(&[sized(0x38, 0x1C)])?;
        let condition_count = br.read_i32()?;
        br.assert_i32(&[sized(0x18, 0x10)])?;
        br.read_i32()?; // Command call count
        br.assert_i32(&[sized(0x10, 0x8)])?;
        br.read_i32()?; // Command arg count
        br.read_i32()?; // Condition offsets offset
        br.read_i32()?; // Condition offsets count
        br.read_i32()?; // Name block offset
        let name_length = br.read_i32()?;
        br.read_i32()?; // Unknown offset 1
        br.assert_i32(&[0])?;
        br.read_i32()?; // Unknown offset 2
        br.assert_i32(&[0])?;

        let data_start = br.position();
        br.assert_i32(&[1])?;
        let mut esd = Self::new(long_format, dark_souls_count);
        esd.unk70 = br.read_i32()?;
        esd.unk74 = br.read_i32()?;
        esd.unk78 = br.read_i32()?;
        esd.unk7c = br.read_i32()?;
        if long_format {
            br.assert_i32(&[0])?;
        }

        br.read_varint()?; // State groups offset
        br.assert_varint(&[state_group_count.into()])?;
        let name_offset = br.read_varint()?;
        br.assert_varint(&[name_length.into()])?;
        let unk_null = if dark_souls_count == 1 { 0 } else { -1 };
        br.assert_varint(&[unk_null])?;
        br.assert_varint(&[unk_null])?;

        if name_length > 0 {
            esd.name = Some(br.get_utf16(data_start.saturating_add(name_offset))?);
        }

        let state_size = esd.state_size();
        let mut groups: Vec<RawGroup> = Vec::new();
        for _ in 0..count(state_group_count)? {
            let group = RawGroup::read(br, data_start, state_size)?;
            if esd.state_groups.insert(group.id, IndexMap::new()).is_some() {
                return Err(Error::invalid_data("Duplicate state group ID."));
            }
            groups.push(group);
        }

        let mut states = HashMap::new();
        for _ in 0..count(state_count)? {
            states.insert(br.position() - data_start, RawState::read(br, data_start)?);
        }
        let mut raw_conditions = Vec::new();
        let mut condition_ids = HashMap::new();
        for i in 0..count(condition_count)? {
            condition_ids.insert(br.position() - data_start, ConditionId(i));
            raw_conditions.push(RawCondition::read(br, data_start)?);
        }

        let resolve = |offsets: &[i64]| -> Result<Vec<ConditionId>> {
            offsets
                .iter()
                .map(|offset| condition_ids.get(offset).copied())
                .collect::<Option<_>>()
                .ok_or_else(|| Error::invalid_data("Condition not found."))
        };
        for raw in states.values_mut() {
            raw.state.conditions = resolve(&raw.condition_offsets)?;
        }

        let mut resolved = vec![false; raw_conditions.len()];
        for group in &groups {
            let (states, state_ids) = group.take_states(state_size, &mut states)?;

            // A condition's target is found among the states of the group that leads to it
            let mut pending: Vec<ConditionId> = states.values().flat_map(|s| s.conditions.iter().copied()).collect();
            while let Some(id) = pending.pop() {
                if std::mem::replace(&mut resolved[id.0], true) {
                    continue;
                }
                let raw = &mut raw_conditions[id.0];
                raw.condition.target_state = match raw.state_offset {
                    -1 => None,
                    offset => Some(
                        *state_ids
                            .get(&offset)
                            .ok_or_else(|| Error::invalid_data("Condition target state not found."))?,
                    ),
                };
                raw.condition.subconditions = resolve(&raw.condition_offsets)?;
                pending.extend_from_slice(&raw.condition.subconditions);
            }
            esd.state_groups.insert(group.id, states);
        }
        if !states.is_empty() {
            return Err(Error::invalid_data("Orphaned states found."));
        }
        esd.conditions = raw_conditions.into_iter().map(|raw| raw.condition).collect();

        let data_end = data_start + i64::from(data_size);
        if data_end < br.length() {
            esd.padding = br.get_bytes(data_end, (br.length() - data_end) as usize)?.to_vec();
            esd.end_alignment = 0x10;
        }
        Ok(esd)
    }

    /// A group without states can't be read back: the count of all states would be one too high.
    fn validate(&self) -> Result<()> {
        match self.state_groups.iter().find(|(_, states)| states.is_empty()) {
            Some((id, _)) => Err(Error::invalid_operation(format!("State group {id} has no states."))),
            None => Ok(()),
        }
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.varint_long = self.long_format;
        let sized = |long: i32, short: i32| if self.long_format { long } else { short };
        let state_size = self.state_size();
        let name_length = stored_count(self.name.as_ref().map_or(0, |name| name.encode_utf16().count() + 1))?;
        let group_count = stored_count(self.state_groups.len())?;

        bw.write_ascii(if self.long_format { "fsSL" } else { "fSSL" }, false);
        bw.write_i32(1);
        bw.write_i32(self.dark_souls_count);
        bw.write_i32(self.dark_souls_count);
        bw.write_i32(0x54);
        bw.reserve_i32("DataSize")?;
        bw.write_i32(6);
        bw.write_i32(sized(0x48, 0x2C));
        bw.write_i32(1);
        bw.write_i32(sized(0x20, 0x10));
        bw.write_i32(group_count);
        bw.write_i32(state_size as i32);
        // Every group with more than one state has a dummy state after them
        bw.write_i32(stored_count(self.state_groups.values().map(|g| g.len() + usize::from(g.len() != 1)).sum())?);
        bw.write_i32(sized(0x38, 0x1C));
        bw.reserve_i32("ConditionCount")?;
        bw.write_i32(sized(0x18, 0x10));
        bw.reserve_i32("CommandCallCount")?;
        bw.write_i32(sized(0x10, 0x8));
        bw.reserve_i32("CommandArgCount")?;
        bw.reserve_i32("ConditionOffsetsOffset")?;
        bw.reserve_i32("ConditionOffsetsCount")?;
        bw.reserve_i32("NameBlockOffset")?;
        bw.write_i32(name_length);
        bw.reserve_i32("UnkOffset1")?;
        bw.write_i32(0);
        bw.reserve_i32("UnkOffset2")?;
        bw.write_i32(0);

        let data_start = bw.position();
        bw.write_i32(1);
        bw.write_i32(self.unk70);
        bw.write_i32(self.unk74);
        bw.write_i32(self.unk78);
        bw.write_i32(self.unk7c);
        if self.long_format {
            bw.write_i32(0);
        }

        bw.reserve_varint("StateGroupsOffset")?;
        bw.write_varint(group_count.into());
        bw.reserve_varint("NameOffset")?;
        bw.write_varint(name_length.into());
        let unk_null = if self.dark_souls_count == 1 { 0 } else { -1 };
        bw.write_varint(unk_null);
        bw.write_varint(unk_null);

        if self.state_groups.is_empty() {
            bw.fill_varint("StateGroupsOffset", -1)?;
        } else {
            bw.fill_varint("StateGroupsOffset", bw.position() - data_start)?;
            for (group, states) in &self.state_groups {
                bw.write_varint(*group);
                bw.reserve_varint(format!("StateGroup{group}:StatesOffset1"))?;
                bw.write_varint(stored_count(states.len())?.into());
                bw.reserve_varint(format!("StateGroup{group}:StatesOffset2"))?;
            }
        }

        let mut state_offsets: HashMap<(i64, i64), i64> = HashMap::new();
        let mut dummy_states = Vec::new();
        for (&group, states) in &self.state_groups {
            let first_state_offset = bw.position();
            bw.fill_varint(format!("StateGroup{group}:StatesOffset1"), first_state_offset - data_start)?;
            bw.fill_varint(format!("StateGroup{group}:StatesOffset2"), first_state_offset - data_start)?;
            for (&id, state) in states {
                state_offsets.insert((group, id), bw.position() - data_start);
                state.write_header(bw, group, id)?;
            }
            if states.len() > 1 {
                dummy_states.push((first_state_offset, bw.position()));
                bw.set_position(bw.position() + state_size)?;
            }
        }

        let (conditions, places) = self.listed_conditions()?;
        bw.fill_i32("ConditionCount", stored_count(conditions.len())?)?;

        let mut condition_offsets = Vec::with_capacity(conditions.len());
        for (i, ListedCondition { group, condition }) in conditions.iter().enumerate() {
            condition_offsets.push(bw.position() - data_start);
            let target_offset = match condition.target_state {
                Some(id) => *state_offsets.get(&(*group, id)).ok_or_else(|| {
                    Error::invalid_operation(format!("A condition leads to state {id}, which isn't in group {group}."))
                })?,
                None => -1,
            };
            condition.write_header(bw, i, target_offset)?;
        }
        let write_offsets = |bw: &mut Writer, ids: &[ConditionId]| {
            for id in ids {
                bw.write_varint(condition_offsets[places[id]]);
            }
        };

        // FromSoftware's layout: every group's state commands, then every condition's pass commands
        let mut commands = Vec::new();
        for (group, id, state) in self.states() {
            for (name, calls) in [
                ("EntryCommandsOffset", &state.entry_commands),
                ("ExitCommandsOffset", &state.exit_commands),
                ("WhileCommandsOffset", &state.while_commands),
            ] {
                write_command_calls(bw, format!("State{group}-{id}:{name}"), data_start, calls, &mut commands)?;
            }
        }
        for (i, listed) in conditions.iter().enumerate() {
            let name = format!("Condition{i}:PassCommandsOffset");
            write_command_calls(bw, name, data_start, &listed.condition.pass_commands, &mut commands)?;
        }
        bw.fill_i32("CommandCallCount", stored_count(commands.len())?)?;
        bw.fill_i32("CommandArgCount", stored_count(commands.iter().map(|c| c.arguments.len()).sum())?)?;

        for (i, command) in commands.iter().enumerate() {
            command.write_args(bw, i, data_start)?;
        }

        // FromSoftware's layout: every group's state condition lists, each group's followed by its dummy state's list
        // (a copy of the first state's, which no header points at); then every condition's subcondition list
        bw.fill_i32("ConditionOffsetsOffset", (bw.position() - data_start) as i32)?;
        let condition_offsets_start = bw.position();
        for (group, states) in &self.state_groups {
            for (id, state) in states {
                // FromSoftware writes -1 for a state without conditions
                let offset = if state.conditions.is_empty() { -1 } else { bw.position() - data_start };
                bw.fill_varint(format!("State{group}-{id}:ConditionsOffset"), offset)?;
                write_offsets(bw, &state.conditions);
            }
            if states.len() > 1 {
                write_offsets(bw, &states[0].conditions);
            }
        }
        for (i, listed) in conditions.iter().enumerate() {
            let subconditions = &listed.condition.subconditions;
            let offset = if subconditions.is_empty() { -1 } else { bw.position() - data_start };
            bw.fill_varint(format!("Condition{i}:ConditionsOffset"), offset)?;
            write_offsets(bw, subconditions);
        }
        let condition_offsets_count = (bw.position() - condition_offsets_start) / bw.varint_size();
        bw.fill_i32("ConditionOffsetsCount", condition_offsets_count as i32)?;

        self.write_bytecode(bw, data_start, &conditions, &places, &commands)?;

        bw.fill_i32("NameBlockOffset", (bw.position() - data_start) as i32)?;
        match &self.name {
            None => bw.fill_varint("NameOffset", -1)?,
            Some(name) => {
                bw.pad(2)?;
                bw.fill_varint("NameOffset", bw.position() - data_start)?;
                bw.write_utf16(name, true);
            }
        }
        for name in ["UnkOffset1", "UnkOffset2", "DataSize"] {
            bw.fill_i32(name, (bw.position() - data_start) as i32)?;
        }

        if self.end_alignment > 0 {
            let alignment = i64::from(self.end_alignment);
            let pad_length = (alignment - bw.position() % alignment) % alignment;
            if self.padding.len() as i64 == pad_length {
                bw.write_bytes(&self.padding);
            } else {
                bw.write_pattern(pad_length as usize, 0);
            }
        }

        for (first, dummy) in dummy_states {
            let state = bw.data()[first as usize..(first + state_size) as usize].to_vec();
            bw.set_position(dummy)?;
            bw.write_bytes(&state);
        }
        Ok(())
    }
}

impl Esd {
    /// FromSoftware's bytecode order. Visit the file's root, then every state (group by group), then every condition
    /// (in list order). For each node, write the evaluators of its children's children (a node's children: the root's
    /// are the states, a state's are its conditions, a condition's are its subconditions), skipping any already
    /// written, then the args of the node's own commands (a state's entry, exit and while commands; a condition's pass
    /// commands). So: every state's own conditions first, then per state its conditions' subconditions and its
    /// commands, then per condition the next level down and its pass commands.
    fn write_bytecode(
        &self,
        bw: &mut Writer,
        data_start: i64,
        conditions: &[ListedCondition],
        places: &HashMap<ConditionId, usize>,
        commands: &[&CommandCall],
    ) -> Result<()> {
        let mut written = vec![false; conditions.len()];
        let mut write_evaluators = |bw: &mut Writer, ids: &[ConditionId]| -> Result<()> {
            for id in ids {
                let i = places[id];
                if !std::mem::replace(&mut written[i], true) {
                    bw.fill_varint(format!("Condition{i}:EvaluatorOffset"), bw.position() - data_start)?;
                    bw.write_bytes(&conditions[i].condition.evaluator);
                }
            }
            Ok(())
        };
        let mut next_command = 0;
        let mut write_commands = |bw: &mut Writer, count: usize| -> Result<()> {
            for (i, command) in commands.iter().enumerate().skip(next_command).take(count) {
                command.write_bytecode(bw, i, data_start)?;
            }
            next_command += count;
            Ok(())
        };

        for (_, _, state) in self.states() {
            write_evaluators(bw, &state.conditions)?;
        }
        for (_, _, state) in self.states() {
            for id in &state.conditions {
                write_evaluators(bw, &conditions[places[id]].condition.subconditions)?;
            }
            write_commands(bw, state.entry_commands.len() + state.exit_commands.len() + state.while_commands.len())?;
        }
        for listed in conditions {
            for id in &listed.condition.subconditions {
                write_evaluators(bw, &conditions[places[id]].condition.subconditions)?;
            }
            write_commands(bw, listed.condition.pass_commands.len())?;
        }
        Ok(())
    }
}

impl RawGroup {
    fn read(br: &mut Reader, data_start: i64, state_size: i64) -> Result<Self> {
        let id = br.read_varint()?;
        let states_offset = br.read_varint()?;
        let state_count = br.read_varint()?;
        br.assert_varint(&[states_offset])?;
        if states_offset < 0 || state_count < 0 || state_count > br.length() / state_size {
            return Err(Error::invalid_data(format!("State group {id} doesn't fit in the file.")));
        }

        // Every state group with more than one state has a dummy state after the end that's identical to the first
        // state, for some reason
        if state_count > 1 {
            let start = data_start.saturating_add(states_offset);
            let first_state = br.get_bytes(start, state_size as usize)?;
            br.at(start.saturating_add(state_size * state_count), |br| {
                first_state.iter().try_for_each(|&b| br.assert_u8(&[b]).map(drop))
            })?;
        }
        Ok(Self { id, states_offset, state_count })
    }

    /// Moves the group's states out of the file's, and returns the ID of each by its offset as well.
    fn take_states(
        &self,
        state_size: i64,
        states: &mut HashMap<i64, RawState>,
    ) -> Result<(IndexMap<i64, State>, HashMap<i64, i64>)> {
        let offset = |i: i64| self.states_offset.saturating_add(i * state_size);
        if self.state_count > 1 && states.remove(&offset(self.state_count)).is_none() {
            return Err(Error::invalid_data("Weird state not found."));
        }

        let mut group = IndexMap::new();
        let mut state_ids = HashMap::new();
        for offset in (0..self.state_count).map(offset) {
            let raw = states.remove(&offset).ok_or_else(|| Error::invalid_data("State not found."))?;
            state_ids.insert(offset, raw.id);
            if group.insert(raw.id, raw.state).is_some() {
                return Err(Error::invalid_data("Duplicate state ID."));
            }
        }
        Ok((group, state_ids))
    }
}

impl RawState {
    fn read(br: &mut Reader, data_start: i64) -> Result<Self> {
        let id = br.read_varint()?;
        let condition_offsets_offset = br.read_varint()?;
        let condition_offset_count = count(br.read_varint()?)?;
        let entry_commands_offset = br.read_varint()?;
        let entry_command_count = count(br.read_varint()?)?;
        let exit_commands_offset = br.read_varint()?;
        let exit_command_count = count(br.read_varint()?)?;
        let while_commands_offset = br.read_varint()?;
        let while_command_count = count(br.read_varint()?)?;

        let state = State {
            conditions: Vec::new(),
            entry_commands: read_command_calls(br, data_start, entry_commands_offset, entry_command_count)?,
            exit_commands: read_command_calls(br, data_start, exit_commands_offset, exit_command_count)?,
            while_commands: read_command_calls(br, data_start, while_commands_offset, while_command_count)?,
        };
        let condition_offsets =
            br.get_varints(data_start.saturating_add(condition_offsets_offset), condition_offset_count)?;
        Ok(Self { id, condition_offsets, state })
    }
}

impl RawCondition {
    fn read(br: &mut Reader, data_start: i64) -> Result<Self> {
        let state_offset = br.read_varint()?;
        let pass_commands_offset = br.read_varint()?;
        let pass_command_count = count(br.read_varint()?)?;
        let condition_offsets_offset = br.read_varint()?;
        let condition_offset_count = count(br.read_varint()?)?;
        let evaluator_offset = br.read_varint()?;
        let evaluator_length = count(br.read_varint()?)?;

        let condition = Condition {
            target_state: None,
            pass_commands: read_command_calls(br, data_start, pass_commands_offset, pass_command_count)?,
            subconditions: Vec::new(),
            evaluator: br.get_bytes(data_start.saturating_add(evaluator_offset), evaluator_length)?.to_vec(),
        };
        let condition_offsets =
            br.get_varints(data_start.saturating_add(condition_offsets_offset), condition_offset_count)?;
        Ok(Self { state_offset, condition_offsets, condition })
    }
}

impl State {
    fn write_header(&self, bw: &mut Writer, group: i64, id: i64) -> Result<()> {
        bw.write_varint(id);
        bw.reserve_varint(format!("State{group}-{id}:ConditionsOffset"))?;
        bw.write_varint(stored_count(self.conditions.len())?.into());
        bw.reserve_varint(format!("State{group}-{id}:EntryCommandsOffset"))?;
        bw.write_varint(stored_count(self.entry_commands.len())?.into());
        bw.reserve_varint(format!("State{group}-{id}:ExitCommandsOffset"))?;
        bw.write_varint(stored_count(self.exit_commands.len())?.into());
        bw.reserve_varint(format!("State{group}-{id}:WhileCommandsOffset"))?;
        bw.write_varint(stored_count(self.while_commands.len())?.into());
        Ok(())
    }
}

impl Condition {
    pub fn new(target_state: i64, evaluator: Vec<u8>) -> Self {
        Self { target_state: Some(target_state), evaluator, ..Self::default() }
    }

    fn write_header(&self, bw: &mut Writer, index: usize, target_offset: i64) -> Result<()> {
        bw.write_varint(target_offset);
        bw.reserve_varint(format!("Condition{index}:PassCommandsOffset"))?;
        bw.write_varint(stored_count(self.pass_commands.len())?.into());
        bw.reserve_varint(format!("Condition{index}:ConditionsOffset"))?;
        bw.write_varint(stored_count(self.subconditions.len())?.into());
        bw.reserve_varint(format!("Condition{index}:EvaluatorOffset"))?;
        bw.write_varint(stored_count(self.evaluator.len())?.into());
        Ok(())
    }
}

fn read_command_calls(br: &mut Reader, data_start: i64, offset: i64, count: usize) -> Result<Vec<CommandCall>> {
    br.at(data_start.saturating_add(offset), |br| (0..count).map(|_| CommandCall::read(br, data_start)).collect())
}

/// Writes the headers of some commands, adding the commands to those whose arguments are written later.
fn write_command_calls<'a>(
    bw: &mut Writer,
    offset_name: String,
    data_start: i64,
    calls: &'a [CommandCall],
    commands: &mut Vec<&'a CommandCall>,
) -> Result<()> {
    bw.fill_varint(offset_name, if calls.is_empty() { -1 } else { bw.position() - data_start })?;
    for call in calls {
        call.write_header(bw, commands.len())?;
        commands.push(call);
    }
    Ok(())
}

impl CommandCall {
    fn read(br: &mut Reader, data_start: i64) -> Result<Self> {
        let command_bank = br.assert_i32(&[1, 5, 6, 7])?;
        let command_id = br.read_i32()?;
        let args_offset = br.read_varint()?;
        let args_count = count(br.read_varint()?)?;

        let arguments = br.at(data_start.saturating_add(args_offset), |br| {
            let mut arguments = Vec::new();
            for _ in 0..args_count {
                let offset = br.read_varint()?;
                let size = count(br.read_varint()?)?;
                arguments.push(br.get_bytes(data_start.saturating_add(offset), size)?.to_vec());
            }
            Ok(arguments)
        })?;
        Ok(Self { command_bank, command_id, arguments })
    }

    fn write_header(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.write_i32(self.command_bank);
        bw.write_i32(self.command_id);
        bw.reserve_varint(format!("Command{index}:ArgsOffset"))?;
        bw.write_varint(stored_count(self.arguments.len())?.into());
        Ok(())
    }

    fn write_args(&self, bw: &mut Writer, index: usize, data_start: i64) -> Result<()> {
        // FromSoftware writes -1 for a command without arguments
        let offset = if self.arguments.is_empty() { -1 } else { bw.position() - data_start };
        bw.fill_varint(format!("Command{index}:ArgsOffset"), offset)?;
        for (i, argument) in self.arguments.iter().enumerate() {
            bw.reserve_varint(format!("Command{index}-{i}:BytecodeOffset"))?;
            bw.write_varint(stored_count(argument.len())?.into());
        }
        Ok(())
    }

    fn write_bytecode(&self, bw: &mut Writer, index: usize, data_start: i64) -> Result<()> {
        for (i, argument) in self.arguments.iter().enumerate() {
            bw.fill_varint(format!("Command{index}-{i}:BytecodeOffset"), bw.position() - data_start)?;
            bw.write_bytes(argument);
        }
        Ok(())
    }
}
