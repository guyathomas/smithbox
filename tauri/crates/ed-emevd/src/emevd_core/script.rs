//! An event worked out for reading (`Framework/EmevdScript.cs`): every instruction decoded with the layouts, what it does to the
//! flow, the skips and gotos with their brackets, and the event's parameter slots. [`structure`](super::structure) builds the
//! nested view on top.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use indexmap::IndexSet;
use sb_scripts::emevd::{
    decode, ArgRole, ArgType, ArgValue, DecodedArg, EmevdCatalog, Event, InstrDef, Instruction, Parameter,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::control_flow::{has_flow, Flow};

/// What it takes to read the arguments of a file's instructions.
#[derive(Debug, Clone, Copy)]
pub struct Layouts<'a> {
    pub catalog: &'a EmevdCatalog,
    /// The byte order of the file.
    pub big_endian: bool,
}

impl<'a> Layouts<'a> {
    pub fn new(catalog: &'a EmevdCatalog, big_endian: bool) -> Self {
        Self { catalog, big_endian }
    }

    pub fn flow(self, bank: i32, id: i32) -> Flow {
        Flow::of(self.catalog.game.as_deref(), bank, id)
    }

    /// The bytes of an argument.
    pub fn encode(self, value: ArgValue) -> Vec<u8> {
        // One value alone would be padded to 4 bytes
        let bytes: [u8; 4] = match value {
            ArgValue::U8(v) => return vec![v],
            ArgValue::S8(v) => return v.to_le_bytes().to_vec(),
            ArgValue::U16(v) => return if self.big_endian { v.to_be_bytes() } else { v.to_le_bytes() }.to_vec(),
            ArgValue::S16(v) => return if self.big_endian { v.to_be_bytes() } else { v.to_le_bytes() }.to_vec(),
            ArgValue::U32(v) => v.to_le_bytes(),
            ArgValue::S32(v) => v.to_le_bytes(),
            ArgValue::F32(v) => v.to_le_bytes(),
        };
        let mut bytes = bytes.to_vec();
        if self.big_endian {
            bytes.reverse();
        }
        bytes
    }
}

/// How an instruction is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdBlockKind")]
pub enum BlockKind {
    /// Bank below 1000: writes a result into a condition group.
    Condition,
    /// Wait For …: blocks until a condition holds.
    Wait,
    /// Skip If … and Skip Unconditionally: skips the next lines.
    Skip,
    /// End If … and End Unconditionally: ends or restarts the event.
    End,
    /// Goto If …: jumps forward to a label.
    Goto,
    /// 1014[n]: label n.
    Label,
    /// Other instructions of the banks 1000 to 1999.
    ControlFlow,
    /// Initialize Event and Initialize Common Event.
    Call,
    /// Banks from 2000 on.
    Command,
    /// There is no layout, or the bytes fit none of its forms.
    Unknown,
}

/// A skip or goto, drawn as a bracket in the margin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdSpan")]
pub struct Span {
    pub from: usize,
    /// The last line skipped, or the line of the label that a goto lands on.
    pub to: usize,
    pub lane: usize,
    pub is_goto: bool,
    /// It runs past the end of the event, or there is no such label after the goto.
    pub broken: bool,
}

/// Some of the bytes that an event is started with: `X0_4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Slot {
    pub source: i64,
    pub size: i32,
}

impl std::fmt::Display for Slot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "X{}_{}", self.source, self.size)
    }
}

/// An instruction worked out.
#[derive(Debug, Clone)]
pub struct Line<'a> {
    pub index: usize,
    pub instruction: &'a Instruction,
    pub def: Option<&'a InstrDef>,
    /// `None` when there is no layout, or the bytes fit none of its forms.
    pub args: Option<Vec<DecodedArg<'a>>>,
    pub kind: BlockKind,
    /// It ends the event without a condition, so that nothing after it runs.
    pub is_cap: bool,
    /// The event's parameters that are written over the arguments. One for each target byte: the last of them.
    pub params: Vec<&'a Parameter>,
    /// The offset of the skip count, label or called event ID.
    pub flow_offset: Option<usize>,
    pub skip_count: Option<usize>,
    pub goto_label: Option<i32>,
    pub label: Option<i32>,
    /// The event that an Initialize Event starts. When a parameter supplies it, what the file holds in its place.
    pub call_target: Option<i64>,
    pub call_target_is_param: bool,
}

/// An event with its lines. The number of a line is its index in the event's instructions.
#[derive(Debug, Clone)]
pub struct Script<'a> {
    pub layouts: Layouts<'a>,
    pub event: &'a Event,
    pub lines: Vec<Line<'a>>,
    pub spans: Vec<Span>,
    /// How many brackets are beside each other.
    pub lane_count: usize,
    /// By their first byte.
    pub slots: Vec<Slot>,
    /// Parameters that point at no instruction, or at no whole argument.
    pub bad_params: usize,
    pub undecoded_lines: usize,
}

/// An integer as it is, and the bits of a float (`EmevdArg.Int`).
pub fn int_of(value: ArgValue) -> i64 {
    match value {
        ArgValue::F32(value) => i64::from(value.to_bits() as i32),
        value => value.as_int().unwrap_or_default(),
    }
}

/// The value of an ID or flag, where all bits set are -1 for "none", whether the layout calls it signed or not
/// (`EmevdRoleLinks.ValueOf`).
pub fn id_of(value: ArgValue) -> i64 {
    match value {
        ArgValue::U32(u32::MAX) => -1,
        value => int_of(value),
    }
}

pub fn arg_name(arg: &DecodedArg) -> String {
    match arg.repeat {
        0 => arg.def.display_name(),
        repeat => format!("{} {}", arg.def.display_name(), repeat + 1),
    }
}

/// `2003[66]`
pub fn key_of(bank: i32, id: i32) -> String {
    // Two digits without the sign, as `D2` in C#
    let sign = if id < 0 { "-" } else { "" };
    format!("{bank}[{sign}{:02}]", id.unsigned_abs())
}

impl<'a> Line<'a> {
    /// With the layout's name, or the [`key`](Self::key) when there is none.
    pub fn name(&self) -> String {
        self.def.map_or_else(|| self.key(), |def| def.display_name().to_owned())
    }

    /// `2003[66]`
    pub fn key(&self) -> String {
        key_of(self.instruction.bank, self.instruction.id)
    }

    pub fn fits(&self) -> bool {
        self.args.is_some()
    }

    pub fn args(&self) -> &[DecodedArg<'a>] {
        self.args.as_deref().unwrap_or_default()
    }

    pub fn arg_at(&self, offset: i64) -> Option<&DecodedArg<'a>> {
        self.args().iter().find(|arg| arg.offset as i64 == offset)
    }

    /// The parameter that writes the argument at an offset.
    pub fn param(&self, offset: usize) -> Option<&'a Parameter> {
        self.params.iter().find(|param| param.target_start_byte == offset as i64).copied()
    }

    /// The skip count, label or called event ID comes from a parameter.
    pub fn flow_is_param(&self) -> bool {
        self.flow_offset.is_some_and(|offset| self.param(offset).is_some())
    }

    /// The event that this line starts, when the file says which.
    pub fn starts(&self) -> Option<i64> {
        self.call_target.filter(|id| *id >= 0 && !self.call_target_is_param)
    }

    /// The param that an argument is a row of, picked by another argument when it has a selector. `None` when a parameter of the event
    /// writes that one, as only the event's caller knows it then (`EmevdRoleLinks.ParamOf`).
    pub fn param_name(&self, arg: &DecodedArg<'a>) -> Option<&'a str> {
        let selector = arg.def.role_selector.and_then(|selector| usize::try_from(selector).ok());
        if selector.is_some_and(|selector| self.param(selector).is_some()) {
            return None;
        }
        self.param_name_in_file(arg)
    }

    /// The same by what the file has, whatever the caller writes there (`EmevdMassEdit.ParamOf`).
    pub fn param_name_in_file(&self, arg: &DecodedArg<'a>) -> Option<&'a str> {
        if arg.def.role != ArgRole::Param {
            return None;
        }
        match arg.def.role_selector {
            None => arg.def.param_for(0),
            Some(selector) => arg.def.param_for(int_of(self.arg_at(selector.into())?.value)),
        }
    }

    pub(super) fn new(layouts: Layouts<'a>, index: usize, instruction: &'a Instruction) -> Self {
        let def = layouts.catalog.find(instruction.bank, instruction.id);
        let args = def.and_then(|def| decode(def, &instruction.arg_data, layouts.big_endian).ok());
        let flow = layouts.flow(instruction.bank, instruction.id);
        let mut line = Self {
            index,
            instruction,
            def,
            args,
            kind: BlockKind::Unknown,
            is_cap: false,
            params: Vec::new(),
            flow_offset: flow.offset(),
            skip_count: None,
            goto_label: None,
            label: None,
            call_target: None,
            call_target_is_param: false,
        };
        line.kind = line.kind_of(flow, has_flow(layouts.catalog.game.as_deref()));
        line.is_cap = line.kind == BlockKind::End && flow == Flow::EndAlways;
        let value = flow.offset().and_then(|offset| line.arg_at(offset as i64)).map(|arg| int_of(arg.value));
        match line.kind {
            BlockKind::Skip => line.skip_count = value.and_then(|count| usize::try_from(count).ok()),
            BlockKind::Goto => line.goto_label = value.and_then(|id| i32::try_from(id).ok()).filter(|id| *id >= 0),
            BlockKind::Call => line.call_target = value,
            BlockKind::Label => line.label = Some(instruction.id).filter(|id| *id >= 0),
            _ => {}
        }
        line
    }

    /// By bank and ID, never by name: the same name can be another instruction in another game.
    fn kind_of(&self, flow: Flow, has_flow: bool) -> BlockKind {
        let bank = self.instruction.bank;
        if !self.fits() {
            return BlockKind::Unknown;
        }
        // Without its argument in the layout an instruction is what its bank says
        let has_arg = flow.offset().is_some_and(|offset| self.arg_at(offset as i64).is_some());
        match flow {
            Flow::Call(_) if !has_flow && has_arg => BlockKind::Call,
            _ if !has_flow => BlockKind::Command,
            _ if bank < 1000 => BlockKind::Condition,
            _ if bank == 1014 => BlockKind::Label,
            Flow::Skip(_) if has_arg => BlockKind::Skip,
            Flow::Goto(_) if has_arg => BlockKind::Goto,
            Flow::Call(_) if has_arg => BlockKind::Call,
            Flow::End | Flow::EndAlways => BlockKind::End,
            Flow::Wait => BlockKind::Wait,
            _ if bank < 2000 => BlockKind::ControlFlow,
            _ => BlockKind::Command,
        }
    }
}

impl<'a> Script<'a> {
    pub fn new(layouts: Layouts<'a>, event: &'a Event) -> Self {
        let lines: Vec<_> = event.instructions.iter().enumerate().map(|(i, one)| Line::new(layouts, i, one)).collect();
        let undecoded_lines = lines.iter().filter(|line| !line.fits()).count();
        let mut script = Self {
            layouts,
            event,
            lines,
            spans: Vec::new(),
            lane_count: 0,
            slots: Vec::new(),
            bad_params: 0,
            undecoded_lines,
        };
        for param in &event.parameters {
            script.add_param(param);
        }
        script.slots = slots(event);
        script.spans = script.find_spans();
        script.lane_count = assign_lanes(&mut script.spans);
        script
    }

    /// The line that a parameter points at.
    pub fn line_of(&self, param: &Parameter) -> Option<&Line<'a>> {
        self.lines.get(usize::try_from(param.instruction_index).ok()?)
    }

    /// The first byte after all slots, for a new one of a size (`EmevdArgEditor.NextSlot`).
    pub fn next_slot(&self, size: i32) -> Slot {
        let end = self.slots.iter().map(|slot| slot.source.saturating_add(slot.size.into())).max().unwrap_or_default();
        let step = i64::from(size.max(1));
        Slot { source: end.saturating_add(step - 1) / step * step, size }
    }

    /// The line that a goto lands on: the first with its label after it.
    pub fn landing(&self, goto: &Line) -> Option<usize> {
        let label = goto.goto_label?;
        self.lines.iter().skip(goto.index + 1).find(|line| line.label == Some(label)).map(|line| line.index)
    }

    fn add_param(&mut self, param: &'a Parameter) {
        let line = usize::try_from(param.instruction_index).ok().and_then(|index| self.lines.get_mut(index));
        let Some(line) = line else {
            self.bad_params += 1;
            return;
        };
        let target = param.target_start_byte;
        match line.params.iter_mut().find(|other| other.target_start_byte == target) {
            Some(other) => *other = param,
            None => line.params.push(param),
        }
        if line.fits() && line.arg_at(target).is_none() {
            self.bad_params += 1;
        }
        if line.kind == BlockKind::Call && line.flow_offset.is_some_and(|offset| offset as i64 == target) {
            line.call_target_is_param = true;
        }
    }

    /// Skips cover the next lines, gotos run to the first label of theirs after them.
    fn find_spans(&self) -> Vec<Span> {
        let end = self.lines.len();
        // From the last line on, to have the nearest label after each
        let mut labels: HashMap<i32, usize> = HashMap::new();
        let span = |line: &Line<'a>| match line.kind {
            BlockKind::Skip if !line.flow_is_param() => {
                let to = line.index.saturating_add(line.skip_count.filter(|count| *count > 0)?);
                Some(Span { from: line.index, to: to.min(end - 1), lane: 0, is_goto: false, broken: to >= end })
            }
            BlockKind::Goto => {
                let label = labels.get(&line.goto_label?).copied();
                let to = label.unwrap_or(end - 1);
                Some(Span { from: line.index, to, lane: 0, is_goto: true, broken: label.is_none() })
            }
            BlockKind::Label => {
                labels.insert(line.label?, line.index);
                None
            }
            _ => None,
        };
        let mut spans: Vec<_> = self.lines.iter().rev().filter_map(span).collect();
        spans.reverse();
        spans
    }
}

/// An event's slots, by their first byte.
pub fn slots(event: &Event) -> Vec<Slot> {
    let slot = |param: &Parameter| Slot { source: param.source_start_byte, size: param.byte_count };
    let mut slots: IndexSet<Slot> = event.parameters.iter().map(slot).collect();
    slots.sort_by(|a, b| a.source.cmp(&b.source));
    slots.into_iter().collect()
}

/// Gives each bracket the lowest lane that is free over its lines, the longest first. The answer is how many lanes there are.
pub fn assign_lanes(spans: &mut [Span]) -> usize {
    const BLOCK: usize = 64;
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&index| (Reverse(spans[index].to as i64 - spans[index].from as i64), spans[index].from));
    // The brackets of each lane, which don't overlap: the last line of each by its first one
    let mut lanes: Vec<BTreeMap<usize, usize>> = Vec::new();
    // For each block of lanes the lines that the first bracket of every lane covers. What overlaps them fits in none of the lanes,
    // so that many brackets in each other don't have to be compared one by one
    let mut covered: Vec<(usize, usize)> = Vec::new();
    for index in order {
        let (from, to) = (spans[index].from, spans[index].to);
        let is_free = |lane: &BTreeMap<usize, usize>| lane.range(..=to).next_back().is_none_or(|(_, end)| *end < from);
        let is_open = |(first, last): (usize, usize)| first > last || last < from || to < first;
        let blocks = lanes.chunks(BLOCK).zip(&covered).enumerate().filter(|(_, (_, covered))| is_open(**covered));
        let lane = blocks.filter_map(|(at, (lanes, _))| Some(at * BLOCK + lanes.iter().position(is_free)?)).next();
        let lane = lane.unwrap_or_else(|| {
            lanes.push(BTreeMap::new());
            match covered.get_mut((lanes.len() - 1) / BLOCK) {
                Some((first, last)) => (*first, *last) = ((*first).max(from), (*last).min(to)),
                None => covered.push((from, to)),
            }
            lanes.len() - 1
        });
        lanes[lane].insert(from, to);
        spans[index].lane = lane;
    }
    lanes.len()
}

/// The least and the most that an argument can hold. For a float, as C# has it, those of the 32 bits that it is.
pub fn range_of(of: ArgType) -> (i64, i64) {
    match of {
        ArgType::U8 => (u8::MIN.into(), u8::MAX.into()),
        ArgType::S8 => (i8::MIN.into(), i8::MAX.into()),
        ArgType::U16 => (u16::MIN.into(), u16::MAX.into()),
        ArgType::S16 => (i16::MIN.into(), i16::MAX.into()),
        ArgType::U32 => (u32::MIN.into(), u32::MAX.into()),
        ArgType::S32 | ArgType::F32 => (i32::MIN.into(), i32::MAX.into()),
    }
}
