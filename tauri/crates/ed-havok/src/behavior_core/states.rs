use std::collections::{HashSet, VecDeque};

use super::symbols::{int, is_state, is_state_machine, text, Behavior};
use crate::doc_model::Place;

impl<'a> Behavior<'a> {
    /// The state machine that an object belongs to: itself, or the nearest one above it.
    pub fn owning_state_machine(&self, object: &Place) -> Option<Place> {
        let is_machine = |place: &Place| self.record(place).is_some_and(is_state_machine);
        if is_machine(object) {
            return Some(object.clone());
        }
        let mut open = VecDeque::from([object]);
        let mut seen = HashSet::from([object]);
        while let Some(object) = open.pop_front() {
            for parent in self.symbols.parents(object) {
                if is_machine(parent) {
                    return Some(parent.clone());
                }
                if seen.insert(parent) {
                    open.push_back(parent);
                }
            }
        }
        None
    }

    /// The state that an object is in: the nearest one above it.
    pub fn owning_state(&self, object: &Place) -> Option<&'a Place> {
        self.above(object).find(|place| self.record(place).is_some_and(is_state))
    }

    /// The states of a state machine, without empty entries.
    pub fn states(&self, machine: &Place) -> impl Iterator<Item = Place> + 'a {
        machine.targets_in(self.document, "states").into_iter().flatten()
    }

    /// The states of a state machine with their ids and names, as in its list.
    pub fn state_names(&self, machine: &Place) -> impl Iterator<Item = (i32, &'a str)> + 'a {
        let document = self.document;
        let records = self.states(machine).filter_map(move |state| state.record(document));
        records.map(|state| (int(state, "stateId").unwrap_or(-1), text(state, "name")))
    }

    /// The state with an id.
    pub fn state(&self, machine: &Place, id: i32) -> Option<Place> {
        self.states(machine).find(|state| self.int(state, "stateId") == id)
    }

    /// The name of the state with an id.
    pub fn state_name(&self, machine: &Place, id: i32) -> Option<&'a str> {
        self.state_names(machine).find(|(state, _)| *state == id).map(|(_, name)| name)
    }
}
