//! Edits of whole states and machines (`EsdStructureEdit`). Every transition still leads to a state that exists.
//!
//! What can't be done is refused before anything is changed.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;

use super::edit::Editing;
use super::expr::{Expr, ALWAYS, CALL_DONE, NEVER};
use super::layout::{sub_machine, CommandsOf, SUB_MACHINES, SUB_MACHINE_TOP};
use super::model::{Command, Condition, ConditionId, EsdModel, Machine, State, StateId};

/// Why an edit can't be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refusal {
    NoState,
    NoMachine,
    NoCommand,
    /// It would change nothing. The user needs no message.
    NoChange,
    /// The state doesn't end with a transition that is always taken.
    Branch,
    /// The state doesn't just go on to another one.
    RemoveStep,
    /// The machine starts at the state.
    DeleteStart,
    DeleteLastMachine,
    DeleteCalledMachine,
    /// There can be no more sub-machines.
    MachineRangeFull,
}

impl Refusal {
    /// The localization key of the message. It has no arguments.
    pub fn key(self) -> &'static str {
        match self {
            Self::NoState => "ESD_Edit_No_State",
            Self::NoMachine => "ESD_Edit_No_Machine",
            Self::NoCommand => "ESD_Edit_No_Command",
            Self::NoChange => "ESD_Edit_No_Change",
            Self::Branch => "ESD_Edit_Branch_Refused",
            Self::RemoveStep => "ESD_Edit_Remove_Step_Refused",
            Self::DeleteStart => "ESD_Edit_Delete_Start_Refused",
            Self::DeleteLastMachine => "ESD_Edit_Delete_Last_Machine_Refused",
            Self::DeleteCalledMachine => "ESD_Edit_Delete_Called_Machine_Refused",
            Self::MachineRangeFull => "ESD_Edit_Machine_Range_Full",
        }
    }
}

type Result<T> = std::result::Result<T, Refusal>;

/// A state that was added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewState {
    /// In the game.
    pub id: i64,
    pub state: StateId,
}

/// Adds an empty state behind another. It gets the transitions of that one, and the commands that run while it waits
/// and when it leaves; that one always goes to it. So nothing changes yet for the game.
pub fn insert_after(edit: &mut Editing, machine: i64, after: i64) -> Result<NewState> {
    let (states, state) = find(edit, machine, after)?;
    let id = next_state_id(states);
    let rest = send_on(edit, state, id);
    Ok(add(edit, machine, after, id, rest))
}

/// Adds a state behind another that runs a machine, with 0 for every argument that it reads, and waits until it is
/// done. Then it goes on as the other one did.
pub fn insert_call(edit: &mut Editing, machine: i64, after: i64, callee: i64) -> Result<NewState> {
    let (states, state) = find(edit, machine, after)?;
    let id = next_state_id(states);
    let args = edit.arg_count(edit.machine(callee).ok_or(Refusal::NoMachine)?);
    let callee = i32::try_from(callee).map_err(|_| Refusal::NoMachine)?;
    let call = edit.add_command(Command::new(6, callee, vec![Expr::int(0).encode(); args]));
    let State { conditions, during, exit, .. } = send_on(edit, state, id);
    let done = Condition { subconditions: conditions, evaluator: CALL_DONE.to_vec(), ..Condition::default() };
    let conditions = vec![edit.add_condition(done)];
    Ok(add(edit, machine, after, id, State { entry: vec![call], during, exit, conditions }))
}

/// Adds a transition to a state, before the last one, to a new state that goes where that leads. It is never taken
/// until its test is set.
pub fn add_branch(edit: &mut Editing, machine: i64, state: i64) -> Result<NewState> {
    let join = branch_target(edit, machine, state)?;
    let (states, of) = find(edit, machine, state)?;
    let id = next_state_id(states);
    let on = jump(edit, join, &ALWAYS);
    let branch = jump(edit, id, &NEVER);
    let conditions = &mut edit.state_mut(of).conditions;
    conditions.insert(conditions.len().saturating_sub(1), branch);
    Ok(add(edit, machine, state, id, State { conditions: vec![on], ..State::default() }))
}

/// Where the last transition of a state leads, which must always be taken. So the state decides at once and doesn't
/// wait, and [`add_branch`] works.
pub fn branch_target(model: &EsdModel, machine: i64, state: i64) -> Result<i64> {
    let (_, state) = find(model, machine, state)?;
    let last = model[state].conditions.last().map(|id| &model[*id]);
    last.filter(|last| last.evaluator == ALWAYS).and_then(|last| last.target).ok_or(Refusal::Branch)
}

/// Deletes a state with its commands, and lets what led to it lead where it went. Gives the ID of that state.
pub fn remove_step(edit: &mut Editing, machine: i64, state: i64) -> Result<i64> {
    let next = step_target(edit, machine, state)?;
    let (states, _) = find(edit, machine, state)?;
    for condition in edit.conditions_of(states) {
        if edit[condition].target == Some(state) {
            edit.condition_mut(condition).target = Some(next);
        }
    }
    edit.remove_state(machine, state);
    Ok(next)
}

/// Where a state goes that has a single transition, always taken and with nothing in it. Then [`remove_step`] works.
pub fn step_target(model: &EsdModel, machine: i64, state: i64) -> Result<i64> {
    let (states, of) = find(model, machine, state)?;
    if states.keys().min() == Some(&state) {
        return Err(Refusal::DeleteStart);
    }
    let [only] = model[of].conditions[..] else { return Err(Refusal::RemoveStep) };
    let only = &model[only];
    let is_jump = only.evaluator == ALWAYS && only.pass.is_empty() && only.subconditions.is_empty();
    only.target.filter(|target| is_jump && *target != state).ok_or(Refusal::RemoveStep)
}

/// Moves a command before the one at `to_index`, which counts the list as it is before the move, or to the end.
pub fn move_command(edit: &mut Editing, from: CommandsOf, index: usize, to: CommandsOf, to_index: usize) -> Result<()> {
    if index >= from.get(edit).len() {
        return Err(Refusal::NoCommand);
    }
    let mut place = to_index.min(to.get(edit).len());
    if from == to && place > index {
        place -= 1;
    }
    if from == to && place == index {
        return Err(Refusal::NoChange);
    }
    let command = from.get_mut(edit).remove(index);
    to.get_mut(edit).insert(place, command);
    Ok(())
}

/// Adds a sub-machine of the smallest form that the game has: state 0 always goes to state 1, which returns 0.
pub fn new_machine(edit: &mut Editing) -> Result<i64> {
    let id = next_sub_machine_id(edit).ok_or(Refusal::MachineRangeFull)?;
    let on = jump(edit, 1, &ALWAYS);
    let result = edit.add_command(Command::new(7, -1, vec![Expr::int(0).encode()]));
    let end = Condition { pass: vec![result], evaluator: ALWAYS.to_vec(), ..Condition::default() };
    let end = edit.add_condition(end);
    let states = [on, end].map(|condition| State { conditions: vec![condition], ..State::default() });
    let machine = (0..).zip(states).map(|(id, state)| (id, edit.add_state(state))).collect();
    edit.machines_mut().insert(id, Arc::new(machine));
    Ok(id)
}

/// Adds a machine that the game starts, with one empty state. For Demon's Souls, where machines can't run others.
pub fn new_entry_machine(edit: &mut Editing) -> i64 {
    let id = next_entry_machine_id(edit);
    let state = edit.add_state(State::default());
    edit.machines_mut().insert(id, Arc::new(Machine::from([(0, state)])));
    id
}

/// Adds a copy, which shares nothing with the original. Of a sub-machine it is the next sub-machine.
pub fn duplicate_machine(edit: &mut Editing, machine: i64) -> Result<i64> {
    let states = edit.machine(machine).ok_or(Refusal::NoMachine)?.clone();
    let id = match sub_machine(machine) {
        Some(_) => next_sub_machine_id(edit).ok_or(Refusal::MachineRangeFull)?,
        None => next_entry_machine_id(edit),
    };
    let mut copies = HashMap::new();
    let copy = states.into_iter().map(|(id, state)| (id, edit.clone_state_into(state, &mut copies))).collect();
    edit.machines_mut().insert(id, Arc::new(copy));
    Ok(id)
}

pub fn delete_machine(edit: &mut Editing, machine: i64) -> Result<()> {
    check_delete_machine(edit, machine)?;
    edit.machines_mut().shift_remove(&machine);
    Ok(())
}

/// Whether [`delete_machine`] works. No other machine may run it.
pub fn check_delete_machine(model: &EsdModel, machine: i64) -> Result<()> {
    if model.machine(machine).is_none() {
        Err(Refusal::NoMachine)
    } else if model.machines().len() < 2 {
        Err(Refusal::DeleteLastMachine)
    } else if model.callers(machine).iter().any(|(caller, _)| *caller != machine) {
        Err(Refusal::DeleteCalledMachine)
    } else {
        Ok(())
    }
}

pub fn next_state_id(machine: &Machine) -> i64 {
    next_id(machine, machine.keys().max().copied())
}

/// `None` when there can be no more.
pub fn next_sub_machine_id(model: &EsdModel) -> Option<i64> {
    let last = model.machines().keys().filter_map(|id| sub_machine(*id)).max();
    let number = last.map_or(0, |last| last + 1);
    (number < SUB_MACHINES).then_some(SUB_MACHINE_TOP - number)
}

/// The next ID for a machine that the game starts.
pub fn next_entry_machine_id(model: &EsdModel) -> i64 {
    let last = model.machines().keys().filter(|id| sub_machine(**id).is_none()).max();
    next_id(model.machines(), Some(last.copied().unwrap_or(0)))
}

/// The first free ID after the last one, or from 0 on when there is no higher number. There the C# goes on with the
/// lowest number that there is, and it doesn't see when a sub-machine has the ID after the last entry machine.
fn next_id<T>(used: &IndexMap<i64, T>, last: Option<i64>) -> i64 {
    let first = last.map_or(0, |last| last.checked_add(1).unwrap_or(0));
    (first..=i64::MAX).find(|id| !used.contains_key(id)).unwrap_or(first)
}

fn find(model: &EsdModel, machine: i64, state: i64) -> Result<(&Machine, StateId)> {
    let machine = model.machine(machine).ok_or(Refusal::NoMachine)?;
    Ok((machine, *machine.get(&state).ok_or(Refusal::NoState)?))
}

/// Lets a state always go to another, and gives what it had for the time after its commands on entry.
fn send_on(edit: &mut Editing, state: StateId, target: i64) -> State {
    let on = jump(edit, target, &ALWAYS);
    let state = edit.state_mut(state);
    let entry = std::mem::take(&mut state.entry);
    std::mem::replace(state, State { entry, conditions: vec![on], ..State::default() })
}

fn jump(edit: &mut Editing, target: i64, evaluator: &[u8]) -> ConditionId {
    edit.add_condition(Condition { target: Some(target), evaluator: evaluator.to_vec(), ..Condition::default() })
}

fn add(edit: &mut Editing, machine: i64, after: i64, id: i64, state: State) -> NewState {
    let state = edit.add_state(state);
    edit.insert_state(machine, id, state, Some(after));
    NewState { id, state }
}
