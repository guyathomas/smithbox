//! Changing an [`EsdModel`], and taking the change back.

use std::collections::HashMap;
use std::ops::Deref;
use std::sync::Arc;

use super::model::{
    Block, Command, CommandId, Condition, ConditionId, EsdModel, Header, Machine, Machines, NewId, State, StateId,
};

/// A change that is being made. It notes what each object was before, so what is done with it can be any code that reads
/// and changes the model; there is no need to say how to undo it.
pub struct Editing<'a> {
    model: &'a mut EsdModel,
    new_id: &'a mut NewId<'a>,
    step: Step,
}

/// A change that was made: the other version of everything it touched.
#[derive(Debug, Default)]
pub struct Step {
    states: HashMap<StateId, State>,
    conditions: HashMap<ConditionId, Condition>,
    commands: HashMap<CommandId, Command>,
    machines: Option<Machines>,
    header: Option<Header>,
    added: Vec<Block>,
}

impl Step {
    /// Undoes the change, or does it again.
    pub fn swap(&mut self, model: &mut EsdModel) {
        for (id, state) in &mut self.states {
            std::mem::swap(state, &mut model.states[*id]);
        }
        for (id, condition) in &mut self.conditions {
            std::mem::swap(condition, &mut model.conditions[*id]);
        }
        for (id, command) in &mut self.commands {
            std::mem::swap(command, &mut model.commands[*id]);
        }
        if let Some(machines) = &mut self.machines {
            std::mem::swap(machines, &mut model.machines);
        }
        if let Some(header) = &mut self.header {
            std::mem::swap(header, &mut model.header);
        }
    }

    /// The ids of what was changed or added.
    pub fn uids(&self) -> Vec<u32> {
        let states = self.states.keys().map(|id| Block::State(*id));
        let conditions = self.conditions.keys().map(|id| Block::Condition(*id));
        let commands = self.commands.keys().map(|id| Block::Command(*id));
        let mut uids: Vec<_> =
            states.chain(conditions).chain(commands).chain(self.added.iter().copied()).map(Block::uid).collect();
        // What was added can have been changed after that
        uids.sort_unstable();
        uids.dedup();
        uids
    }

    /// The ids of the blocks in the order that a view looks for one to show: what was added, the states first, then what was
    /// changed.
    pub fn to_show(&self) -> Vec<u32> {
        let (mut uids, others): (Vec<_>, Vec<_>) =
            self.added.iter().copied().partition(|block| matches!(block, Block::State(_)));
        uids.extend(others);
        let mut uids: Vec<_> = uids.into_iter().map(Block::uid).collect();
        let changed = self.uids().into_iter().filter(|uid| !uids.contains(uid)).collect::<Vec<_>>();
        uids.extend(changed);
        uids
    }

    /// Nothing that counts was touched.
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
            && self.conditions.is_empty()
            && self.commands.is_empty()
            && self.machines.is_none()
            && self.header.is_none()
    }
}

/// For reading. The objects that were changed are there as they are now.
impl Deref for Editing<'_> {
    type Target = EsdModel;

    fn deref(&self) -> &EsdModel {
        self.model
    }
}

impl<'a> Editing<'a> {
    pub fn new(model: &'a mut EsdModel, new_id: &'a mut NewId<'a>) -> Self {
        Self { model, new_id, step: Step::default() }
    }

    pub fn finish(self) -> Step {
        self.step
    }

    /// Puts everything back.
    pub fn cancel(mut self) {
        self.step.swap(self.model);
    }

    /// It isn't in a machine yet.
    pub fn add_state(&mut self, state: State) -> StateId {
        let id = self.model.states.add((self.new_id)(), state);
        self.step.added.push(Block::State(id));
        id
    }

    /// It isn't in a list yet.
    pub fn add_condition(&mut self, condition: Condition) -> ConditionId {
        let id = self.model.conditions.add((self.new_id)(), condition);
        self.step.added.push(Block::Condition(id));
        id
    }

    /// It isn't in a list yet.
    pub fn add_command(&mut self, command: Command) -> CommandId {
        let id = self.model.commands.add((self.new_id)(), command);
        self.step.added.push(Block::Command(id));
        id
    }

    pub fn state_mut(&mut self, id: StateId) -> &mut State {
        let state = &mut self.model.states[id];
        self.step.states.entry(id).or_insert_with(|| state.clone());
        state
    }

    pub fn condition_mut(&mut self, id: ConditionId) -> &mut Condition {
        let condition = &mut self.model.conditions[id];
        self.step.conditions.entry(id).or_insert_with(|| condition.clone());
        condition
    }

    pub fn command_mut(&mut self, id: CommandId) -> &mut Command {
        let command = &mut self.model.commands[id];
        self.step.commands.entry(id).or_insert_with(|| command.clone());
        command
    }

    /// To add, remove or move machines. The order is that of the file.
    pub fn machines_mut(&mut self) -> &mut Machines {
        self.step.machines.get_or_insert_with(|| self.model.machines.clone());
        &mut self.model.machines
    }

    /// To add, remove or move states. The order is that of the file. `None` when there is no such machine.
    pub fn machine_mut(&mut self, machine: i64) -> Option<&mut Machine> {
        self.machines_mut().get_mut(&machine).map(Arc::make_mut)
    }

    pub fn header_mut(&mut self) -> &mut Header {
        self.step.header.get_or_insert_with(|| self.model.header.clone());
        &mut self.model.header
    }

    pub fn clone_command(&mut self, id: CommandId) -> CommandId {
        self.add_command(self.model.commands[id].clone())
    }

    fn clone_commands(&mut self, ids: &[CommandId]) -> Vec<CommandId> {
        ids.iter().map(|id| self.clone_command(*id)).collect()
    }

    /// With everything it leads to, so the copy shares nothing with the original. What the original shares within itself
    /// the copy does too.
    pub fn clone_condition(&mut self, id: ConditionId) -> ConditionId {
        self.clone_condition_into(id, &mut HashMap::new())
    }

    /// As [`clone_condition`](Self::clone_condition). `copies` is for several that share conditions.
    pub fn clone_condition_into(
        &mut self,
        id: ConditionId,
        copies: &mut HashMap<ConditionId, ConditionId>,
    ) -> ConditionId {
        if let Some(copy) = copies.get(&id) {
            return *copy;
        }
        // Without recursion: a damaged file can nest them as deep as it likes
        let first = self.shallow_copy(id, copies);
        let mut open = vec![id];
        while let Some(id) = open.pop() {
            let from = self.model.conditions[id].subconditions.clone();
            let mut subconditions = Vec::with_capacity(from.len());
            for id in from {
                if !copies.contains_key(&id) {
                    open.push(id);
                }
                subconditions.push(self.shallow_copy(id, copies));
            }
            self.model.conditions[copies[&id]].subconditions = subconditions;
        }
        first
    }

    /// Its subconditions are added later.
    fn shallow_copy(&mut self, id: ConditionId, copies: &mut HashMap<ConditionId, ConditionId>) -> ConditionId {
        if let Some(copy) = copies.get(&id) {
            return *copy;
        }
        let Condition { target, pass, evaluator, .. } = self.model.conditions[id].clone();
        let pass = self.clone_commands(&pass);
        let copy = self.add_condition(Condition { target, pass, evaluator, subconditions: Vec::new() });
        copies.insert(id, copy);
        copy
    }

    /// As [`clone_condition`](Self::clone_condition). It isn't in a machine yet.
    pub fn clone_state(&mut self, id: StateId) -> StateId {
        self.clone_state_into(id, &mut HashMap::new())
    }

    pub fn clone_state_into(&mut self, id: StateId, copies: &mut HashMap<ConditionId, ConditionId>) -> StateId {
        let State { entry, during, exit, conditions } = self.model.states[id].clone();
        let state = State {
            entry: self.clone_commands(&entry),
            during: self.clone_commands(&during),
            exit: self.clone_commands(&exit),
            conditions: conditions.into_iter().map(|id| self.clone_condition_into(id, copies)).collect(),
        };
        self.add_state(state)
    }

    /// Puts a state into a machine, behind another or at the end. Nothing happens when there is no such machine.
    pub fn insert_state(&mut self, machine: i64, id: i64, state: StateId, after: Option<i64>) {
        if let Some(machine) = self.machine_mut(machine) {
            let index = after.and_then(|after| machine.get_index_of(&after)).map_or(machine.len(), |index| index + 1);
            machine.shift_insert(index, id, state);
        }
    }

    pub fn remove_state(&mut self, machine: i64, id: i64) -> Option<StateId> {
        self.machine_mut(machine)?.shift_remove(&id)
    }
}
