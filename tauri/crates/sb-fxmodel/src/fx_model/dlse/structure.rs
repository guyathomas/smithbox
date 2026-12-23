//! Changes of what an effect consists of. The items that stay keep their ids.
//!
//! None of them gives what undoes it: as in C#, that is the whole file from before.

use super::describe::Found;
use super::ids::{ActionIds, ListKind, StateIds};
use super::values::describe_type;
use super::{convert, no_such_item, walk, DlseEffect};
use crate::fx_model::effect::no_such_value;
use crate::fx_model::{FxFileType, FxItemKind, ItemId};
use sb_fx::ffxdlse::{Action, FfxDlse, FxEffect as Effect, Param, ParamBody, ParamList, State, StreamFormat, Trigger};
use sb_io::{Error, Result, SoulsFile};

/// The changes of the structure. They fail, and change nothing, if there is no such item or it can't be changed so.
impl DlseEffect {
    fn states_mut(&mut self, effect: usize) -> Result<(&mut Vec<State>, &mut Vec<StateIds>)> {
        let states = walk::effects_mut(&mut self.file.effect).into_iter().nth(effect).ok_or_else(no_such_item)?;
        let ids = self.ids.get_mut(effect).ok_or_else(no_such_item)?;
        Ok((&mut states.state_map.states, &mut ids.states))
    }

    /// The index of a state's effect in the file, and its own in the effect.
    pub(super) fn state_index(&self, id: ItemId) -> Result<(usize, usize)> {
        let place = self.place_of(id, FxItemKind::State).ok_or_else(no_such_item)?;
        let effect = place.parent.and_then(|root| self.place(root)).ok_or_else(no_such_item)?;
        Ok((effect.index, place.index))
    }

    fn state_mut(&mut self, id: ItemId) -> Result<(&mut State, &mut StateIds)> {
        let (effect, index) = self.state_index(id)?;
        let (states, ids) = self.states_mut(effect)?;
        Ok((states.get_mut(index).ok_or_else(no_such_item)?, ids.get_mut(index).ok_or_else(no_such_item)?))
    }

    pub(super) fn find_exit_mut(&mut self, id: ItemId) -> Option<&mut Trigger> {
        let place = self.place_of(id, FxItemKind::Exit)?;
        self.state_mut(place.parent?).ok()?.0.triggers.get_mut(place.index)
    }

    // ---- States ----

    /// Adds an empty state at the end of the effect with this root. Nothing leads to it yet.
    pub fn add_state(&mut self, root: ItemId) -> Result<ItemId> {
        let effect = self.place_of(root, FxItemKind::Node).ok_or_else(no_such_item)?.index;
        let state = State::default();
        let ids = StateIds::new(&state, &mut self.next_ids);
        let id = ids.id;
        let (states, all_ids) = self.states_mut(effect)?;
        states.push(state);
        all_ids.push(ids);
        self.update_places();
        Ok(id)
    }

    /// Adds a copy of a state after it. The exits still lead to the same states.
    pub fn duplicate_state(&mut self, id: ItemId) -> Result<ItemId> {
        let (effect, index) = self.state_index(id)?;
        let copy_index = index + 1;
        let mut copy = self.find_state(id).ok_or_else(no_such_item)?.0.clone();
        let ids = StateIds::new(&copy, &mut self.next_ids);
        let id = ids.id;
        let (states, all_ids) = self.states_mut(effect)?;
        for exit in states.iter_mut().chain([&mut copy]).flat_map(|state| &mut state.triggers) {
            if exit.state_index >= copy_index as i32 {
                exit.state_index = exit.state_index.wrapping_add(1);
            }
        }
        states.insert(copy_index, copy);
        all_ids.insert(copy_index, ids);
        self.update_places();
        Ok(id)
    }

    /// How many exits lead to a state. They would end the effect without it.
    pub fn exits_into(&self, id: ItemId) -> Result<usize> {
        let (effect, index) = self.state_index(id)?;
        let effect = self.find_effect(effect).ok_or_else(no_such_item)?.0.effect;
        let exits = effect.state_map.states.iter().flat_map(|state| &state.triggers);
        Ok(exits.filter(|exit| exit.state_index == index as i32).count())
    }

    /// Removes a state. The exits that lead to it end the effect instead. The last one can't be removed.
    pub fn remove_state(&mut self, id: ItemId) -> Result<()> {
        let (effect, index) = self.state_index(id)?;
        let (states, ids) = self.states_mut(effect)?;
        if states.len() == 1 {
            return Err(Error::invalid_operation("The only state can't be removed"));
        }
        states.remove(index);
        ids.remove(index);
        let index = index as i32;
        for exit in states.iter_mut().flat_map(|state| &mut state.triggers) {
            if exit.state_index == index {
                exit.state_index = -1;
            } else if exit.state_index > index {
                exit.state_index -= 1;
            }
        }
        self.update_places();
        Ok(())
    }

    /// Two states of the same effect change places. The effect starts in the first one.
    pub fn swap_states(&mut self, a: ItemId, b: ItemId) -> Result<()> {
        let ((effect, a), (other, b)) = (self.state_index(a)?, self.state_index(b)?);
        if effect != other {
            return Err(Error::invalid_operation("The states are of two effects"));
        }
        let (states, ids) = self.states_mut(effect)?;
        states.swap(a, b);
        ids.swap(a, b);
        for exit in states.iter_mut().flat_map(|state| &mut state.triggers) {
            exit.state_index = match usize::try_from(exit.state_index) {
                Ok(target) if target == a => b as i32,
                Ok(target) if target == b => a as i32,
                _ => exit.state_index,
            };
        }
        self.update_places();
        Ok(())
    }

    /// Takes a new item out again if there are too many levels now for a file.
    fn keep_if_storable(&mut self, id: ItemId, remove: fn(&mut Self, ItemId) -> Result<()>) -> Result<ItemId> {
        match self.file.to_bytes() {
            Ok(_) => Ok(id),
            Err(error) => remove(self, id).and(Err(error)),
        }
    }

    // ---- Exits ----

    /// Adds an exit to a state, at the end if there are fewer than the index.
    pub fn insert_exit(&mut self, state: ItemId, index: usize, exit: Trigger) -> Result<ItemId> {
        let exit = stored(self.file.format, State { triggers: vec![exit], ..State::default() })?.triggers.pop();
        let id = self.next_ids.fresh();
        let (state, ids) = self.state_mut(state)?;
        let index = index.min(state.triggers.len());
        state.triggers.insert(index, exit.ok_or_else(no_such_item)?);
        ids.exits.insert(index, id);
        self.update_places();
        self.keep_if_storable(id, Self::remove_exit)
    }

    /// Adds a copy of an exit after it.
    pub fn duplicate_exit(&mut self, id: ItemId) -> Result<ItemId> {
        let place = self.place_of(id, FxItemKind::Exit).ok_or_else(no_such_item)?;
        let copy = self.find_exit(id).ok_or_else(no_such_item)?.clone();
        self.insert_exit(place.parent.ok_or_else(no_such_item)?, place.index + 1, copy)
    }

    pub fn remove_exit(&mut self, id: ItemId) -> Result<()> {
        let place = self.place_of(id, FxItemKind::Exit).ok_or_else(no_such_item)?;
        let (state, ids) = self.state_mut(place.parent.ok_or_else(no_such_item)?)?;
        state.triggers.remove(place.index);
        ids.exits.remove(place.index);
        self.update_places();
        Ok(())
    }

    // ---- Actions and calls ----

    /// Adds an action to a state, at the end if there are fewer than the index.
    pub fn insert_action(&mut self, state: ItemId, index: usize, action: Action) -> Result<ItemId> {
        let action = stored(self.file.format, State { actions: vec![action], ..State::default() })?.actions.pop();
        let action = action.ok_or_else(no_such_item)?;
        let new_ids = ActionIds::new(&action.param_list, &mut self.next_ids);
        let id = new_ids.id;
        let (state, ids) = self.state_mut(state)?;
        let index = index.min(state.actions.len());
        state.actions.insert(index, action);
        ids.actions.insert(index, new_ids);
        self.update_places();
        self.keep_if_storable(id, Self::remove_action)
    }

    /// Adds a call to those of an action whose values are only calls, at the end if there are fewer than the index.
    pub fn insert_call(&mut self, action: ItemId, index: usize, call: Param) -> Result<ItemId> {
        let holder = State { actions: vec![Action::new(0, vec![call])], ..State::default() };
        let call =
            stored(self.file.format, holder)?.actions.pop().and_then(|mut action| action.param_list.params.pop());
        let call = call.filter(is_call).ok_or_else(|| Error::invalid_operation("Only calls can be added"))?;
        let new_ids = ActionIds::of_param(&call, &mut self.next_ids).ok_or_else(no_such_item)?;
        let id = new_ids.id;
        let (list, ids) = self.find_calls_mut(action)?;
        let index = index.min(list.params.len());
        list.params.insert(index, call);
        ids.calls.insert(index, Some(new_ids));
        self.update_places();
        self.keep_if_storable(id, Self::remove_action)
    }

    /// Whether the values of an action, or of a call to one, are only calls. They can be added, removed and moved then,
    /// while the number of values is fixed otherwise, as it is for an effect and what it is called with.
    pub fn is_call_list(&self, action: ItemId) -> bool {
        self.find_action(action).is_some_and(|Found { kind, view, .. }| {
            let params = &view.list.params;
            matches!(kind, ListKind::Action(_)) && !params.is_empty() && params.iter().all(is_call)
        })
    }

    /// Adds a copy of an action or call after it.
    pub fn duplicate_action(&mut self, id: ItemId) -> Result<ItemId> {
        let (parent, index) = self.action_place(id)?;
        if let Some((state, _)) = self.find_state(parent) {
            let copy = state.actions.get(index).ok_or_else(no_such_item)?.clone();
            return self.insert_action(parent, index + 1, copy);
        }
        let list = self.find_action(parent).ok_or_else(no_such_item)?.view.list;
        let copy = list.params.get(index).ok_or_else(no_such_item)?.clone();
        self.insert_call(parent, index + 1, copy)
    }

    /// Removes an action of a state, or a call that isn't the only one of its list.
    pub fn remove_action(&mut self, id: ItemId) -> Result<()> {
        let (parent, index) = self.action_place(id)?;
        if let Ok((state, ids)) = self.state_mut(parent) {
            state.actions.remove(index);
            ids.actions.remove(index);
        } else {
            let (list, ids) = self.find_calls_mut(parent)?;
            if list.params.len() == 1 {
                return Err(Error::invalid_operation("The only call can't be removed"));
            }
            list.params.remove(index);
            ids.calls.remove(index);
        }
        self.update_places();
        Ok(())
    }

    /// Moves an action or call to another index in its list, at most that of the last one.
    pub fn move_action(&mut self, id: ItemId, to: usize) -> Result<()> {
        let (parent, index) = self.action_place(id)?;
        if let Ok((state, ids)) = self.state_mut(parent) {
            move_item(&mut state.actions, index, to);
            move_item(&mut ids.actions, index, to);
        } else {
            let (list, ids) = self.find_calls_mut(parent)?;
            move_item(&mut list.params, index, to);
            move_item(&mut ids.calls, index, to);
        }
        self.update_places();
        Ok(())
    }

    fn action_place(&self, id: ItemId) -> Result<(ItemId, usize)> {
        let place = self.place_of(id, FxItemKind::Action).ok_or_else(no_such_item)?;
        let parent = place.parent.ok_or_else(no_such_item)?;
        if self.place_of(parent, FxItemKind::Node).is_some() {
            return Err(Error::invalid_operation("An effect always has its own two lists"));
        }
        Ok((parent, place.index))
    }

    fn find_calls_mut(&mut self, action: ItemId) -> Result<(&mut ParamList, &mut ActionIds)> {
        if !self.is_call_list(action) {
            return Err(Error::invalid_operation("The action has a fixed number of values"));
        }
        self.find_list_mut(action).ok_or_else(no_such_item)
    }

    // ---- Types of values ----

    /// The type of a value, and those that the game has in its place and that it can be changed to.
    pub fn type_choices(&self, action: ItemId, index: usize) -> Vec<FxFileType> {
        let Some(action) = self.find_action(action) else { return Vec::new() };
        let Some(param) = action.view.list.params.get(index) else { return Vec::new() };
        let types = action.view.param_def(index).map_or(&[][..], |def| &def.types);
        let is_choice = |&&t: &&i32| t == param.file_type() || convert::can_change_type(param, t, self.file.format);
        types.iter().filter(is_choice).map(|&t| describe_type(&self.schema, t, self.game)).collect()
    }

    /// Whether a value can be changed to a type, which has to be of the same kind (int, float or colour) and stored in
    /// another way.
    pub fn can_change_type(&self, action: ItemId, index: usize, file_type: i32) -> bool {
        let param = self.find_action(action).and_then(|action| action.view.list.params.get(index));
        param.is_some_and(|param| convert::can_change_type(param, file_type, self.file.format))
    }

    /// Changes the type of a value. A constant becomes a key at 0 and a sequence the value of its first key. Between
    /// sequences the keys stay, but not the tangents.
    pub fn change_type(&mut self, action: ItemId, index: usize, file_type: i32) -> Result<()> {
        let format = self.file.format;
        let (list, _) = self.find_list_mut(action).ok_or_else(no_such_item)?;
        let param = list.params.get_mut(index).ok_or_else(no_such_value)?;
        *param = convert::change_type(param, file_type, format)?;
        Ok(())
    }
}

/// What has been written and read back, so that all of it can be in a file of the format, and has its versions and types.
fn stored(format: StreamFormat, state: State) -> Result<State> {
    let mut effect = Effect::default();
    effect.state_map.states.push(state);
    // Asserts are ignored, since what it was copied from may have been opened so
    let file = FfxDlse::from_bytes_with(&FfxDlse { format, effect }.to_bytes()?, true)?;
    file.effect.state_map.states.into_iter().next().ok_or_else(no_such_item)
}

/// Without those that are wrapped.
fn is_call(param: &Param) -> bool {
    matches!(param.body, ParamBody::Param37 { .. } | ParamBody::Param38 { .. })
}

fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) {
    let item = items.remove(from);
    items.insert(to.min(items.len()), item);
}
