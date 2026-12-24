//! An ESD as a script.

use super::names::{machine_name, CodeNames};
use crate::esd_core::catalog::{ArgDef, KindCatalog};
use crate::esd_core::expr::{Expr, ALWAYS, CALL_DONE};
use crate::esd_core::expr_text::{format, recompile};
use crate::esd_core::structure::{Branch, Code as Structure, Flow, Visit};
use crate::esd_core::{Command, CommandId, CommandKind, EsdModel, Machine, ObjectId};

pub(super) const CALL_DONE_TEXT: &str = "call.Done()";
const INDENT: &str = "    ";
/// How deep states and transitions can be in each other. Each level is indented further than the last, so that a file that
/// goes on forever would fill the memory.
pub(super) const MAX_DEPTH: usize = 250;

/// The text of a file, and the lines that its machines and states start in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Code {
    pub text: String,
    pub machines: Vec<MachineLines>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineLines {
    pub id: i64,
    pub line: usize,
    /// The line and the ID of each state.
    pub states: Vec<(usize, i64)>,
}

/// What is said about a file beside its content.
#[derive(Clone, Copy)]
pub struct Notes<'a> {
    /// The comment of a block, by its id.
    pub comment: &'a dyn Fn(u32) -> Option<&'a str>,
    /// What the user calls a machine. It is above the machine, and only to be read.
    pub name: &'a dyn Fn(i64) -> Option<&'a str>,
}

/// What is nested deeper than a script can be is left out: then it doesn't give the file back.
pub fn write(names: &CodeNames, model: &EsdModel, notes: Notes) -> Code {
    let mut writer = Writer { names, model, notes, line: 0, code: Code::default() };
    for (id, machine) in model.machines() {
        if !writer.code.machines.is_empty() {
            writer.line(0, "");
        }
        writer.machine(*id, machine);
    }
    writer.code
}

/// An expression as text, or as its bytes where the text wouldn't give them back.
pub fn expression(code: &[u8], catalog: Option<&KindCatalog>, arg: Option<&ArgDef>) -> String {
    if code == CALL_DONE {
        return CALL_DONE_TEXT.to_owned();
    }
    let text = Expr::decode(code).map(|expr| format(&expr, catalog, arg));
    let exact = text.filter(|text| recompile(code, text, catalog, arg).is_ok_and(|back| back == code));
    exact.unwrap_or_else(|| {
        let bytes: String = code.iter().map(|byte| format!("{byte:02X}")).collect();
        format!("raw(\"{bytes}\")")
    })
}

struct Writer<'a, 'n> {
    names: &'a CodeNames<'a>,
    model: &'a EsdModel,
    notes: Notes<'n>,
    /// The number of the next one.
    line: usize,
    code: Code,
}

impl Writer<'_, '_> {
    fn line(&mut self, depth: usize, text: &str) {
        if depth > MAX_DEPTH {
            return;
        }
        (0..depth).for_each(|_| self.code.text.push_str(INDENT));
        self.code.text.push_str(text);
        self.code.text.push('\n');
        self.line += 1;
    }

    fn note(&mut self, depth: usize, text: Option<&str>) {
        let Some(text) = text.filter(|text| !text.is_empty()) else { return };
        for line in text.replace('\r', "").split('\n') {
            self.line(depth, &if line.is_empty() { "#".to_owned() } else { format!("# {line}") });
        }
    }

    fn machine(&mut self, id: i64, machine: &Machine) {
        let structure = Structure::new(self.model, machine);
        self.note(0, (self.notes.name)(id).filter(|name| !name.trim().is_empty()));
        self.code.machines.push(MachineLines { id, line: self.line, states: Vec::new() });
        let args: Vec<_> = (0..structure.args).map(|arg| format!("arg{arg}")).collect();
        self.line(0, &format!("def {}({}):", machine_name(id), args.join(", ")));
        if structure.top.is_empty() {
            self.line(1, "pass");
        }
        // The indentation of the transitions around what comes next. A state is one deeper than the transition that it is in, and its
        // own transitions are one deeper than the state.
        let mut open: Vec<usize> = Vec::new();
        for (visit, _) in structure.walk() {
            let depth = open.last().copied().unwrap_or_default() + 1;
            match visit {
                Visit::Step(step) => self.state(&structure, step, depth),
                Visit::Branch(branch) => {
                    let branch = &structure.branches[branch];
                    let depth = if branch.place.depth == 0 { depth + 1 } else { depth };
                    self.branch(branch, depth);
                    open.push(depth);
                }
                Visit::End(branch) => {
                    let branch = &structure.branches[branch];
                    if self.is_block(branch) && !matches!(branch.look.flow, Flow::None | Flow::Inline) {
                        self.line(depth, &self.jump(branch));
                    }
                    open.pop();
                }
            }
        }
    }

    fn state(&mut self, structure: &Structure, step: usize, depth: usize) {
        let step = &structure.steps[step];
        let state = &self.model[step.state];
        self.note(depth, (self.notes.comment)(step.state.uid()));
        if let Some(machine) = self.code.machines.last_mut().filter(|_| depth <= MAX_DEPTH) {
            machine.states.push((self.line, step.id));
        }
        self.line(depth, &format!("state {}:", step.id));
        self.commands(depth + 1, &state.entry);
        for (head, commands) in [("while:", &state.during), ("exit:", &state.exit)] {
            if !commands.is_empty() {
                self.line(depth + 1, head);
                self.commands(depth + 2, commands);
            }
        }
        if state.conditions.is_empty() {
            self.line(depth + 1, "stop");
        } else if state.commands().next().is_none()
            && structure.branches[step.branches.clone()].iter().all(|branch| branch.fallthrough)
        {
            // It only goes on to what comes next, which isn't written
            self.line(depth + 1, "pass");
        }
    }

    fn jump(&self, branch: &Branch) -> String {
        format!("goto {}", self.model[branch.place.condition].target.unwrap_or_default())
    }

    /// Whether a transition has lines of its own below it.
    fn is_block(&self, branch: &Branch) -> bool {
        let condition = &self.model[branch.place.condition];
        !condition.pass.is_empty() || !condition.subconditions.is_empty() || branch.look.flow == Flow::Inline
    }

    fn branch(&mut self, branch: &Branch, depth: usize) {
        let condition = &self.model[branch.place.condition];
        self.note(depth, (self.notes.comment)(branch.place.condition.uid()));
        let (always, is_first) = (condition.evaluator == ALWAYS, branch.place.index == 0);
        let is_block = self.is_block(branch);
        let jump = (branch.look.flow != Flow::None).then(|| self.jump(branch));
        if let Some(jump) = jump.as_ref().filter(|_| !is_block && always && is_first && branch.place.depth == 0) {
            return self.line(depth, jump);
        }
        let head = match (is_first, always) {
            (true, true) => "always".to_owned(),
            (false, true) => "else".to_owned(),
            (_, false) => {
                let word = if is_first { "if" } else { "elif" };
                format!("{word} {}", expression(&condition.evaluator, self.names.catalog, None))
            }
        };
        if is_block {
            self.line(depth, &format!("{head}:"));
            self.commands(depth + 1, &condition.pass);
        } else {
            self.line(depth, &format!("{head}: {}", jump.as_deref().unwrap_or("pass")));
        }
    }

    fn commands(&mut self, depth: usize, commands: &[CommandId]) {
        for id in commands {
            self.note(depth, (self.notes.comment)(id.uid()));
            let text = self.command(&self.model[*id]);
            self.line(depth, &text);
        }
    }

    fn command(&self, command: &Command) -> String {
        let catalog = self.names.catalog;
        let args = |defs: &[ArgDef]| {
            let args = command.args.iter().enumerate();
            args.map(|(index, arg)| expression(arg, catalog, defs.get(index))).collect::<Vec<_>>().join(", ")
        };
        match (command.kind(), &command.args[..]) {
            (CommandKind::CallMachine, _) if command.id >= 0 => {
                format!("{}({})", machine_name(command.id.into()), args(&[]))
            }
            (CommandKind::Return, []) => "return".to_owned(),
            (CommandKind::Return, [value]) => format!("return {}", expression(value, catalog, None)),
            _ => {
                let def = catalog.and_then(|catalog| catalog.command(command.bank, command.id));
                let args = args(def.map_or(&[], |def| &def.args));
                format!("{}({args})", self.names.name(command.bank, command.id))
            }
        }
    }
}
