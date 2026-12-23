//! What a game would trip over in a file. A few of its own files have some of these problems too.

use super::catalog::{CallDef, KindCatalog};
use super::expr::Expr;
use super::model::{Block, CommandId, EsdModel, Machine, State};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub machine: i64,
    pub state: i64,
    /// The condition or command that has it.
    pub block: Block,
    pub kind: ProblemKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// A transition to a state that the machine doesn't have.
    MissingTarget(i64),
    /// A call of a machine that the file doesn't have.
    MissingMachine(i64),
    /// A command or function with another number of arguments than the catalogue has for it.
    ArgCount { name: String, count: usize, min: usize, max: usize },
    /// Bytes that aren't one expression.
    Undecoded,
}

/// What a state is checked against. It need not be in the machine: a merge asks before it makes a state.
pub struct Surroundings<'a> {
    /// Has the state's conditions and commands.
    pub esd: &'a EsdModel,
    pub has_state: &'a dyn Fn(i64) -> bool,
    pub has_machine: &'a dyn Fn(i64) -> bool,
    pub catalog: Option<&'a KindCatalog>,
}

/// All problems of a file.
pub fn check(esd: &EsdModel, catalog: Option<&KindCatalog>) -> Vec<Problem> {
    esd.machines().keys().flat_map(|machine| check_machine(esd, *machine, catalog)).collect()
}

/// Those of a machine. There are none when the file doesn't have it.
pub fn check_machine(esd: &EsdModel, id: i64, catalog: Option<&KindCatalog>) -> Vec<Problem> {
    let Some(machine) = esd.machine(id) else { return Vec::new() };
    let around = Surroundings {
        esd,
        has_state: &|state| machine.contains_key(&state),
        has_machine: &|machine| esd.machines().contains_key(&machine),
        catalog,
    };
    machine.iter().flat_map(|(state_id, state)| around.check(id, *state_id, &esd[*state])).collect()
}

impl Surroundings<'_> {
    /// `machine` and `id` are only for the problems.
    pub fn check(&self, machine: i64, id: i64, state: &State) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut add = |block, kinds: Vec<ProblemKind>| {
            problems.extend(kinds.into_iter().map(|kind| Problem { machine, state: id, block, kind }));
        };
        for command in state.commands() {
            add(Block::Command(command), self.of_command(command));
        }
        for id in self.esd.reachable(state.conditions.iter().copied()) {
            let condition = &self.esd[id];
            let missing = condition.target.filter(|target| !(self.has_state)(*target));
            let missing = missing.map(ProblemKind::MissingTarget).into_iter();
            add(Block::Condition(id), missing.chain(self.of_expression(&condition.evaluator)).collect());
            for command in &condition.pass {
                add(Block::Command(*command), self.of_command(*command));
            }
        }
        problems
    }

    fn of_command(&self, id: CommandId) -> Vec<ProblemKind> {
        let command = &self.esd[id];
        let missing = command.callee().filter(|callee| !(self.has_machine)(*callee));
        let def = self.catalog.and_then(|catalog| catalog.def_of(command));
        let mut kinds: Vec<_> = missing.map(ProblemKind::MissingMachine).into_iter().collect();
        kinds.extend(def.and_then(|def| arg_count(def, command.args.len())));
        kinds.extend(command.args.iter().flat_map(|arg| self.of_expression(arg)));
        kinds
    }

    fn of_expression(&self, code: &[u8]) -> Vec<ProblemKind> {
        let Some(expr) = Expr::decode(code) else { return vec![ProblemKind::Undecoded] };
        let of_call = |call: &Expr| arg_count(self.catalog?.function(call.function_id()?)?, call.call_args().len());
        expr.calls().into_iter().filter_map(of_call).collect()
    }
}

/// One without any arguments in the catalogue may just not be documented.
fn arg_count(def: &CallDef, count: usize) -> Option<ProblemKind> {
    let (min, max) = (def.required_args(), def.args.len());
    let is_wrong = max > 0 && !(min..=max).contains(&count);
    is_wrong.then(|| ProblemKind::ArgCount { name: def.name.clone().unwrap_or_default(), count, min, max })
}

/// How many transitions of a machine go to a state.
pub fn transitions_to(esd: &EsdModel, machine: &Machine, target: i64) -> usize {
    esd.conditions_of(machine).into_iter().filter(|id| esd[*id].target == Some(target)).count()
}
