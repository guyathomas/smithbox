use std::borrow::Cow;

use sb_io::encoding::to_lower_invariant;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Sink, Target};
use crate::behavior_core::{int, is_state_machine, Behavior};
use crate::doc_model::{HavokMeta, IndexRole, Place};

/// What the search of the Behavior Editor looks for (`HavokBehaviorSearchTool.cs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Search {
    pub mode: SearchMode,
    /// Case and the spaces around it don't matter. Nothing is found without a text.
    pub text: String,
    /// Whether it must be the whole name.
    pub exact: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum SearchMode {
    Event,
    Variable,
    /// Clips by the name of their animation. A number, or the whole name of an animation, also finds the selectors with that
    /// id.
    Animation,
    State,
    /// Everything with a name.
    Name,
}

/// What the search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Event {
        name: String,
        index: usize,
        /// The first transition that it triggers, or the first other use.
        first_use: Option<String>,
        uses: usize,
    },
    Variable {
        name: String,
        index: usize,
        /// `VARIABLE_TYPE_REAL`.
        kind: Cow<'static, str>,
        bindings: usize,
    },
    Clip {
        name: String,
        animation: String,
    },
    Selector {
        name: String,
        animation: i64,
        /// The name of the state machine that it is in.
        machine: Option<String>,
    },
    State {
        machine: String,
        name: String,
        id: i32,
    },
    Object {
        class: &'static str,
        name: String,
    },
}

impl Found {
    pub fn text(&self, words: &Localization) -> String {
        match self {
            Self::Event { name, index, first_use, uses } => {
                let first_use = first_use.as_deref().unwrap_or_else(|| words.get("HAVOK_SearchView_Unused"));
                words.format("HAVOK_SearchView_Result_Event", &[name, index, &first_use, uses])
            }
            Self::Variable { name, index, kind, bindings } => {
                words.format("HAVOK_SearchView_Result_Variable", &[name, index, &&**kind, bindings])
            }
            Self::Clip { name, animation } => words.format("HAVOK_SearchView_Result_Clip", &[name, animation]),
            Self::Selector { name, animation, machine } => {
                let machine = machine.as_deref().unwrap_or("-");
                words.format("HAVOK_SearchView_Result_Selector", &[name, animation, &machine])
            }
            Self::State { machine, name, id } => words.format("HAVOK_SearchView_Result_State", &[machine, name, id]),
            Self::Object { class, name } => words.format("HAVOK_SearchView_Result_Name", &[class, name]),
        }
    }
}

impl Search {
    /// Searches one file, for [`Scan::run`](super::Scan::run).
    pub fn find(&self, behavior: &Behavior, meta: &HavokMeta, sink: &mut Sink<Found>) {
        let text = to_lower_invariant(self.text.trim());
        if text.is_empty() {
            return;
        }
        let matches = |name: &str| {
            let name = to_lower_invariant(name);
            if self.exact {
                name == text
            } else {
                name.contains(&text)
            }
        };
        match self.mode {
            SearchMode::Event => find_events(behavior, meta, sink, matches),
            SearchMode::Variable => find_variables(behavior, sink, matches),
            SearchMode::Animation => {
                find_clips(behavior, sink, matches);
                if let Some(id) = animation_id(&text) {
                    find_selectors(behavior, sink, id);
                }
            }
            SearchMode::State => find_states(behavior, sink, matches),
            SearchMode::Name => find_objects(behavior, sink, matches),
        }
    }
}

/// The numbers and names in a list of the file that match.
fn matching<'a>(
    behavior: &Behavior<'a>,
    role: IndexRole,
    matches: impl Fn(&str) -> bool,
) -> impl Iterator<Item = (usize, &'a str)> {
    let names = behavior.names(role);
    names.into_iter().flat_map(|names| names.iter().enumerate()).filter(move |(_, name)| matches(name))
}

fn find_events(behavior: &Behavior, meta: &HavokMeta, sink: &mut Sink<Found>, matches: impl Fn(&str) -> bool) {
    // Only when one matches, because it goes through the whole file
    let mut all_uses = None;
    for (index, name) in matching(behavior, IndexRole::Event, matches) {
        if sink.is_full() {
            return;
        }
        let uses = all_uses.get_or_insert_with(|| behavior.event_uses(meta)).get(index).map_or(&[][..], Vec::as_slice);
        let first = uses.iter().find(|event| event.is_transition()).or(uses.first());
        let first_use = first.map(|event| behavior.describe_event_use(event));
        let found = Found::Event { name: name.to_owned(), index, first_use, uses: uses.len() };
        sink.add(found, Target::Event(index as i32));
    }
}

fn find_variables(behavior: &Behavior, sink: &mut Sink<Found>, matches: impl Fn(&str) -> bool) {
    for (index, name) in matching(behavior, IndexRole::Variable, matches) {
        if sink.is_full() {
            return;
        }
        let number = index as i32;
        let bindings = behavior.bindings_to(number, false).len();
        let found = Found::Variable { name: name.to_owned(), index, kind: variable_type(behavior, number), bindings };
        sink.add(found, Target::Variable(number));
    }
}

/// The types of variables have the same numbers in all versions of Havok. That of Sekiro has no names for them.
fn variable_type(behavior: &Behavior, index: i32) -> Cow<'static, str> {
    let info = behavior.variable_info(index);
    let Some(number) = info.and_then(|info| int(behavior.record(&info)?, "type")) else { return "".into() };
    match number {
        -1 => "VARIABLE_TYPE_INVALID".into(),
        0 => "VARIABLE_TYPE_BOOL".into(),
        1 => "VARIABLE_TYPE_INT8".into(),
        2 => "VARIABLE_TYPE_INT16".into(),
        3 => "VARIABLE_TYPE_INT32".into(),
        4 => "VARIABLE_TYPE_REAL".into(),
        5 => "VARIABLE_TYPE_POINTER".into(),
        6 => "VARIABLE_TYPE_VECTOR3".into(),
        7 => "VARIABLE_TYPE_VECTOR4".into(),
        8 => "VARIABLE_TYPE_QUATERNION".into(),
        _ => number.to_string().into(),
    }
}

fn find_clips(behavior: &Behavior, sink: &mut Sink<Found>, matches: impl Fn(&str) -> bool) {
    for clip in &behavior.symbols.clips {
        let animation = behavior.text(clip, "animationName");
        if matches(animation) {
            let name = behavior.text(clip, "name").to_owned();
            sink.add(Found::Clip { name, animation: animation.to_owned() }, Target::Object(clip.clone()));
        }
    }
}

/// The id that selectors have for an animation: a number, or the last one of a name such as `a000_030000`.
fn animation_id(text: &str) -> Option<i64> {
    let is_number = |text: &str, digits| text.len() == digits && text.bytes().all(|digit| digit.is_ascii_digit());
    match text.strip_prefix('a').and_then(|name| name.split_once('_')) {
        Some((category, id)) if is_number(category, 3) && is_number(id, 6) => id.parse().ok(),
        _ => text.parse().ok(),
    }
}

fn find_selectors(behavior: &Behavior, sink: &mut Sink<Found>, animation: i64) {
    for selector in &behavior.symbols.selectors {
        let id = behavior.record(selector).and_then(|record| record.int::<i64>("animId").ok());
        if id != Some(animation) {
            continue;
        }
        let machine = behavior.owning_state_machine(selector);
        let machine = machine.map(|machine| behavior.text(&machine, "name").to_owned());
        let name = behavior.text(selector, "name").to_owned();
        sink.add(Found::Selector { name, animation, machine }, Target::Object(selector.clone()));
    }
}

fn find_states(behavior: &Behavior, sink: &mut Sink<Found>, matches: impl Fn(&str) -> bool) {
    let is_machine = |object: &&Place| behavior.record(object).is_some_and(is_state_machine);
    for machine in behavior.symbols.objects().iter().filter(is_machine) {
        for state in behavior.states(machine) {
            let name = behavior.text(&state, "name");
            if matches(name) {
                let machine = behavior.text(machine, "name").to_owned();
                let found = Found::State { machine, name: name.to_owned(), id: behavior.int(&state, "stateId") };
                sink.add(found, Target::Object(state));
            }
        }
    }
}

fn find_objects(behavior: &Behavior, sink: &mut Sink<Found>, matches: impl Fn(&str) -> bool) {
    for object in behavior.symbols.objects() {
        let name = behavior.text(object, "name");
        if !name.is_empty() && matches(name) {
            let found = Found::Object { class: behavior.class_name(object), name: name.to_owned() };
            sink.add(found, Target::Object(object.clone()));
        }
    }
}
