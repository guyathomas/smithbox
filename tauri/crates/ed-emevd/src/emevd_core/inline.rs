//! A call shown as the event that it calls (`Framework/EmevdInline.cs`): what the MustSub events of Dark Souls II do is one
//! instruction with the caller's values.

use sb_scripts::emevd::{decode, DecodedArg, Event, Instruction, Parameter};

use super::script::{BlockKind, Layouts, Line};

/// Where an argument of the called event's instruction comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallArg {
    /// The called event has it, the same for every caller.
    Fixed,
    /// The caller supplies it, but not with one argument of its own.
    Unaligned,
    /// The caller's argument with this index.
    Arg(usize),
}

#[derive(Debug, Clone)]
pub struct Inlined<'a> {
    /// The called event's instruction with the caller's values.
    pub instruction: Instruction,
    pub args: Vec<InlinedArg<'a>>,
}

#[derive(Debug, Clone)]
pub struct InlinedArg<'a> {
    pub arg: DecodedArg<'a>,
    pub from: CallArg,
    /// The parameter of the calling event that writes the caller's argument, so that the value comes from further up.
    pub param: Option<&'a Parameter>,
}

/// `None` when the call can't be shown like that: the event has more than one instruction, a parameter reads past the call's
/// arguments, or the layouts don't have the result. The arguments of a call are a slot, the event's ID, and then the bytes that
/// the event's parameters read.
pub fn inline<'a>(layouts: Layouts<'a>, call: &Line<'a>, target: &Event) -> Option<Inlined<'a>> {
    let [instruction] = &target.instructions[..] else { return None };
    if call.kind != BlockKind::Call {
        return None;
    }
    let passed = call.instruction.arg_data.get(call.flow_offset? + 4..).unwrap_or_default();
    let mut instruction = instruction.clone();
    let mut sources: Vec<(i64, i64)> = Vec::new();
    for param in target.parameters.iter().filter(|param| param.instruction_index == 0) {
        let from = range(param.source_start_byte, param.byte_count)?;
        let to = range(param.target_start_byte, param.byte_count)?;
        instruction.arg_data.get_mut(to)?.copy_from_slice(passed.get(from)?);
        sources.push((param.target_start_byte, param.source_start_byte + call.flow_offset? as i64 + 4));
    }
    let def = layouts.catalog.find(instruction.bank, instruction.id)?;
    let args = decode(def, &instruction.arg_data, layouts.big_endian).ok()?;
    let args = args.into_iter().map(|arg| {
        // The last of several parameters for one byte
        let source = sources.iter().rev().find(|(target, _)| *target == arg.offset as i64).map(|(_, source)| *source);
        let index = source.map(|source| call.args().iter().position(|arg| arg.offset as i64 == source));
        let param = index.flatten().and_then(|index| call.param(call.args()[index].offset));
        let from = match index {
            None => CallArg::Fixed,
            Some(None) => CallArg::Unaligned,
            Some(Some(index)) => CallArg::Arg(index),
        };
        InlinedArg { arg, from, param }
    });
    Some(Inlined { args: args.collect(), instruction })
}

fn range(start: i64, count: i32) -> Option<std::ops::Range<usize>> {
    let (start, count) = (usize::try_from(start).ok()?, usize::try_from(count).ok()?);
    Some(start..start.checked_add(count)?)
}
