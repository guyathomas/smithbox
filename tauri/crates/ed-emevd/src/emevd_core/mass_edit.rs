//! Finds integer arguments by their value, and plans what to put there (`Framework/EmevdMassEdit.cs`).

use sb_scripts::emevd::{ArgRole, ArgType, ArgValue, DecodedArg, Event};

use super::event_ops::InstructionFilter;
use super::script::{arg_name, int_of, BlockKind, Layouts, Line, Script};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MassChange {
    Set(i64),
    Add(i64),
}

/// The arguments with a value from `from` to `to`, and what happens to them. A u32 also counts as the negative number with the same
/// bits: -1 finds 4294967295.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MassQuery {
    pub from: i64,
    pub to: i64,
    /// Only what refers to flags, entities, and so on.
    pub role: Option<ArgRole>,
    /// Only rows of this param.
    pub param: Option<String>,
    /// The key of an instruction, or a part of its name.
    pub instruction: Option<String>,
    /// Also the events that an Initialize Event starts.
    pub call_targets: bool,
    pub change: MassChange,
}

/// A change of one argument.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedChange {
    pub line: usize,
    pub offset: usize,
    pub arg_type: ArgType,
    pub old: i64,
    pub new: i64,
    /// To see later that the argument has changed since.
    pub old_bytes: Vec<u8>,
    /// `None` when the type can't hold the value.
    pub new_bytes: Option<Vec<u8>>,
    /// `Set Event Flag: Event Flag ID`
    pub what: String,
}

/// Plans the changes of an event. Left out are skip counts and labels, which belong to the blocks, arguments that a parameter
/// writes, as they hold placeholders, floats, lines without a layout, and what already is as it should be.
pub fn plan(layouts: Layouts, event: &Event, query: &MassQuery) -> Vec<PlannedChange> {
    let filter = InstructionFilter::new(query.instruction.as_deref());
    let param = query.param.as_deref().map(str::trim).filter(|param| !param.is_empty());
    let is_wanted = |line: &Line, arg: &DecodedArg| {
        let is_flow = line.flow_offset == Some(arg.offset);
        let is_free = match line.kind {
            BlockKind::Skip | BlockKind::Goto => !is_flow,
            BlockKind::Call => !is_flow || query.call_targets,
            _ => true,
        };
        is_free
            && arg.def.arg_type != ArgType::F32
            && line.param(arg.offset).is_none()
            && query.role.is_none_or(|role| arg.def.role == role)
            && param.is_none_or(|param| {
                line.param_name_in_file(arg).is_some_and(|name| name.to_uppercase() == param.to_uppercase())
            })
            && [int_of(arg.value), signed(arg.value)].iter().any(|value| (query.from..=query.to).contains(value))
    };
    let script = Script::new(layouts, event);
    let mut changes = Vec::new();
    for line in script.lines.iter().filter(|line| filter.matches(line)) {
        for arg in line.args().iter().filter(|arg| is_wanted(line, arg)) {
            let new = match query.change {
                MassChange::Set(value) => value,
                MassChange::Add(value) => signed(arg.value).saturating_add(value),
            };
            // A u32 takes a negative value by its bits
            let new = match i32::try_from(new) {
                Ok(negative) if negative < 0 && arg.def.arg_type == ArgType::U32 => (negative as u32).into(),
                _ => new,
            };
            let old_bytes = layouts.encode(arg.value);
            let new_bytes = arg.def.arg_type.from_int(new).map(|value| layouts.encode(value));
            if new_bytes.as_ref() == Some(&old_bytes) {
                continue;
            }
            changes.push(PlannedChange {
                line: line.index,
                offset: arg.offset,
                arg_type: arg.def.arg_type,
                old: int_of(arg.value),
                new,
                old_bytes,
                new_bytes,
                what: format!("{}: {}", line.name(), arg_name(arg)),
            });
        }
    }
    changes
}

impl PlannedChange {
    /// Whether the argument still is as it was when the change was planned.
    pub fn is_current(&self, args: &[u8]) -> bool {
        args.get(self.offset..self.offset + self.old_bytes.len()) == Some(&self.old_bytes)
    }
}

/// A u32 as the signed number with the same bits.
fn signed(value: ArgValue) -> i64 {
    match value {
        ArgValue::U32(value) => (value as i32).into(),
        value => int_of(value),
    }
}
