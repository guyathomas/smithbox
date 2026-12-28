//! Mistakes that the game wouldn't report, but behave differently for (`Framework/EmevdChecks.cs`).

use std::collections::HashMap;

use sb_scripts::emevd::{ArgRole, Event};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::script::{id_of, int_of, Layouts, Line, Script};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdProblemKind")]
pub enum ProblemKind {
    /// A skip runs past the end of the event.
    SkipPastEnd,
    /// There is no such label after a goto.
    GotoNoLabel,
    /// A parameter points at no instruction.
    ParamNoInstruction,
    /// The byte that a parameter writes isn't the start of an argument, or it writes past the arguments.
    ParamNotOnArg,
    /// No layout decodes the instruction.
    Undecoded,
    /// An Initialize Event passes fewer bytes than the parameters of the event read.
    CallTooFewArgs,
    /// An argument holds an event flag that the game doesn't store. Elden Ring: its block isn't allocated.
    UnallocatedFlag,
    /// An Initialize Event starts an event that checks its own flag, which isn't stored. Elden Ring.
    OwnFlagUnallocated,
    /// An Initialize Event gives its event the same own flag as another event that the file starts. Elden Ring.
    OwnFlagShared,
}

impl ProblemKind {
    /// The key of its text.
    pub fn key(self) -> String {
        format!("EMEVD_Problem_{self:?}")
    }
}

/// A problem of a line, or of the event itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub line: Option<usize>,
    /// Numbers and names, the same in every language: `label 3`, `4/12`.
    pub detail: String,
}

/// Checks an event. `find_event` finds the one that an Initialize Event starts: the file's own, common_func's, common's. Without
/// it calls aren't checked. `is_stored` tells whether the game stores an event flag. Without it flags aren't checked.
pub fn check<'e>(
    script: &Script,
    find_event: Option<&dyn Fn(i64) -> Option<&'e Event>>,
    is_stored: Option<&dyn Fn(i64) -> bool>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut add = |kind, line: Option<usize>, detail: String| problems.push(Problem { kind, line, detail });

    for span in script.spans.iter().filter(|span| span.broken) {
        let line = &script.lines[span.from];
        match span.is_goto {
            true => {
                let label = line.goto_label.unwrap_or_default();
                add(ProblemKind::GotoNoLabel, Some(span.from), format!("label {label}"));
            }
            false => {
                let count = line.skip_count.unwrap_or_default();
                add(ProblemKind::SkipPastEnd, Some(span.from), count.to_string());
            }
        }
    }
    for line in script.lines.iter().filter(|line| !line.fits()) {
        add(ProblemKind::Undecoded, Some(line.index), line.key());
    }
    for param in &script.event.parameters {
        let Some(line) = script.line_of(param) else {
            add(ProblemKind::ParamNoInstruction, None, param.instruction_index.to_string());
            continue;
        };
        let target = param.target_start_byte;
        let end = target.saturating_add(param.byte_count.into());
        if end > line.instruction.arg_data.len() as i64 || (line.fits() && line.arg_at(target).is_none()) {
            add(ProblemKind::ParamNotOnArg, Some(line.index), format!("+{target:02X}"));
        }
    }
    if let Some(find_event) = find_event {
        // A constructor can initialize the same event thousands of times. Its input size is
        // fixed for this check, even when each call provides a different number of arguments.
        let mut sizes = HashMap::new();
        for line in &script.lines {
            let Some(target) = line.starts().and_then(find_event) else { continue };
            let Some(offset) = line.flow_offset else { continue };
            let size = sizes.entry(std::ptr::from_ref(target)).or_insert_with(|| {
                target
                    .parameters
                    .iter()
                    .map(|param| param.source_start_byte.saturating_add(param.byte_count.into()))
                    .max()
            });
            let Some(needed) = *size else {
                continue;
            };
            let passed = line.instruction.arg_data.len() as i64 - (offset as i64 + 4);
            if passed < needed {
                add(ProblemKind::CallTooFewArgs, Some(line.index), format!("{passed}/{needed}"));
            }
        }
    }
    // Only flags that the file says: those from a parameter come with the start of the event, and an offset from the event's own
    // flag depends on the slot that it is started in
    if let Some(is_stored) = is_stored {
        for line in
            script.lines.iter().filter(|line| matches!(flag_target(line), FlagTarget::Id(0) | FlagTarget::NoSuchArg))
        {
            for arg in line.args() {
                let flag = id_of(arg.value);
                let is_flag = arg.def.role == ArgRole::EventFlag && line.param(arg.offset).is_none();
                if is_flag && flag > 0 && !is_stored(flag) {
                    add(ProblemKind::UnallocatedFlag, Some(line.index), flag.to_string());
                }
            }
        }
    }
    problems
}

/// What the event flags of a line are, by its argument Target Event Flag Type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagTarget {
    /// It has no such argument, so that they are IDs of flags.
    NoSuchArg,
    /// A parameter sets it.
    ByParameter,
    /// 0: the ID of a flag. 1: the ID of an event, which isn't a flag in Elden Ring. 2: an offset from the event's own flag.
    Id(i64),
}

pub fn flag_target(line: &Line) -> FlagTarget {
    let arg = line.args().iter().find(|arg| arg.def.name.as_deref() == Some("Target Event Flag Type"));
    match arg {
        None => FlagTarget::NoSuchArg,
        Some(arg) if line.param(arg.offset).is_some() => FlagTarget::ByParameter,
        Some(arg) => FlagTarget::Id(int_of(arg.value)),
    }
}

/// Checks the own flags of the events that a file starts, in Elden Ring. Every start of an event has a flag of its own, which the
/// game turns on when it first ends, and which events that run once check, to skip themselves after a reload. A problem is a
/// flag that the game doesn't store, or one that another event of the file has too.
///
/// - `file`: its name, such as `m10_00_00_00` or `common_func`. Common events get their flag from its map.
/// - `events`: all of the file, in order, since the number of an instruction in the whole file counts.
/// - `find_event`: as for [`check`].
///
/// The answer has the index of the event for each problem.
pub fn check_own_flags<'e>(
    layouts: Layouts,
    file: &str,
    events: &[&Event],
    find_event: &dyn Fn(i64) -> Option<&'e Event>,
    is_stored: &dyn Fn(i64) -> bool,
) -> Vec<(usize, Problem)> {
    struct Start {
        caller: usize,
        line: usize,
        event: i64,
        flag: i64,
        /// The event checks the flag.
        reads: bool,
    }
    let mut starts: Vec<Start> = Vec::new();
    let mut readers: HashMap<i64, bool> = HashMap::new();
    let mut first_line = 0;
    for (caller, event) in events.iter().enumerate() {
        let script = Script::new(layouts, event);
        for line in &script.lines {
            let Some((common, slot, id)) = start_of(layouts, line) else { continue };
            // Events up to 299 have none
            let flag = own_flag(file, common, slot, id, first_line + line.index).filter(|_| id > 299);
            let Some(flag) = flag else { continue };
            let reads = *readers.entry(id).or_insert_with(|| {
                find_event(id).is_some_and(|event| {
                    Script::new(layouts, event).lines.iter().any(|line| flag_target(line) == FlagTarget::Id(2))
                })
            });
            starts.push(Start { caller, line: line.index, event: id, flag, reads });
        }
        first_line += script.lines.len();
    }

    let problem = |start: &Start, kind, detail| (start.caller, Problem { kind, line: Some(start.line), detail });
    let mut problems = Vec::new();
    for start in starts.iter().filter(|start| start.reads && !is_stored(start.flag)) {
        let detail = format!("{} (event {})", start.flag, start.event);
        problems.push(problem(start, ProblemKind::OwnFlagUnallocated, detail));
    }
    let mut by_flag: indexmap::IndexMap<i64, Vec<&Start>> = indexmap::IndexMap::new();
    for start in &starts {
        by_flag.entry(start.flag).or_default().push(start);
    }
    for group in by_flag.values() {
        for start in group.iter().filter(|start| start.reads) {
            let Some(other) = group.iter().find(|other| other.event != start.event) else { continue };
            let caller = events[other.caller].id;
            let detail = format!(
                "{}: event {}, also event {} (event {caller} line {})",
                start.flag, start.event, other.event, other.line
            );
            problems.push(problem(start, ProblemKind::OwnFlagShared, detail));
        }
    }
    problems
}

/// Whether a line is an Initialize Common Event, its slot, and the event it starts.
fn start_of(layouts: Layouts, line: &Line) -> Option<(bool, i16, i64)> {
    let instruction = line.instruction;
    let is_start = instruction.bank == 2000 && matches!(instruction.id, 0 | 6) && line.fits();
    if !is_start || line.params.iter().any(|param| param.target_start_byte < 8) {
        return None;
    }
    let &[a, b, _, _, c, d, e, f, ..] = &instruction.arg_data[..] else { return None };
    let (slot, id) = match layouts.big_endian {
        true => (i16::from_be_bytes([a, b]), u32::from_be_bytes([c, d, e, f])),
        false => (i16::from_le_bytes([a, b]), u32::from_le_bytes([c, d, e, f])),
    };
    Some((instruction.id == 6, slot, id.into()))
}

/// The flag that Elden Ring gives a started event. `None` when it isn't known.
///
/// - Initialize Event: the event's ID, plus the slot when that is above 0.
/// - Initialize Common Event: in a block of the calling map, `AABB5nnn` for a legacy map and `TbXXYY5nnn` for a tile of m60 or m61,
///   where `nnn` is the number of the line in the whole file (`index`), modulo 1000. In other maps and files the event's ID. What
///   the game does with maps whose name ends above `_09` hasn't been confirmed.
pub fn own_flag(file: &str, common: bool, slot: i16, event: i64, index: usize) -> Option<i64> {
    if event == i64::from(u32::MAX) {
        return None;
    }
    if !common {
        return Some(event + i64::from(slot.max(0)));
    }
    let Some([area, block, region, last]) = map_parts(file) else { return Some(event) };
    let number = (index % 1000) as i64;
    match area {
        60 | 61 if last > 9 => None,
        60 | 61 => {
            let tile = (if area == 60 { 10 } else { 20 }) + last;
            Some(((tile * 100 + block) * 100 + region) * 10000 + 5000 + number)
        }
        50..=88 => Some(event),
        _ => Some((area * 100 + block) * 10000 + 5000 + number),
    }
}

/// The numbers of a map's name: `m10_00_00_00`.
pub fn map_parts(name: &str) -> Option<[i64; 4]> {
    let mut parts = name.strip_prefix('m')?.split('_').map(|part| {
        let is_number = part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse().ok().filter(|_| is_number)
    });
    let numbers = [parts.next()??, parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}
