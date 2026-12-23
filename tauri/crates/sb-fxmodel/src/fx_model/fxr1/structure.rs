//! Changes of what an effect consists of. The items that stay keep their ids.
//!
//! None of them gives what undoes it: as in C#, that is the whole file from before.

use super::index::{is_call, states_of, Item};
use super::part::Fxr1Part;
use super::values::nodes_of;
use super::{no_such_item, Fxr1Effect};
use crate::fx_model::ItemId;
use sb_fx::fxr1::{ContainerId, Node, NodeId, ObjectId, State, StateId};
use sb_io::{Error, Result};

/// The changes of the structure. They fail, and change nothing, if there is no such item or it can't be changed so.
impl Fxr1Effect {
    /// The root that a state is in, and its index there.
    fn state_place(&self, id: ItemId) -> Result<(StateId, NodeId, usize)> {
        let Some(Item::State(state)) = self.index.item(id) else { return Err(no_such_item()) };
        match self.index.parent(id) {
            Some((Item::Node(root), index)) => Ok((state, root, index)),
            _ => Err(no_such_item()),
        }
    }

    fn states_mut(&mut self, root: NodeId) -> Result<&mut Vec<StateId>> {
        match self.file.nodes.get_mut(root) {
            Some(Node::EffectCreateNode133 { states, .. }) => Ok(states),
            _ => Err(no_such_item()),
        }
    }

    fn state_mut(&mut self, id: ItemId) -> Result<&mut State> {
        let Some(Item::State(state)) = self.index.item(id) else { return Err(no_such_item()) };
        self.file.states.get_mut(state).ok_or_else(no_such_item)
    }

    /// Finds the items again, and gives the id of a new one.
    fn updated(&mut self, new: Item) -> Result<ItemId> {
        self.update_index();
        self.index.id(new).ok_or_else(no_such_item)
    }

    // ---- States ----

    /// Adds an empty state at the end of those of a root. Nothing leads to it yet.
    pub fn add_state(&mut self, root: ItemId) -> Result<ItemId> {
        let Some(Item::Node(root)) = self.index.item(root) else { return Err(no_such_item()) };
        states_of(&self.file, root).ok_or_else(no_such_item)?;
        let state = self.file.states.push(State::default());
        self.states_mut(root)?.push(state);
        self.updated(Item::State(state))
    }

    /// Adds a copy of a state after it. The exits still lead to the same states.
    pub fn duplicate_state(&mut self, id: ItemId) -> Result<ItemId> {
        let (state, root, index) = self.state_place(id)?;
        let Some(ObjectId::State(copy)) = self.add_copy(ObjectId::State(state)) else { return Err(no_such_item()) };
        self.states_mut(root)?.insert(index + 1, copy);
        self.updated(Item::State(copy))
    }

    /// How many exits of its root lead to a state. They would end the effect without it.
    pub fn exits_into(&self, id: ItemId) -> Result<usize> {
        let (state, root, _) = self.state_place(id)?;
        let states = states_of(&self.file, root).into_iter().flatten().filter_map(|&id| self.file.states.get(id));
        let exits = states.flat_map(|state| &state.transitions).filter_map(|&id| self.file.transitions.get(id));
        Ok(exits.filter(|exit| exit.target_state == Some(state)).count())
    }

    /// Removes a state. The exits that lead to it end the effect instead. The last one of a root can't be removed.
    pub fn remove_state(&mut self, id: ItemId) -> Result<()> {
        let (state, root, index) = self.state_place(id)?;
        let states = self.states_mut(root)?;
        if states.len() == 1 {
            return Err(Error::invalid_operation("The only state can't be removed"));
        }
        states.remove(index);
        let states = if states.contains(&state) { Vec::new() } else { states.clone() };
        let exits = states.into_iter().filter_map(|id| self.file.states.get(id));
        let exits: Vec<_> = exits.flat_map(|state| state.transitions.clone()).collect();
        for exit in exits {
            if let Some(exit) = self.file.transitions.get_mut(exit).filter(|exit| exit.target_state == Some(state)) {
                exit.target_state = None;
            }
        }
        self.update_index();
        // C# leaves the exits of other roots as they are, and can't save the effect then
        if self.index.id(Item::State(state)).is_none() {
            for (_, exit) in self.file.transitions.iter_mut().filter(|(_, exit)| exit.target_state == Some(state)) {
                exit.target_state = None;
            }
        }
        Ok(())
    }

    /// Two states of the same root change places. The effect starts in the first one.
    pub fn swap_states(&mut self, a: ItemId, b: ItemId) -> Result<()> {
        let ((_, root, a), (_, other, b)) = (self.state_place(a)?, self.state_place(b)?);
        if root != other {
            return Err(Error::invalid_operation("The states are of two effects"));
        }
        self.states_mut(root)?.swap(a, b);
        self.update_index();
        Ok(())
    }

    // ---- Copies ----

    /// A copy of an action, a call or an exit. None for other items.
    pub fn copy_item(&self, id: ItemId) -> Option<Fxr1Part> {
        match self.index.item(id)? {
            item @ (Item::Action(_) | Item::Call(_) | Item::Exit(_)) => Fxr1Part::new(&self.file, item.object()),
            _ => None,
        }
    }

    fn add_copy(&mut self, object: ObjectId) -> Option<ObjectId> {
        Fxr1Part::with_targets(&self.file, object)?.add_to(&mut self.file)
    }

    fn add_part(&mut self, part: &Fxr1Part) -> Result<ObjectId> {
        if !part.fits(&self.file) {
            return Err(Error::invalid_operation("The copy is from an effect of another game"));
        }
        part.add_to(&mut self.file).ok_or_else(no_such_item)
    }

    // ---- Exits ----

    /// Adds an exit to a state, at the end if there are fewer than the index.
    pub fn insert_exit(&mut self, state: ItemId, index: usize, exit: &Fxr1Part) -> Result<ItemId> {
        self.state_mut(state)?;
        let ObjectId::Transition(_) = exit.object() else { return Err(wrong_part()) };
        let ObjectId::Transition(exit) = self.add_part(exit)? else { return Err(wrong_part()) };
        let exits = &mut self.state_mut(state)?.transitions;
        exits.insert(index.min(exits.len()), exit);
        self.updated(Item::Exit(exit))
    }

    /// Adds a copy of an exit after it, which leads to the same state.
    pub fn duplicate_exit(&mut self, id: ItemId) -> Result<ItemId> {
        let (state, index) = self.exit_place(id)?;
        let exit = self.exit_id(id).ok_or_else(no_such_item)?;
        let Some(ObjectId::Transition(copy)) = self.add_copy(ObjectId::Transition(exit)) else {
            return Err(no_such_item());
        };
        self.state_mut(state)?.transitions.insert(index + 1, copy);
        self.updated(Item::Exit(copy))
    }

    pub fn remove_exit(&mut self, id: ItemId) -> Result<()> {
        let (state, index) = self.exit_place(id)?;
        self.state_mut(state)?.transitions.remove(index);
        self.update_index();
        Ok(())
    }

    fn exit_place(&self, id: ItemId) -> Result<(ItemId, usize)> {
        self.exit_id(id).ok_or_else(no_such_item)?;
        let place = self.index.place(id).ok_or_else(no_such_item)?;
        Ok((place.parent.ok_or_else(no_such_item)?, place.index))
    }

    // ---- Actions and calls ----

    /// Adds an action to a state, at the end if there are fewer than the index.
    pub fn insert_action(&mut self, state: ItemId, index: usize, action: &Fxr1Part) -> Result<ItemId> {
        self.state_mut(state)?;
        let ObjectId::Action(_) = action.object() else { return Err(wrong_part()) };
        let ObjectId::Action(action) = self.add_part(action)? else { return Err(wrong_part()) };
        let actions = &mut self.state_mut(state)?.actions;
        actions.insert(index.min(actions.len()), action);
        self.updated(Item::Action(action))
    }

    /// Adds a call to those of an action whose values are only calls, at the end if there are fewer than the index.
    pub fn insert_call(&mut self, action: ItemId, index: usize, call: &Fxr1Part) -> Result<ItemId> {
        let list = self.call_list(action)?;
        let ObjectId::Node(_) = call.object() else { return Err(wrong_part()) };
        let ObjectId::Node(call) = self.add_part(call)? else { return Err(wrong_part()) };
        let nodes = self.nodes_mut(list)?;
        nodes.insert(index.min(nodes.len()), Some(call));
        self.updated(Item::Call(call))
    }

    /// Whether the values of an action are only calls. They can be added, removed and moved then, while the number of
    /// values is fixed otherwise.
    pub fn is_call_list(&self, action: ItemId) -> bool {
        self.call_list(action).is_ok()
    }

    fn call_list(&self, action: ItemId) -> Result<ContainerId> {
        let container = self.index.item(action).and_then(|item| self.node_action(item)).and_then(|a| a.container);
        let nodes = nodes_of(&self.file, container);
        let is_list = !nodes.is_empty() && nodes.iter().all(|id| id.is_some_and(|id| is_call(&self.file, id)));
        let fixed = || Error::invalid_operation("The action has a fixed number of values");
        container.filter(|_| is_list).ok_or_else(fixed)
    }

    fn nodes_mut(&mut self, container: ContainerId) -> Result<&mut Vec<Option<NodeId>>> {
        self.file.containers.get_mut(container).map(|container| &mut container.nodes).ok_or_else(no_such_item)
    }

    /// Adds a copy of one of the calls of an action after it.
    pub fn duplicate_call(&mut self, action: ItemId, index: usize) -> Result<ItemId> {
        let list = self.call_list(action)?;
        let node = nodes_of(&self.file, Some(list)).get(index).copied().flatten().ok_or_else(no_such_item)?;
        let Some(ObjectId::Node(copy)) = self.add_copy(ObjectId::Node(node)) else { return Err(no_such_item()) };
        self.nodes_mut(list)?.insert(index + 1, Some(copy));
        self.updated(Item::Call(copy))
    }

    /// Removes one of the calls of an action. The only one can't be removed.
    pub fn remove_call(&mut self, action: ItemId, index: usize) -> Result<()> {
        let list = self.call_list(action)?;
        let nodes = self.nodes_mut(list)?;
        if index >= nodes.len() {
            return Err(no_such_item());
        }
        if nodes.len() == 1 {
            return Err(Error::invalid_operation("The only call can't be removed"));
        }
        nodes.remove(index);
        self.update_index();
        Ok(())
    }

    /// Moves one of the calls of an action to another index, at most that of the last one.
    pub fn move_call(&mut self, action: ItemId, from: usize, to: usize) -> Result<()> {
        let list = self.call_list(action)?;
        move_item(self.nodes_mut(list)?, from, to)?;
        self.update_index();
        Ok(())
    }

    // These also take a call, which is changed where `place` says that it is. If it can be in several places, the
    // functions above are for the others.

    /// Adds a copy of an action after it.
    pub fn duplicate_action(&mut self, id: ItemId) -> Result<ItemId> {
        let (parent, index) = self.action_place(id)?;
        let Some(Item::Action(action)) = self.index.item(id) else { return self.duplicate_call(parent, index) };
        let Some(ObjectId::Action(copy)) = self.add_copy(ObjectId::Action(action)) else { return Err(no_such_item()) };
        self.state_mut(parent)?.actions.insert(index + 1, copy);
        self.updated(Item::Action(copy))
    }

    pub fn remove_action(&mut self, id: ItemId) -> Result<()> {
        let (parent, index) = self.action_place(id)?;
        let Some(Item::Action(_)) = self.index.item(id) else { return self.remove_call(parent, index) };
        self.state_mut(parent)?.actions.remove(index);
        self.update_index();
        Ok(())
    }

    /// Moves an action to another index in its state, at most that of the last one.
    pub fn move_action(&mut self, id: ItemId, to: usize) -> Result<()> {
        let (parent, index) = self.action_place(id)?;
        let Some(Item::Action(_)) = self.index.item(id) else { return self.move_call(parent, index, to) };
        move_item(&mut self.state_mut(parent)?.actions, index, to)?;
        self.update_index();
        Ok(())
    }

    /// The state or action that an action or call is in, and its index there.
    fn action_place(&self, id: ItemId) -> Result<(ItemId, usize)> {
        let place = self.index.place(id).ok_or_else(no_such_item)?;
        match self.index.item(id) {
            Some(Item::Action(_) | Item::Call(_)) => Ok((place.parent.ok_or_else(no_such_item)?, place.index)),
            Some(Item::Container(_) | Item::Data(_) | Item::Modifier(_)) => {
                Err(Error::invalid_operation("This is always there"))
            }
            _ => Err(no_such_item()),
        }
    }
}

fn wrong_part() -> Error {
    Error::invalid_operation("This can't be put there")
}

fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) -> Result<()> {
    if from >= items.len() {
        return Err(no_such_item());
    }
    let item = items.remove(from);
    items.insert(to.min(items.len()), item);
    Ok(())
}
