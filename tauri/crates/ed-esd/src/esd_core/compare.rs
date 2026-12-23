//! Whether two files, or parts of them, are the same, and copies between them (`EsdCompare`).
//!
//! For a merge, some of the machines and states of one file, "theirs", are to get other IDs in the other one, "mine".
//! They are compared and copied as if they had them already.

use std::collections::HashMap;
use std::sync::Arc;

use super::catalog::KindCatalog;
use super::edit::Editing;
use super::expr::Expr;
use super::model::{
    Command, CommandId, CommandKind, Condition, ConditionId, EsdModel, Header, Machine, State, StateId,
};

/// The new IDs of machines and states of theirs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renumbering {
    pub machines: HashMap<i64, i64>,
    /// By the ID that the machine has in theirs, then by that of the state.
    pub states: HashMap<i64, HashMap<i64, i64>>,
}

impl Renumbering {
    /// The ID that a machine of theirs gets.
    pub fn machine(&self, id: i64) -> i64 {
        self.machines.get(&id).copied().unwrap_or(id)
    }

    /// The ID that a state of theirs gets. `machine` is the ID that its machine has in theirs.
    pub fn state(&self, machine: i64, id: i64) -> i64 {
        self.states.get(&machine).and_then(|states| states.get(&id)).copied().unwrap_or(id)
    }
}

/// Compares parts of two files by what is in them. Whether conditions are shared doesn't count.
#[derive(Clone, Copy)]
pub struct Comparison<'a> {
    mine: &'a EsdModel,
    theirs: &'a EsdModel,
    /// With the machine of theirs that the states are from.
    new_ids: Option<(&'a Renumbering, i64)>,
}

impl<'a> Comparison<'a> {
    pub fn new(mine: &'a EsdModel, theirs: &'a EsdModel) -> Self {
        Self { mine, theirs, new_ids: None }
    }

    /// `machine` is the ID in theirs of the machine that is compared, or that has what is compared.
    pub fn renumbered(mine: &'a EsdModel, theirs: &'a EsdModel, new_ids: &'a Renumbering, machine: i64) -> Self {
        Self { mine, theirs, new_ids: Some((new_ids, machine)) }
    }

    fn state_id(&self, theirs: i64) -> i64 {
        self.new_ids.map_or(theirs, |(new_ids, machine)| new_ids.state(machine, theirs))
    }

    pub fn commands(&self, mine: &[CommandId], theirs: &[CommandId]) -> bool {
        mine.len() == theirs.len() && mine.iter().zip(theirs).all(|(mine, theirs)| self.command(*mine, *theirs))
    }

    pub fn command(&self, mine: CommandId, theirs: CommandId) -> bool {
        let (mine, theirs) = (&self.mine[mine], &self.theirs[theirs]);
        let id = match (self.new_ids, theirs.callee()) {
            (Some((new_ids, _)), Some(callee)) => new_ids.machine(callee),
            _ => theirs.id.into(),
        };
        mine.bank == theirs.bank && i64::from(mine.id) == id && mine.args == theirs.args
    }

    /// With all that they lead to.
    pub fn condition(&self, mine: ConditionId, theirs: ConditionId) -> bool {
        self.conditions(&[mine], &[theirs])
    }

    pub fn conditions(&self, mine: &[ConditionId], theirs: &[ConditionId]) -> bool {
        self.conditions_unless(mine, theirs, &mut Same::default())
    }

    pub fn state(&self, mine: StateId, theirs: StateId) -> bool {
        self.state_unless(mine, theirs, &mut Same::default())
    }

    /// The order of the states doesn't count. It changes nothing but the bytes.
    pub fn machine(&self, mine: &Machine, theirs: &Machine) -> bool {
        let mut same = Same::default();
        let mut has_same = |(id, theirs): (&i64, &StateId)| {
            mine.get(&self.state_id(*id)).is_some_and(|mine| self.state_unless(*mine, *theirs, &mut same))
        };
        mine.len() == theirs.len() && theirs.iter().all(&mut has_same)
    }

    /// As [`machine`](Self::machine), but the order of the states counts too, as in the text of `EsdStructure.Canonical`.
    pub fn machine_in_order(&self, mine: &Machine, theirs: &Machine) -> bool {
        mine.keys().copied().eq(theirs.keys().map(|id| self.state_id(*id))) && self.machine(mine, theirs)
    }

    fn state_unless(&self, mine: StateId, theirs: StateId, same: &mut Same) -> bool {
        let (mine, theirs) = (&self.mine[mine], &self.theirs[theirs]);
        self.commands(&mine.entry, &theirs.entry)
            && self.commands(&mine.during, &theirs.during)
            && self.commands(&mine.exit, &theirs.exit)
            && self.conditions_unless(&mine.conditions, &theirs.conditions, same)
    }

    /// Skips the pairs that were compared before, and notes the new ones. After a `false` the notes are worthless.
    fn conditions_unless(&self, mine: &[ConditionId], theirs: &[ConditionId], same: &mut Same) -> bool {
        let mut open = vec![(mine, theirs)];
        while let Some((mine, theirs)) = open.pop() {
            if mine.len() != theirs.len() {
                return false;
            }
            for (&mine, &theirs) in mine.iter().zip(theirs) {
                if !same.join(mine, theirs) {
                    continue;
                }
                let (mine, theirs) = (&self.mine[mine], &self.theirs[theirs]);
                if mine.target != theirs.target.map(|id| self.state_id(id))
                    || mine.evaluator != theirs.evaluator
                    || !self.commands(&mine.pass, &theirs.pass)
                {
                    return false;
                }
                open.push((&mine.subconditions, &theirs.subconditions));
            }
        }
        true
    }
}

/// Which conditions are the same as others, as far as they were compared. Two that are the same as a third need no
/// comparison. Without that, crafted files with circles of different lengths could keep it busy for hours.
#[derive(Default)]
struct Same(HashMap<(Side, ConditionId), (Side, ConditionId)>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Mine,
    Theirs,
}

impl Same {
    /// `false` when it was known already.
    fn join(&mut self, mine: ConditionId, theirs: ConditionId) -> bool {
        let (mine, theirs) = (self.first((Side::Mine, mine)), self.first((Side::Theirs, theirs)));
        if mine != theirs {
            self.0.insert(mine, theirs);
        }
        mine != theirs
    }

    /// The one that stands for all that are the same.
    fn first(&mut self, mut id: (Side, ConditionId)) -> (Side, ConditionId) {
        while let Some(&next) = self.0.get(&id) {
            let Some(&after) = self.0.get(&next) else { return next };
            // Makes the way shorter for the next time
            self.0.insert(id, after);
            id = after;
        }
        id
    }
}

/// Whether what a file has beside its machines is the same.
pub fn same_header(a: &Header, b: &Header) -> bool {
    let content = |header: &Header| Header { end_alignment: 0, padding: Vec::new(), ..header.clone() };
    content(a) == content(b)
}

/// Whether two files are the same but for the order of machines and states.
pub fn same_file(a: &EsdModel, b: &EsdModel) -> bool {
    let compare = Comparison::new(a, b);
    let has_same = |(id, of_b): (&i64, &Arc<Machine>)| a.machine(*id).is_some_and(|of_a| compare.machine(of_a, of_b));
    same_header(&a.header, &b.header) && a.machines().len() == b.machines().len() && b.machines().iter().all(has_same)
}

/// Copies parts of theirs into the file that is edited, with their new IDs. What the states of a machine share, the
/// copies share too, also when they are made one after the other.
pub struct Copier<'a> {
    theirs: &'a EsdModel,
    new_ids: &'a Renumbering,
    /// With the machine that a condition is copied for.
    copies: HashMap<(i64, ConditionId), ConditionId>,
    merged: HashMap<(ConditionId, ConditionId), Vec<ConditionId>>,
}

impl<'a> Copier<'a> {
    pub fn new(theirs: &'a EsdModel, new_ids: &'a Renumbering) -> Self {
        Self { theirs, new_ids, copies: HashMap::new(), merged: HashMap::new() }
    }

    pub fn command(&self, edit: &mut Editing, id: CommandId) -> CommandId {
        let mut command = self.theirs[id].clone();
        if let Some(callee) = command.callee() {
            // Sub-machines have IDs that fit
            command.id = self.new_ids.machine(callee) as i32;
        }
        edit.add_command(command)
    }

    fn commands(&self, edit: &mut Editing, ids: &[CommandId]) -> Vec<CommandId> {
        ids.iter().map(|id| self.command(edit, *id)).collect()
    }

    /// With all that it leads to. `machine` is the ID in theirs of the machine that it is from, also below.
    pub fn condition(&mut self, edit: &mut Editing, id: ConditionId, machine: i64) -> ConditionId {
        let mut open = Vec::new();
        let first = self.shallow_condition(edit, id, machine, &mut open);
        while let Some((id, copy)) = open.pop() {
            let subconditions = self.theirs[id].subconditions.iter();
            let copies = subconditions.map(|id| self.shallow_condition(edit, *id, machine, &mut open)).collect();
            edit.condition_mut(copy).subconditions = copies;
        }
        first
    }

    /// Its subconditions are added later: a new copy is put into `open`.
    fn shallow_condition(
        &mut self,
        edit: &mut Editing,
        id: ConditionId,
        machine: i64,
        open: &mut Vec<(ConditionId, ConditionId)>,
    ) -> ConditionId {
        if let Some(copy) = self.copies.get(&(machine, id)) {
            return *copy;
        }
        let Condition { target, pass, evaluator, .. } = &self.theirs[id];
        let copy = Condition {
            target: target.map(|id| self.new_ids.state(machine, id)),
            pass: self.commands(edit, pass),
            subconditions: Vec::new(),
            evaluator: evaluator.clone(),
        };
        let copy = edit.add_condition(copy);
        self.copies.insert((machine, id), copy);
        open.push((id, copy));
        copy
    }

    /// The copy isn't in a machine yet.
    pub fn state(&mut self, edit: &mut Editing, id: StateId, machine: i64) -> StateId {
        let State { entry, during, exit, conditions } = &self.theirs[id];
        let copy = State {
            entry: self.commands(edit, entry),
            during: self.commands(edit, during),
            exit: self.commands(edit, exit),
            conditions: conditions.iter().map(|id| self.condition(edit, *id, machine)).collect(),
        };
        edit.add_state(copy)
    }

    /// The copy isn't in the file yet. `None` when theirs has no such machine.
    pub fn machine(&mut self, edit: &mut Editing, machine: i64) -> Option<Machine> {
        let states = self.theirs.machine(machine)?;
        let copy =
            |(id, state): (&i64, &StateId)| (self.new_ids.state(machine, *id), self.state(edit, *state, machine));
        Some(states.iter().map(copy).collect())
    }

    /// For a condition that was merged from two: the same one that was made of these two before, if any, so that both
    /// places share it. Otherwise `built`, which later ones are compared with.
    pub fn share_merged(
        &mut self,
        edit: &Editing,
        mine: ConditionId,
        theirs: ConditionId,
        built: ConditionId,
    ) -> ConditionId {
        let merged = self.merged.entry((mine, theirs)).or_default();
        let compare = Comparison::new(edit, edit);
        if let Some(same) = merged.iter().find(|one| compare.condition(**one, built)) {
            return *same;
        }
        merged.push(built);
        built
    }
}

impl EsdModel {
    /// The IDs of the states that a state leads to, one for each condition.
    pub fn targets(&self, state: StateId) -> Vec<i64> {
        let conditions = self.reachable(self[state].conditions.iter().copied());
        conditions.into_iter().filter_map(|id| self[id].target).collect()
    }

    /// The IDs of the machines that a state runs, one for each call.
    pub fn callees(&self, state: StateId) -> Vec<i64> {
        let conditions = self.reachable(self[state].conditions.iter().copied());
        let commands = self[state].commands().chain(conditions.iter().flat_map(|id| self[*id].pass.iter().copied()));
        commands.filter_map(|id| self[id].callee()).collect()
    }

    /// The slots of the options that a state adds to a talk list, where the catalogue has names for that and they are
    /// plain numbers.
    pub fn talk_list_slots(&self, state: StateId, catalog: &KindCatalog) -> Vec<i64> {
        let slot = |id| {
            let command: &Command = &self[id];
            let def = catalog.command(command.bank, command.id).filter(|_| command.kind() == CommandKind::Game)?;
            def.name.as_ref().filter(|name| name.starts_with("AddTalkListData"))?;
            let index = def.args.iter().position(|arg| arg.name.as_deref() == Some("slot"))?;
            Expr::decode(command.args.get(index)?)?.constant()
        };
        self[state].commands().filter_map(slot).collect()
    }
}
