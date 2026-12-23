//! Where a file uses a value, and where it calls a machine.

use std::collections::HashSet;

use sb_contract::ProjectType;

use super::catalog::KindCatalog;
use super::expr::Expr;
use super::model::{Block, EsdModel, Machine};
use super::roles::{call_around, Role};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub machine: i64,
    /// Of several states that lead to the block, the first.
    pub state: i64,
    /// The condition or command that has the value.
    pub block: Block,
    pub usage: Usage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Usage {
    /// The command runs the machine with this ID.
    CallMachine,
    CommandArg {
        index: usize,
        role: Option<Role>,
    },
    /// An argument of a function, in a test or in an argument of the command.
    FunctionArg {
        function: i32,
        index: usize,
        role: Option<Role>,
    },
    /// A number in a test, not directly an argument of a function.
    Test,
}

impl Usage {
    fn is_flag(&self) -> bool {
        matches!(
            self,
            Self::CommandArg { role: Some(Role::EventFlag), .. }
                | Self::FunctionArg { role: Some(Role::EventFlag), .. }
        )
    }
}

/// The blocks of a machine that can hold values, each once, in the order that hits are shown: the commands of all states,
/// then the conditions, each with its own commands behind it. With the first state that leads to it.
fn blocks(esd: &EsdModel, machine: &Machine) -> Vec<(i64, Block)> {
    let mut blocks = Vec::new();
    for (id, state) in machine {
        blocks.extend(esd[*state].commands().map(|command| (*id, Block::Command(command))));
    }
    let mut seen = HashSet::new();
    for (id, state) in machine {
        for condition in esd.reachable_besides(esd[*state].conditions.iter().copied(), &mut seen) {
            blocks.push((*id, Block::Condition(condition)));
            blocks.extend(esd[condition].pass.iter().map(|command| (*id, Block::Command(*command))));
        }
    }
    blocks
}

/// The places that use a value: arguments of commands and functions, other numbers in tests, and calls of a machine with
/// this ID. A number that is a part of a calculation in a command's argument is none. `flags_only`: only arguments that
/// are event flags.
pub fn find(
    esd: &EsdModel,
    value: i64,
    game: ProjectType,
    catalog: Option<&KindCatalog>,
    flags_only: bool,
) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (&machine, states) in esd.machines() {
        for (state, block) in blocks(esd, states) {
            let mut usages = Vec::new();
            match block {
                Block::Command(id) => {
                    let command = &esd[id];
                    if command.callee() == Some(value) {
                        usages.push(Usage::CallMachine);
                    }
                    let def = catalog.and_then(|catalog| catalog.def_of(command));
                    for (index, arg) in command.args.iter().enumerate() {
                        let Some(expr) = Expr::decode(arg) else { continue };
                        if expr.constant() == Some(value) {
                            usages.push(Usage::CommandArg { index, role: def.and_then(|def| def.role(index, game)) });
                        }
                        usages.extend(function_args(&expr, value, game, catalog));
                    }
                }
                Block::Condition(id) => {
                    let Some(expr) = Expr::decode(&esd[id].evaluator) else { continue };
                    usages.extend(function_args(&expr, value, game, catalog));
                    for (literal, path) in expr.literals() {
                        if literal.constant() == Some(value) && call_around(&expr, &path).is_none() {
                            usages.push(Usage::Test);
                        }
                    }
                }
                Block::State(_) => {}
            }
            usages.retain(|usage| !flags_only || usage.is_flag());
            hits.extend(usages.into_iter().map(|usage| Hit { machine, state, block, usage }));
        }
    }
    hits
}

fn function_args(expr: &Expr, value: i64, game: ProjectType, catalog: Option<&KindCatalog>) -> Vec<Usage> {
    let mut usages = Vec::new();
    for call in expr.calls() {
        // As in C#, the arguments of a computed function are not found at all
        let Some(function) = call.function_id() else { continue };
        let def = catalog.and_then(|catalog| catalog.function(function));
        for (index, arg) in call.call_args().iter().enumerate() {
            if arg.constant() == Some(value) {
                usages.push(Usage::FunctionArg { function, index, role: def.and_then(|def| def.role(index, game)) });
            }
        }
    }
    usages
}

/// The commands that run a machine of their file, in the order of [`find`].
pub fn calls_to(esd: &EsdModel, target: i64) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (&machine, states) in esd.machines() {
        for (state, block) in blocks(esd, states) {
            if matches!(block, Block::Command(id) if esd[id].callee() == Some(target)) {
                hits.push(Hit { machine, state, block, usage: Usage::CallMachine });
            }
        }
    }
    hits
}
