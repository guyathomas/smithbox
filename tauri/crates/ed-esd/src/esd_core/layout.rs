//! The rows of a machine, and what is known of it as a whole (`EsdLayout`).

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use serde::{Serialize, Serializer};
use ts_rs::TS;

use super::edit::Editing;
use super::model::{CommandId, Condition, ConditionId, EsdModel, Machine, StateId};
use super::structure::{BranchLook, StepLook};

/// The IDs of sub-machines, which only other machines start, count down from here.
pub const SUB_MACHINE_TOP: i64 = 0x7FFF_FFFF;
/// How many there can be.
pub const SUB_MACHINES: i64 = 0x1_0000;

/// The number of a sub-machine: 3 for `x3`. `None` for a machine that the game starts.
pub fn sub_machine(id: i64) -> Option<i64> {
    SUB_MACHINE_TOP.checked_sub(id).filter(|number| (0..SUB_MACHINES).contains(number))
}

/// `x3` for a sub-machine, else the ID.
pub fn machine_label(id: i64) -> String {
    sub_machine(id).map_or_else(|| id.to_string(), |number| format!("x{number}"))
}

/// A list of commands in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(tag = "kind", content = "id")]
pub enum CommandsOf {
    Entry(StateId),
    During(StateId),
    Exit(StateId),
    Pass(ConditionId),
}

impl CommandsOf {
    pub fn get(self, model: &EsdModel) -> &[CommandId] {
        match self {
            Self::Entry(id) => &model[id].entry,
            Self::During(id) => &model[id].during,
            Self::Exit(id) => &model[id].exit,
            Self::Pass(id) => &model[id].pass,
        }
    }

    pub fn get_mut<'a>(self, edit: &'a mut Editing) -> &'a mut Vec<CommandId> {
        match self {
            Self::Entry(id) => &mut edit.state_mut(id).entry,
            Self::During(id) => &mut edit.state_mut(id).during,
            Self::Exit(id) => &mut edit.state_mut(id).exit,
            Self::Pass(id) => &mut edit.condition_mut(id).pass,
        }
    }
}

/// A list of conditions in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(tag = "kind", content = "id")]
pub enum ConditionsOf {
    State(StateId),
    /// Its subconditions.
    Condition(ConditionId),
}

impl ConditionsOf {
    pub fn get(self, model: &EsdModel) -> &[ConditionId] {
        match self {
            Self::State(id) => &model[id].conditions,
            Self::Condition(id) => &model[id].subconditions,
        }
    }

    pub fn get_mut<'a>(self, edit: &'a mut Editing) -> &'a mut Vec<ConditionId> {
        match self {
            Self::State(id) => &mut edit.state_mut(id).conditions,
            Self::Condition(id) => &mut edit.condition_mut(id).subconditions,
        }
    }
}

/// One row of the state view or the code view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub depth: usize,
    /// The ID that the state it belongs to has in the game, as text because the page would round it.
    #[serde(serialize_with = "as_text")]
    #[ts(type = "string | null")]
    pub state_id: Option<i64>,
    #[serde(flatten)]
    pub block: RowBlock,
}

fn as_text<S: Serializer>(id: &Option<i64>, to: S) -> Result<S::Ok, S::Error> {
    id.map(|id| id.to_string()).serialize(to)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum RowBlock {
    /// Only in the code view, at the top: the machine as a function.
    Function {
        args: usize,
    },
    State {
        state: StateId,
        /// Only in the code view.
        look: Option<StepLook>,
    },
    /// The label above the commands of a state.
    Section {
        list: CommandsOf,
    },
    Command {
        command: CommandId,
        list: CommandsOf,
        index: usize,
    },
    Condition {
        condition: ConditionId,
        list: ConditionsOf,
        index: usize,
        /// How many lists of the machine have this condition.
        shared: usize,
        /// The row of its foot, which it has when there are rows in it.
        end_row: Option<usize>,
        /// What is in it isn't shown here, because the machine shows it elsewhere and is too large to repeat it.
        is_cut: bool,
        /// Only in the code view.
        look: Option<BranchLook>,
    },
    /// The foot of a condition.
    ConditionEnd {
        start_row: usize,
    },
}

/// The state view: the states by ID, each with its commands and conditions.
pub fn rows(model: &EsdModel, machine: &Machine) -> Vec<Row> {
    let Unfolded { states, places } = Unfolded::new(model, machine);
    let mut rows = Rows::new(model, machine);
    for (id, state, conditions) in states {
        rows.add(0, id, RowBlock::State { state, look: None });
        for list in [CommandsOf::Entry(state), CommandsOf::During(state), CommandsOf::Exit(state)] {
            rows.add_commands(1, id, list, true);
        }
        let mut open = Vec::new();
        for index in conditions {
            let place = &places[index];
            while open.pop_if(|end| *end <= index).is_some() {
                rows.close();
            }
            rows.open(1 + place.depth, id, place, None);
            if place.inside == Inside::Shown {
                rows.add_commands(2 + place.depth, id, CommandsOf::Pass(place.condition), false);
            }
            open.push(place.end);
        }
        open.iter().for_each(|_| rows.close());
    }
    rows.finish()
}

/// Rows that are being made.
pub(super) struct Rows<'a> {
    model: &'a EsdModel,
    shared: HashMap<ConditionId, usize>,
    rows: Vec<Row>,
    /// The conditions that the next row is in.
    open: Vec<usize>,
}

impl<'a> Rows<'a> {
    pub fn new(model: &'a EsdModel, machine: &Machine) -> Self {
        Self { model, shared: model.reference_counts(machine), rows: Vec::new(), open: Vec::new() }
    }

    pub fn add(&mut self, depth: usize, state_id: impl Into<Option<i64>>, block: RowBlock) {
        self.rows.push(Row { depth, state_id: state_id.into(), block });
    }

    pub fn add_commands(&mut self, depth: usize, state_id: i64, list: CommandsOf, with_label: bool) {
        let commands = list.get(self.model);
        if with_label && !commands.is_empty() {
            self.add(depth, state_id, RowBlock::Section { list });
        }
        for (index, &command) in commands.iter().enumerate() {
            self.add(depth, state_id, RowBlock::Command { command, list, index });
        }
    }

    /// Rows are in the condition until [`close`](Self::close).
    pub fn open(&mut self, depth: usize, state_id: i64, place: &Place, look: Option<BranchLook>) {
        let Place { condition, list, index, .. } = *place;
        let shared = self.shared.get(&condition).copied().unwrap_or(1);
        let is_cut = place.inside == Inside::Cut;
        self.open.push(self.rows.len());
        self.add(depth, state_id, RowBlock::Condition { condition, list, index, shared, end_row: None, is_cut, look });
    }

    /// Gives the condition that was opened last its foot.
    pub fn close(&mut self) {
        let Some(start_row) = self.open.pop() else { return };
        let end = self.rows.len();
        if end == start_row + 1 {
            return;
        }
        let Row { depth, state_id, block } = &mut self.rows[start_row];
        let (depth, state_id) = (*depth, *state_id);
        if let RowBlock::Condition { end_row, .. } = block {
            *end_row = Some(end);
        }
        self.add(depth, state_id, RowBlock::ConditionEnd { start_row });
    }

    pub fn finish(self) -> Vec<Row> {
        self.rows
    }
}

/// A condition at one of the places where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub condition: ConditionId,
    pub list: ConditionsOf,
    pub index: usize,
    /// How many conditions it is in.
    pub depth: usize,
    pub inside: Inside,
    /// One past the last place in it. What is in a condition comes right after it.
    pub end: usize,
}

/// Whether what is in a condition comes after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inside {
    Shown,
    /// No: the condition is in itself. Only a damaged file has this.
    Circular,
    /// No, but it comes after the condition at another place. There are more places than [`MOST_REPEATED`].
    Cut,
}

/// A few conditions that share their subconditions can stand for more places than fit in memory. From this many on,
/// places and commands together, only what wasn't there before is added.
const MOST_REPEATED: usize = 100_000;

/// The conditions of a machine at every place where they are.
pub(super) struct Unfolded {
    /// By ID, with the places of their conditions.
    pub states: Vec<(i64, StateId, Range<usize>)>,
    pub places: Vec<Place>,
}

impl Unfolded {
    pub fn new(model: &EsdModel, machine: &Machine) -> Self {
        let mut states: Vec<_> = machine.iter().map(|(id, state)| (*id, *state, 0..0)).collect();
        states.sort_unstable_by_key(|(id, ..)| *id);
        let mut places: Vec<Place> = Vec::new();
        let mut size = 0;
        let mut shown = HashSet::new();
        for (_, state, range) in &mut states {
            range.start = places.len();
            // The lists that are being gone through with the next index, and the conditions whose lists they are
            let mut lists = vec![(ConditionsOf::State(*state), 0)];
            let mut open: Vec<usize> = Vec::new();
            let mut around = HashSet::new();
            while let Some((list, next)) = lists.last_mut() {
                let (list, index) = (*list, *next);
                *next += 1;
                let Some(&condition) = list.get(model).get(index) else {
                    lists.pop();
                    if let Some(place) = open.pop() {
                        places[place].end = places.len();
                        around.remove(&places[place].condition);
                    }
                    continue;
                };
                let Condition { pass, subconditions, .. } = &model[condition];
                size += 1 + pass.len();
                let is_empty = pass.is_empty() && subconditions.is_empty();
                let inside = if size > MOST_REPEATED && !is_empty && shown.contains(&condition) {
                    Inside::Cut
                } else if around.insert(condition) {
                    Inside::Shown
                } else {
                    Inside::Circular
                };
                let place = places.len();
                places.push(Place { condition, list, index, depth: open.len(), inside, end: place + 1 });
                if inside == Inside::Shown {
                    shown.insert(condition);
                    open.push(place);
                    lists.push((ConditionsOf::Condition(condition), 0));
                }
            }
            range.end = places.len();
        }
        Self { states, places }
    }
}

impl EsdModel {
    /// How many lists of the machine have each condition.
    pub fn reference_counts(&self, machine: &Machine) -> HashMap<ConditionId, usize> {
        let mut counts = HashMap::new();
        let in_states = machine.values().map(|state| &self[*state].conditions);
        let conditions = self.conditions_of(machine);
        for condition in in_states.chain(conditions.iter().map(|id| &self[*id].subconditions)).flatten() {
            *counts.entry(*condition).or_default() += 1;
        }
        counts
    }

    /// Every command of a machine: those of its states, then those of its conditions, each once.
    pub fn commands_of(&self, machine: &Machine) -> impl Iterator<Item = CommandId> + '_ {
        let of_states: Vec<_> = machine.values().flat_map(|state| self[*state].commands()).collect();
        let of_conditions = self.conditions_of(machine).into_iter().flat_map(|id| self[id].pass.iter().copied());
        of_states.into_iter().chain(of_conditions)
    }

    /// The machines that a machine runs, one for each call.
    fn callees_of(&self, machine: &Machine) -> impl Iterator<Item = i64> + '_ {
        self.commands_of(machine).filter_map(|id| self[id].callee())
    }

    /// How many calls run each machine of the file.
    pub fn call_counts(&self) -> HashMap<i64, usize> {
        let mut counts = HashMap::new();
        for callee in self.machines().values().flat_map(|machine| self.callees_of(machine)) {
            *counts.entry(callee).or_default() += 1;
        }
        counts
    }

    /// The machines that run a machine, with how many calls each has.
    pub fn callers(&self, target: i64) -> Vec<(i64, usize)> {
        let calls = |machine: &Machine| self.callees_of(machine).filter(|callee| *callee == target).count();
        let calls = self.machines().iter().map(|(id, machine)| (*id, calls(machine)));
        calls.filter(|(_, calls)| *calls > 0).collect()
    }

    /// The states that no transition of the machine leads to. The one with the lowest ID isn't among them, since the
    /// machine starts there.
    pub fn unreached(&self, machine: &Machine) -> HashSet<i64> {
        let targets: HashSet<_> = self.conditions_of(machine).iter().filter_map(|id| self[*id].target).collect();
        let start = machine.keys().min();
        machine.keys().filter(|id| Some(*id) != start && !targets.contains(*id)).copied().collect()
    }
}
