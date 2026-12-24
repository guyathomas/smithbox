//! An expression as nested chips.

use serde::Serialize;
use ts_rs::TS;

use super::roles::Roles;
use crate::esd_core::catalog::{ArgDef, CallDef};
use crate::esd_core::expr::{binary_name, Expr, LOAD, MACHINE_ARG, SEPARATOR, STOP_IF_FALSE, STORE};
use crate::esd_core::Command;

/// A part of an expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdChip")]
pub struct Chip {
    pub look: ChipLook,
    /// The function, the operator between the two that are inside, or the value.
    pub text: String,
    /// What a value stands for: the name of an event flag, a row or a text.
    pub name: Option<String>,
    pub tip: Option<String>,
    /// Where it is in the expression, for edits of it.
    pub path: Vec<usize>,
    pub inside: Vec<Chip>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdChipLook")]
pub enum ChipLook {
    Function,
    /// One that the catalogue hasn't.
    UnknownFunction,
    Operator,
    /// A value that can be edited.
    Literal,
    /// One with a name in its enum.
    Enum,
    /// An argument of the machine.
    Arg,
    Register,
    /// The state of a call, what is in a register, and anything else.
    Status,
    /// Bytes that aren't an expression.
    Undecoded,
}

/// The argument that an expression is, if it is one.
#[derive(Clone, Copy)]
struct OfCall<'a> {
    def: &'a CallDef,
    index: usize,
    /// The values of the other arguments.
    constant: &'a dyn Fn(usize) -> Option<i64>,
}

/// Makes chips for the expressions of a file.
pub struct Chips<'a> {
    pub roles: Roles<'a>,
    /// Whether values get the name of what they stand for.
    pub with_names: bool,
}

impl Chips<'_> {
    /// Of a condition.
    pub fn of_test(&self, code: &[u8]) -> Chip {
        match Expr::decode(code) {
            Some(root) => self.chip(&root, Vec::new(), None),
            None => undecoded(code),
        }
    }

    pub fn of_args(&self, command: &Command) -> Vec<Chip> {
        let def = self.roles.catalog.and_then(|catalog| catalog.def_of(command));
        let args: Vec<_> = command.args.iter().map(|arg| Expr::decode(arg)).collect();
        let constant = |index: usize| args.get(index)?.as_ref()?.constant();
        let chip = |(index, arg): (usize, &Option<Expr>)| match arg {
            Some(root) => {
                let of = def.map(|def| OfCall { def, index, constant: &constant });
                self.chip(root, Vec::new(), of)
            }
            None => undecoded(&command.args[index]),
        };
        args.iter().enumerate().map(chip).collect()
    }

    fn chip(&self, expr: &Expr, mut path: Vec<usize>, of: Option<OfCall>) -> Chip {
        let mut expr = expr;
        // Marks aren't shown, but the path goes through them
        while let Expr::Unary { op: SEPARATOR | STOP_IF_FALSE, value } = expr {
            expr = value;
            path.push(0);
        }
        let inside = |index: usize, of: Option<OfCall>| {
            self.chip(&expr.children()[index], path.iter().copied().chain([index]).collect(), of)
        };
        let made = |look, text: String, inside: Vec<Chip>| Chip {
            look,
            text,
            name: None,
            tip: None,
            path: path.clone(),
            inside,
        };
        match expr {
            Expr::Call(parts) => {
                let id = expr.function_id();
                let def = id.and_then(|id| self.roles.catalog?.function(id));
                let args = expr.call_args();
                let constant = |index: usize| args.get(index)?.constant();
                let of = |index| def.map(|def| OfCall { def, index, constant: &constant });
                let parts = (1..parts.len()).map(|index| inside(index, of(index - 1))).collect();
                let look = if def.is_some() { ChipLook::Function } else { ChipLook::UnknownFunction };
                let name = self.roles.function_name(expr);
                Chip { tip: def.and_then(|def| def.comment.clone()), ..made(look, name, parts) }
            }
            Expr::Binary { op, .. } => {
                made(ChipLook::Operator, binary_name(*op).to_owned(), vec![inside(0, None), inside(1, None)])
            }
            Expr::Unary { op: op @ STORE..LOAD, .. } => {
                made(ChipLook::Register, format!("r{} =", op - STORE), vec![inside(0, None)])
            }
            Expr::Unary { op: MACHINE_ARG, value } => match value.constant() {
                Some(arg) => made(ChipLook::Arg, format!("arg{arg}"), Vec::new()),
                None => made(ChipLook::Status, "arg".to_owned(), vec![inside(0, None)]),
            },
            Expr::Unary { op, .. } => made(ChipLook::Status, format!("op{op:02X}"), vec![inside(0, None)]),
            Expr::Leaf(_) => made(ChipLook::Status, expr.text(), Vec::new()),
            _ => {
                let arg = of.and_then(|of| of.def.args.get(of.index));
                let named =
                    expr.constant().and_then(|value| self.roles.catalog?.enum_of(arg?)?.values.get(&value).cloned());
                let (look, text) = match named {
                    Some(name) => (ChipLook::Enum, name),
                    None => (ChipLook::Literal, expr.text()),
                };
                let usage = of
                    .zip(expr.constant())
                    .and_then(|(of, value)| self.roles.usage(of.def, of.index, value, of.constant));
                let name = usage.as_ref().filter(|_| self.with_names).and_then(|usage| self.roles.id_name(usage));
                let role = usage.as_ref().map(|usage| self.roles.describe(usage));
                let tip: Vec<_> = arg.map(arg_line).into_iter().chain(role).collect();
                Chip { name, tip: (!tip.is_empty()).then(|| tip.join("\n")), ..made(look, text, Vec::new()) }
            }
        }
    }
}

/// `flag (int)`
pub(super) fn arg_line(arg: &ArgDef) -> String {
    format!("{} ({})", arg.name.as_deref().unwrap_or("?"), arg.value_type)
}

pub(super) fn hex(code: &[u8]) -> String {
    code.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn undecoded(code: &[u8]) -> Chip {
    Chip {
        look: ChipLook::Undecoded,
        text: format!("<{}>", hex(code)),
        name: None,
        tip: None,
        path: Vec::new(),
        inside: Vec::new(),
    }
}

impl Chip {
    /// As one text, for searches and tooltips.
    pub fn line(&self) -> String {
        let inside: Vec<_> = self.inside.iter().map(Self::line).collect();
        let side = |index: usize| match self.inside[index].look {
            ChipLook::Operator => format!("({})", inside[index]),
            _ => inside[index].clone(),
        };
        match self.look {
            ChipLook::Function | ChipLook::UnknownFunction => format!("{}({})", self.text, inside.join(", ")),
            ChipLook::Operator => format!("{} {} {}", side(0), self.text, side(1)),
            _ if !inside.is_empty() => format!("({} {})", self.text, inside.join(" ")),
            _ => match &self.name {
                Some(name) => format!("{} [{name}]", self.text),
                None => self.text.clone(),
            },
        }
    }
}
