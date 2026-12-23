//! What a value refers to when its own argument doesn't say (`Framework/EmevdValueRoles.cs`). What an Initialize Event passes on
//! is read by the parameters of the event it starts, so the arguments that these write tell. When one of them is passed on again,
//! that is followed too.

use std::collections::HashSet;

use sb_scripts::emevd::{ArgRole, ArgType, DecodedArg, Event};

use super::script::{BlockKind, Layouts, Line, Script, Slot};

/// How many events are followed.
const MOST_STEPS: usize = 4;

/// A place where a value is used for something.
#[derive(Debug, Clone)]
pub struct RoleUse<'a, F> {
    pub line: Line<'a>,
    pub arg: DecodedArg<'a>,
    /// The events that the value was passed to on its way. Empty for the argument itself.
    pub path: Vec<RoleStep<'a, F>>,
    /// How many of the bytes get there, as a parameter can read fewer.
    pub bytes: usize,
}

/// An event that a value was passed to, and the slot it came in.
#[derive(Debug, Clone, Copy)]
pub struct RoleStep<'a, F> {
    pub file: F,
    pub event: &'a Event,
    pub slot: Slot,
}

/// Finds the event that an Initialize Event in a file starts, and the file it is in.
pub type FindTarget<'f, 'a, F> = &'f dyn Fn(F, i64) -> Option<(F, &'a Event)>;

/// The arguments after the event's ID are passed to it, if the file says which event it is.
pub fn is_passed(line: &Line, arg: &DecodedArg) -> bool {
    passed_offset(line, arg).is_some()
}

/// The byte of the event's parameters that an argument of a call is passed as.
fn passed_offset(line: &Line, arg: &DecodedArg) -> Option<usize> {
    line.starts().filter(|_| line.kind == BlockKind::Call)?;
    arg.offset.checked_sub(line.flow_offset? + 4)
}

/// What the value of an argument is used for: what the layout says, or what the started event does with it.
pub fn uses<'a, F: Copy>(
    layouts: Layouts<'a>,
    file: F,
    line: &Line<'a>,
    arg: &DecodedArg<'a>,
    find: FindTarget<'_, 'a, F>,
) -> Vec<RoleUse<'a, F>> {
    let size = arg.def.arg_type.size();
    if arg.def.role != ArgRole::None {
        return vec![RoleUse { line: line.clone(), arg: arg.clone(), path: Vec::new(), bytes: size }];
    }
    let mut search = Search { layouts, find, path: Vec::new(), seen: HashSet::new(), uses: Vec::new() };
    if let Some(source) = passed_offset(line, arg) {
        search.follow(file, line, source, size);
    }
    search.uses
}

/// What an event uses one of its slots for.
pub fn slot_uses<'a, F: Copy>(
    layouts: Layouts<'a>,
    file: F,
    event: &'a Event,
    slot: Slot,
    find: FindTarget<'_, 'a, F>,
) -> Vec<RoleUse<'a, F>> {
    let mut search = Search { layouts, find, path: Vec::new(), seen: HashSet::new(), uses: Vec::new() };
    search.slot(file, event, slot);
    search.uses
}

struct Search<'f, 'a, F> {
    layouts: Layouts<'a>,
    find: FindTarget<'f, 'a, F>,
    path: Vec<RoleStep<'a, F>>,
    /// Events and the slots in them, so that events that start each other come to an end.
    seen: HashSet<(*const Event, i64)>,
    uses: Vec<RoleUse<'a, F>>,
}

impl<'a, F: Copy> Search<'_, 'a, F> {
    fn follow(&mut self, file: F, call: &Line<'a>, source: usize, size: usize) {
        if self.path.len() >= MOST_STEPS {
            return;
        }
        let target = call.starts().and_then(|id| (self.find)(file, id));
        let Some((file, event)) = target else { return };
        let slot = Slot { source: source as i64, size: size as i32 };
        self.path.push(RoleStep { file, event, slot });
        self.slot(file, event, slot);
        self.path.pop();
    }

    fn slot(&mut self, file: F, event: &'a Event, slot: Slot) {
        if !self.seen.insert((std::ptr::from_ref(event), slot.source)) {
            return;
        }
        let params: Vec<_> = event.parameters.iter().filter(|param| param.source_start_byte == slot.source).collect();
        if params.is_empty() {
            return;
        }
        let script = Script::new(self.layouts, event);
        for param in params {
            let line = script.line_of(param);
            let Some((line, arg)) = line.and_then(|line| Some((line, line.arg_at(param.target_start_byte)?))) else {
                continue;
            };
            let bytes = usize::try_from(slot.size.min(param.byte_count)).unwrap_or_default();
            if arg.def.role != ArgRole::None {
                self.uses.push(RoleUse { line: line.clone(), arg: arg.clone(), path: self.path.clone(), bytes });
            } else if let Some(source) = passed_offset(line, arg) {
                self.follow(file, line, source, bytes);
            }
        }
    }
}

impl<F> RoleUse<'_, F> {
    /// The value as it is used, given the one that is passed: its first bytes, read as the type of the argument. -1 stands for none
    /// with and without a sign.
    pub fn value(&self, passed: i64) -> i64 {
        let of = self.arg.def.arg_type;
        let size = self.bytes.clamp(1, 4).min(of.size());
        let raw = passed as u64 & (u64::MAX >> (64 - size * 8));
        match of {
            ArgType::S8 => (raw as i8).into(),
            ArgType::S16 => (raw as i16).into(),
            ArgType::S32 => (raw as i32).into(),
            ArgType::U32 if raw == u64::from(u32::MAX) => -1,
            _ => raw as i64,
        }
    }
}
