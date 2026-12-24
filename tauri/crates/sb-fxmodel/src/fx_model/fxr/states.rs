//! Changes of the states. What refers to a state by its index, which are the exits and the config each node uses in it,
//! still refers to the same state afterwards.

use super::change::Step;
use super::places::StateIds;
use super::{no_such_item, FxrChange, FxrEffect, STATE_MAP_ACTION};
use crate::fx_model::{FxItemKind, ItemId};
use sb_fx::fxr3::{FxrNode, FxrState, FxrStateCondition};
use sb_io::{Error, Result};
use std::cmp::Ordering;

/// The states, and all that refers to them by index.
#[derive(Debug, Clone)]
pub(super) struct StatesRecord {
    states: Vec<FxrState>,
    ids: Vec<StateIds>,
    /// By action.
    maps: Vec<(ItemId, Vec<i32>)>,
}

impl FxrEffect {
    fn record_states(&self) -> StatesRecord {
        let maps = self.all_nodes().filter_map(|(node, ids)| {
            let index = state_map_index(node)?;
            Some((*ids.actions.get(index)?, node.actions.get(index)?.section10s.first()?.clone()))
        });
        StatesRecord { maps: maps.collect(), states: self.fxr.states.clone(), ids: self.states.clone() }
    }

    pub(super) fn restore_states(&mut self, record: StatesRecord) -> Result<StatesRecord> {
        let undo = self.record_states();
        if record.maps.iter().any(|(action, _)| self.action(*action).is_none_or(|a| a.section10s.is_empty())) {
            return Err(no_such_item());
        }
        for (action, map) in record.maps {
            if let Some(list) = self.action_mut(action).and_then(|action| action.section10s.first_mut()) {
                *list = map;
            }
        }
        (self.fxr.states, self.states) = (record.states, record.ids);
        self.update_places();
        Ok(undo)
    }

    /// Changes the states, and gives what undoes that.
    fn edit_states<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> (T, FxrChange) {
        let before = self.record_states();
        let result = change(self);
        self.update_places();
        (result, FxrChange::new(Step::States(before)))
    }

    fn state_index(&self, id: ItemId) -> Result<usize> {
        self.place_of(id, FxItemKind::State).map(|place| place.index).ok_or_else(no_such_item)
    }

    fn change_targets(&mut self, new_index: impl Fn(i32) -> i32) {
        for exit in self.fxr.states.iter_mut().flat_map(|state| &mut state.conditions) {
            exit.target_state = new_index(exit.target_state);
        }
    }

    fn change_maps(&mut self, mut change: impl FnMut(&mut Vec<i32>)) {
        self.fxr.root.walk_mut(&mut |node| {
            let map = state_map_index(node).and_then(|index| node.actions.get_mut(index)?.section10s.first_mut());
            map.into_iter().for_each(&mut change);
        });
    }

    /// Adds a state that nothing leads to yet, at the end if there are fewer than the index. Its own exits are taken as
    /// numbered after that. Each node uses the config in it that it uses in the first state.
    pub fn insert_state(&mut self, index: usize, state: FxrState) -> (ItemId, FxrChange) {
        let count = self.fxr.states.len();
        let index = index.min(count);
        let ids = StateIds::new(&state, &mut self.ids);
        let id = ids.id;
        let ((), undo) = self.edit_states(|effect| {
            effect.change_targets(|target| if target >= index as i32 { target.saturating_add(1) } else { target });
            effect.change_maps(|map| {
                // A missing entry already means the same as the first
                let needs_entry = if index == count { map.len() == index } else { map.len() > index };
                if needs_entry {
                    map.insert(index, map.first().copied().unwrap_or(0));
                }
            });
            effect.fxr.states.insert(index, state);
            effect.states.insert(index, ids);
        });
        (id, undo)
    }

    /// Adds an empty state at the end.
    pub fn add_state(&mut self) -> (ItemId, FxrChange) {
        self.insert_state(self.fxr.states.len(), FxrState::default())
    }

    /// Adds a copy of a state after it, which uses the same configs.
    pub fn duplicate_state(&mut self, id: ItemId) -> Result<(ItemId, FxrChange)> {
        let index = self.state_index(id)?;
        let copy_index = index + 1;
        Ok(self.edit_states(|effect| {
            effect.change_targets(|target| if target >= copy_index as i32 { target.saturating_add(1) } else { target });
            effect.change_maps(|map| {
                if let Some(&config) = map.get(index) {
                    map.insert(copy_index, config);
                }
            });
            let copy = effect.fxr.states[index].as_new();
            let ids = StateIds::new(&copy, &mut effect.ids);
            let id = ids.id;
            effect.fxr.states.insert(copy_index, copy);
            effect.states.insert(copy_index, ids);
            id
        }))
    }

    /// Removes a state. The exits that lead to it end the effect instead. The last one can't be removed.
    pub fn remove_state(&mut self, id: ItemId) -> Result<FxrChange> {
        let index = self.state_index(id)?;
        if self.fxr.states.len() == 1 {
            return Err(Error::invalid_operation("The only state can't be removed"));
        }
        let ((), undo) = self.edit_states(|effect| {
            effect.fxr.states.remove(index);
            effect.states.remove(index);
            effect.change_targets(|target| match target.cmp(&(index as i32)) {
                Ordering::Less => target,
                Ordering::Equal => -1,
                Ordering::Greater => target - 1,
            });
            effect.change_maps(|map| {
                if map.len() > index {
                    map.remove(index);
                }
            });
        });
        Ok(undo)
    }

    /// Two states change places. The effect starts in the first one.
    pub fn swap_states(&mut self, a: ItemId, b: ItemId) -> Result<FxrChange> {
        let (a, b) = (self.state_index(a)?, self.state_index(b)?);
        let ((), undo) = self.edit_states(|effect| {
            effect.fxr.states.swap(a, b);
            effect.states.swap(a, b);
            effect.change_targets(|target| match usize::try_from(target) {
                Ok(target) if target == a => b as i32,
                Ok(target) if target == b => a as i32,
                _ => target,
            });
            effect.change_maps(|map| {
                let Some(&first) = map.first().filter(|_| a != b) else { return };
                let count = map.len().max(a.max(b) + 1);
                map.resize(count, first);
                map.swap(a, b);
            });
        });
        Ok(undo)
    }

    /// Gives a state the exits of another one, which can be from another effect. It keeps its place and its id, but its
    /// exits are new.
    pub fn replace_state(&mut self, id: ItemId, contents: &FxrState) -> Result<FxrChange> {
        let index = self.state_index(id)?;
        let state = contents.as_new();
        let ids = StateIds { id, ..StateIds::new(&state, &mut self.ids) };
        let ((), undo) = self.edit_states(|effect| {
            effect.fxr.states[index] = state;
            effect.states[index] = ids;
        });
        Ok(undo)
    }

    /// Adds an exit to a state, at the end if there are fewer than the index. The first one that is met is taken.
    pub fn insert_exit(&mut self, state: ItemId, index: usize, exit: FxrStateCondition) -> Result<(ItemId, FxrChange)> {
        let state = self.state_index(state)?;
        let id = self.ids.fresh();
        let ((), undo) = self.edit_states(|effect| {
            let exits = &mut effect.fxr.states[state].conditions;
            let index = index.min(exits.len());
            exits.insert(index, exit);
            effect.states[state].exits.insert(index, id);
        });
        Ok((id, undo))
    }

    pub fn remove_exit(&mut self, id: ItemId) -> Result<FxrChange> {
        let (state, index) = self.exit_place(id)?;
        let ((), undo) = self.edit_states(|effect| {
            effect.fxr.states[state].conditions.remove(index);
            effect.states[state].exits.remove(index);
        });
        Ok(undo)
    }

    /// Moves an exit to another index in its state, at most that of the last one.
    pub fn move_exit(&mut self, id: ItemId, to: usize) -> Result<FxrChange> {
        let (state, index) = self.exit_place(id)?;
        let ((), undo) = self.edit_states(|effect| {
            let exits = &mut effect.fxr.states[state].conditions;
            let exit = exits.remove(index);
            let to = to.min(exits.len());
            exits.insert(to, exit);
            let ids = &mut effect.states[state].exits;
            ids.remove(index);
            ids.insert(to, id);
        });
        Ok(undo)
    }

    fn exit_place(&self, id: ItemId) -> Result<(usize, usize)> {
        let place = self.place_of(id, FxItemKind::Exit).ok_or_else(no_such_item)?;
        Ok((self.state_index(place.parent.ok_or_else(no_such_item)?)?, place.index))
    }

    /// Changes or replaces an exit. It stays as it is if the function fails.
    pub fn edit_exit(
        &mut self,
        id: ItemId,
        change: impl FnOnce(&mut FxrStateCondition) -> Result<()>,
    ) -> Result<FxrChange> {
        let before = self.take_snapshot(id).ok_or_else(no_such_item)?;
        let mut exit = self.exit(id).ok_or_else(no_such_item)?.clone();
        change(&mut exit)?;
        *self.exit_mut(id).ok_or_else(no_such_item)? = exit;
        Ok(FxrChange::new(Step::Contents(before)))
    }
}

fn state_map_index(node: &FxrNode) -> Option<usize> {
    node.actions.iter().position(|action| action.r#type == STATE_MAP_ACTION && !action.section10s.is_empty())
}
