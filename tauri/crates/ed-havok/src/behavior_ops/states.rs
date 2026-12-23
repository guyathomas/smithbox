use sb_contract::Result;
use sb_havok::Record;

use super::edit::{is_blank, Operation};
use super::events::Event;
use crate::behavior_core::{Behavior, Copier};
use crate::doc_model::{gone, Place};

/// What every wildcard has in the games: it may lead to the state that it comes from, and it is a global and a local one.
const WILDCARD_FLAGS: i32 = 512 | 1024 | 2048;

impl<'a> Behavior<'a> {
    /// The id behind the highest one of a state machine.
    pub fn free_state_id(&self, machine: &Place) -> i32 {
        self.state_names(machine).map(|(id, _)| id).max().map_or(0, |last| last.wrapping_add(1))
    }

    /// The transitions from any state of a state machine.
    pub fn wildcards(&self, machine: &Place) -> impl DoubleEndedIterator<Item = Place> + 'a {
        let array = machine.target_in(self.document, "wildcardTransitions");
        let transitions = array.map(|array| array.targets_in(self.document, "transitions"));
        transitions.unwrap_or_default().into_iter().flatten()
    }

    /// The transitions from any state of a state machine to one of its states.
    pub fn wildcards_to(&self, machine: &Place, state: i32) -> impl DoubleEndedIterator<Item = Place> + 'a {
        let behavior = *self;
        self.wildcards(machine).filter(move |transition| behavior.int(transition, "toStateId") == state)
    }
}

impl Operation<'_> {
    /// Copies a state into its state machine, with the next free id. Its transitions are copied, but not those to it. What it
    /// shares with others stays shared, unless `copy_shared`. Gives the new state.
    pub fn clone_state(&mut self, machine: &Place, state: &Place, name: &str, copy_shared: bool) -> Result<Place> {
        let states = self.states_for(machine, name)?;
        let mut copier = Copier::new(self.behavior, !copy_shared);
        let copy = copier.copy(&mut self.draft, state)?;
        let new = copier.copy_of(state).ok_or_else(gone)?;
        self.draft.set_field(&new, "name", name)?;
        self.draft.set_field(&new, "stateId", self.behavior.free_state_id(machine))?;
        self.draft.push(&states, copy)?;
        Ok(new)
    }

    /// The list of a state machine for a new state with this name.
    pub(super) fn states_for(&self, machine: &Place, name: &str) -> Result<Place> {
        let Some(states) = self.list(machine, "states") else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_State_Machine", &[]));
        };
        if is_blank(name) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Name", &[]));
        }
        if self.behavior.state_names(machine).any(|(_, other)| other == name) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_State_Exists", &[&name]));
        }
        Ok(states)
    }

    /// Adds a transition to a state, from another one or from any (a wildcard). It is a copy of the last one of the same list, or of
    /// the last wildcard.
    pub fn add_transition(&mut self, machine: &Place, from: Option<&Place>, event: Event, to: i32) -> Result<()> {
        let event = self.event(event)?;
        let (owner, field) = from.map_or((machine, "wildcardTransitions"), |state| (state, "transitions"));
        let transitions = self.transitions_of(owner, field)?;
        let last = transitions.items(self.behavior.document).and_then(|items| items.len().checked_sub(1));
        let template = last.map(|last| transitions.item(last)).or_else(|| self.behavior.wildcards(machine).next_back());
        let mut transition = self.transition_like(template.as_ref(), &transitions, event, to)?;
        if from.is_some() {
            // As all others from a state
            transition.set("flags", 0)?;
        }
        self.draft.push(&transitions, transition)?;
        Ok(())
    }

    /// The list of transitions of a state or state machine, which is made when there is none.
    pub(super) fn transitions_of(&mut self, owner: &Place, field: &str) -> Result<Place> {
        let array = match self.record(owner).and_then(|owner| owner.pointer(field).ok().flatten()) {
            Some(array) => array,
            None => {
                let Some(array) = self.object_for(owner, field) else {
                    return Err(self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&"TransitionInfoArray"]));
                };
                self.draft.set_field(owner, field, array)?;
                array
            }
        };
        let list = self.list(&array.into(), "transitions");
        list.ok_or_else(|| self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&"TransitionInfo"]))
    }

    /// A copy of a transition for another event and state. Without one to copy it is as the usual wildcards.
    pub(super) fn transition_like(
        &mut self,
        like: Option<&Place>,
        list: &Place,
        event: i32,
        to: i32,
    ) -> Result<Record> {
        let copy = match like {
            Some(template) => match Copier::new(self.behavior, true).copy(&mut self.draft, template)? {
                sb_havok::Value::Record(copy) => Some(*copy),
                _ => None,
            },
            None => self.entry_for(list),
        };
        let Some(mut transition) = copy else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&"TransitionInfo"]));
        };
        if like.is_none() {
            transition.set("flags", WILDCARD_FLAGS)?;
        }
        transition.set("eventId", event)?;
        transition.set("toStateId", to)?;
        Ok(transition)
    }

    /// Takes one object out of another: its entry in a list, or the field, which becomes null.
    pub fn unlink(&mut self, parent: &Place, child: &Place) -> Result<()> {
        let field = self.behavior.field_of(parent, child);
        let Some(field) = field else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Not_Referenced", &[]));
        };
        match field.split_once(':') {
            Some((list, index)) => {
                let list = parent.field(self.behavior.document, list).ok_or_else(gone)?;
                self.draft.remove(&list, index.parse().map_err(|_| gone())?)
            }
            // A record that is part of its parent can't be taken out. C# makes it null, which it can't save
            None if child.as_object().is_none() => Err(self.refuse("HAVOK_BehaviorActions_Error_Not_Referenced", &[])),
            None => self.draft.set_field(parent, &field, None::<sb_havok::ObjectId>),
        }
    }
}
