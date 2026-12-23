//! Copies and free IDs of events, calls, and the search (`Framework/EmevdEventOps.cs`).

use std::collections::HashSet;

use sb_scripts::emevd::{ArgValue, DecodedArg, Event};

use super::script::{arg_name, int_of, Layouts, Line, Script};

/// A copy of an event with another ID, without its name.
pub fn copy_event(event: &Event, id: i64) -> Event {
    Event { id, name: None, ..event.clone() }
}

/// The first ID from `start` on that no event has.
pub fn next_free_id(ids: impl IntoIterator<Item = i64>, start: i64) -> i64 {
    let used: HashSet<i64> = ids.into_iter().collect();
    // An ID that is free comes after at most as many as there are events
    (start.max(0)..=i64::MAX).find(|id| !used.contains(id)).unwrap_or(start)
}

/// The lines of an event that start another one, when the file says which: not when a parameter does.
pub fn call_lines<'s, 'a>(script: &'s Script<'a>, id: i64) -> impl Iterator<Item = &'s Line<'a>> + 's {
    script.lines.iter().filter(move |line| line.call_target == Some(id) && !line.call_target_is_param)
}

/// What the search looks for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// `None` finds every line of the instruction.
    pub value: Option<i64>,
    /// The key of an instruction, such as `2003[66]`, or a part of its name.
    pub instruction: Option<String>,
    pub match_floats: bool,
}

/// A line that was found, and what was found there: `Set Event Flag: Event Flag ID`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub line: usize,
    pub what: String,
}

/// The lines of an event with a value in one of their arguments, or of an instruction. An argument that a parameter writes only
/// holds a placeholder, so it doesn't count.
pub fn search(layouts: Layouts, event: &Event, query: &Query) -> Vec<Hit> {
    let filter = InstructionFilter::new(query.instruction.as_deref());
    let is_match = |value: ArgValue, wanted: i64| match value {
        ArgValue::F32(value) => query.match_floats && value == wanted as f32,
        // -1 finds 4294967295 as well
        ArgValue::U32(value) => i64::from(value) == wanted || value == wanted as u32,
        value => int_of(value) == wanted,
    };
    let script = Script::new(layouts, event);
    let hit = |line: &Line| {
        if !filter.matches(line) {
            return None;
        }
        let Some(wanted) = query.value else { return Some(Hit { line: line.index, what: line.name() }) };
        let is_hit = |arg: &&DecodedArg| line.param(arg.offset).is_none() && is_match(arg.value, wanted);
        let arg = line.args().iter().find(is_hit)?;
        Some(Hit { line: line.index, what: format!("{}: {}", line.name(), arg_name(arg)) })
    };
    script.lines.iter().filter_map(hit).collect()
}

/// Lines by the key of their instruction, or a part of its name, in any case. The layouts name them in ASCII, and `ß` or `ı` are
/// no other case of an ASCII letter in C#, which they are for `to_uppercase`.
pub(super) struct InstructionFilter(String);

impl InstructionFilter {
    /// Without a text, or with an empty one, every line matches.
    pub fn new(text: Option<&str>) -> Self {
        Self(text.unwrap_or_default().trim().to_ascii_uppercase())
    }

    pub fn matches(&self, line: &Line) -> bool {
        self.0.is_empty() || line.key() == self.0 || line.name().to_ascii_uppercase().contains(&self.0)
    }
}
