//! What the properties show of a machine, a state, a transition or a command (`EsdProperties.cs`), and what is needed to edit
//! a value or an expression.

use sb_contract::{AppError, Project, Registry, Result};
use sb_fx::esd::problems;
use sb_fx::esddlse::MAX_EVENT_ARGS;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::chips::{hex, Chip, Chips};
use super::place::PlacedBlock;
use super::roles::{shortened, RoleLink, Roles};
use super::views::{BlockAt, EsdViews, Shown};
use super::{words, OfView};
use crate::esd_core::bank::EsdBank;
use crate::esd_core::catalog::{ArgDef, CallDef};
use crate::esd_core::expr::{binary_name, Expr, ALWAYS, MACHINE_ARG, SEPARATOR, STOP_IF_FALSE, STORE};
use crate::esd_core::expr_text::{format as as_text, recompile};
use crate::esd_core::layout::sub_machine;
use crate::esd_core::structure_edit::{branch_target, step_target};
use crate::esd_core::{Block, Command, CommandKind, Condition, Machine, State};

pub(super) fn register(r: &mut Registry) {
    r.query("esd/details", details);
    r.query("esd/value", value);
    r.query("esd/text", text);
    r.query("esd/choices", choices);
    r.query("esd/catalog", catalog);
}

/// How many problems the tooltip names.
const PROBLEMS_SHOWN: usize = 10;

/// What the view has selected. There are no `docs`, as names come from many editors.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "EsdDetails")]
pub struct Details {
    pub version: u32,
    #[serde(flatten)]
    pub of: DetailsOf,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "EsdDetailsOf")]
pub enum DetailsOf {
    Machine(MachineDetails),
    State(StateDetails),
    Condition(ConditionDetails),
    Command(CommandDetails),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdMachineDetails")]
pub struct MachineDetails {
    pub file: String,
    pub script: crate::esd_core::ScriptKind,
    pub format: String,
    pub is_des: bool,
    /// Why Demon's Souls can't hold it: the first of them.
    pub problems: Vec<String>,
    pub problem_count: usize,
    pub name: Option<String>,
    /// `x0 name  (2147483647, 0x7FFFFFFF)`
    pub machine: String,
    pub is_sub: bool,
    pub state_count: usize,
    pub callers: Vec<Caller>,
    pub catalog: Option<String>,
    pub catalog_source: Option<String>,
}

/// A machine that runs another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdCaller")]
pub struct Caller {
    pub machine: String,
    pub title: String,
    pub calls: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdStateDetails")]
pub struct StateDetails {
    pub block: BlockAt,
    pub name: Option<String>,
    pub entry: usize,
    /// Null for Demon's Souls, which has none.
    pub during: Option<usize>,
    pub exit: usize,
    pub conditions: usize,
    /// The IDs of the states that lead here.
    pub reached_from: Vec<String>,
    /// Why these can't be done.
    pub delete_refusal: Option<String>,
    pub branch_refusal: Option<String>,
    pub remove_refusal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdConditionDetails")]
pub struct ConditionDetails {
    pub block: BlockAt,
    pub shared: usize,
    pub target: Option<String>,
    pub test: Expression,
    pub pass: Vec<Listed>,
    pub subconditions: Vec<Listed>,
    /// Where it is among those beside it.
    pub is_first: bool,
    pub is_last: bool,
    /// Demon's Souls has either subconditions or a target with commands.
    pub can_hold_conditions: bool,
    pub can_hold_commands: bool,
}

/// A block in a list, to go there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ListedEsdBlock")]
pub struct Listed {
    pub block: BlockAt,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdCommandDetails")]
pub struct CommandDetails {
    pub block: BlockAt,
    pub what: CommandWhat,
    pub name: String,
    pub bank: i32,
    pub id: i32,
    pub comment: Option<String>,
    /// How many arguments there should be, when there aren't.
    pub count_warning: Option<String>,
    pub args: Vec<ArgDetails>,
    /// What an argument that is added is called: null when none can be, empty when it has no name.
    pub next_arg: Option<String>,
    pub is_first: bool,
    pub is_last: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "EsdCommandWhat")]
pub enum CommandWhat {
    /// Of the game: it can be made another one.
    Game,
    Call {
        machine: String,
    },
    Return,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdArgDetails")]
pub struct ArgDetails {
    pub name: String,
    /// `int · EventFlag`. Null when the catalogue hasn't the argument.
    pub what: Option<String>,
    pub comment: Option<String>,
    pub is_optional: bool,
    pub can_remove: bool,
    /// When all of it is one value.
    pub value: Option<Value>,
    pub expression: Expression,
}

/// The test of a condition or an argument of a command.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdExpression")]
pub struct Expression {
    /// Null when the bytes aren't one expression.
    pub text: Option<String>,
    /// Each value in it, unless it is only one.
    pub values: Vec<Value>,
    pub bytes: String,
    pub code: Vec<CodeLine>,
}

/// A part of the bytecode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdCodeLine")]
pub struct CodeLine {
    pub depth: usize,
    pub op: String,
    pub text: String,
}

/// A value that can be edited.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdValue")]
pub struct Value {
    pub path: Vec<usize>,
    /// Where it is used: `GetEventFlag › flag`.
    pub label: String,
    /// `flag (int)`
    pub what: Option<String>,
    pub comment: Option<String>,
    pub look: ValueLook,
    pub text: String,
    pub options: Vec<EnumOption>,
    /// What it refers to.
    pub role: Option<String>,
    pub warning: Option<String>,
    pub links: Vec<RoleLink>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdValueLook")]
pub enum ValueLook {
    Int,
    Bool,
    Float,
    Double,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdEnumOption")]
pub struct EnumOption {
    pub value: String,
    pub name: String,
}

fn details(project: &Project, args: OfView) -> Result<Option<Details>> {
    let Some(shown) = EsdViews::of(project, args.view)?.shown(project)? else { return Ok(None) };
    let page = Page { project, roles: Roles::new(project, shown.file)?, shown };
    let of = match shown.selected() {
        None => DetailsOf::Machine(page.machine()?),
        Some(place) => {
            let at = place.at();
            match place.block {
                PlacedBlock::State => DetailsOf::State(page.state(at, &shown.model[place.state])),
                PlacedBlock::Condition { condition, list, index } => {
                    let last = list.get(shown.model).len() - 1;
                    let shared = shown.model.reference_counts(shown.states).get(&condition).copied().unwrap_or(1);
                    DetailsOf::Condition(ConditionDetails {
                        shared,
                        is_first: index == 0,
                        is_last: index == last,
                        ..page.condition(at, &shown.model[condition])
                    })
                }
                PlacedBlock::Command { command, list, index } => DetailsOf::Command(CommandDetails {
                    is_first: index == 0,
                    is_last: index + 1 == list.get(shown.model).len(),
                    ..page.command(at, &shown.model[command])
                }),
            }
        }
    };
    Ok(Some(Details { version: project.version(), of }))
}

struct Page<'a> {
    project: &'a Project,
    roles: Roles<'a>,
    shown: Shown<'a>,
}

impl Page<'_> {
    fn machine(&self) -> Result<MachineDetails> {
        let Shown { file, model, machine, states, .. } = self.shown;
        let bank = self.project.parts.get::<EsdBank>()?;
        let container = bank.container(file.container)?;
        let words = &self.roles.words;
        let found = if file.is_dlse { problems(&model.to_esd()) } else { Vec::new() };
        let first = found.iter().take(PROBLEMS_SHOWN);
        let header = &model.header;
        let bits = if header.long_format { 64 } else { 32 };
        let callers = model.callers(machine).into_iter().map(|(id, calls)| Caller {
            machine: id.to_string(),
            title: self.roles.machine_title(id),
            calls,
        });
        Ok(MachineDetails {
            file: match &file.entry_name {
                Some(entry) => format!("{} / {entry}", container.name),
                None => container.path.as_str().to_owned(),
            },
            script: container.kind,
            format: match file.is_dlse {
                true => words.get("ESD_Properties_Format_Des").to_owned(),
                false => words.format("ESD_Properties_Format_Value", &[&bits, &header.dark_souls_count]),
            },
            is_des: file.is_dlse,
            problems: first
                .map(|problem| words.format(problem.kind.name_key(), &[&problem.detail, &MAX_EVENT_ARGS]))
                .collect(),
            problem_count: found.len(),
            name: header.name.clone().filter(|name| !name.is_empty()),
            machine: format!("{}  ({machine}, 0x{machine:X})", self.roles.machine_title(machine)),
            is_sub: sub_machine(machine).is_some(),
            state_count: states.len(),
            callers: callers.collect(),
            catalog: self.roles.catalog.zip(bank.catalog.as_ref()).map(|(of, all)| format!("{} {}", all.game, of.kind)),
            catalog_source: bank.catalog.as_ref().map(|catalog| catalog.source.clone()),
        })
    }

    fn state(&self, at: BlockAt, state: &State) -> StateDetails {
        let Shown { file, model, machine, states, .. } = self.shown;
        let leads_here = |state: &State| {
            let conditions = model.reachable(state.conditions.iter().copied());
            conditions.into_iter().any(|id| model[id].target == Some(at.state))
        };
        let mut reached_from: Vec<_> =
            states.iter().filter(|(_, state)| leads_here(&model[**state])).map(|(id, _)| *id).collect();
        reached_from.sort_unstable();
        let words = &self.roles.words;
        StateDetails {
            block: at,
            name: file.state_name(machine, at.state).map(ToOwned::to_owned),
            entry: state.entry.len(),
            during: (!file.is_dlse).then_some(state.during.len()),
            exit: state.exit.len(),
            conditions: state.conditions.len(),
            reached_from: reached_from.iter().map(ToString::to_string).collect(),
            delete_refusal: super::edits::delete_state_refusal(model, machine, at.state, words),
            branch_refusal: branch_target(model, machine, at.state).err().map(|why| words.get(why.key()).to_owned()),
            remove_refusal: step_target(model, machine, at.state).err().map(|why| words.get(why.key()).to_owned()),
        }
    }

    fn condition(&self, at: BlockAt, condition: &Condition) -> ConditionDetails {
        let (model, state) = (self.shown.model, at.state);
        let pass = condition.pass.iter().map(|id| Listed {
            block: BlockAt { block: Block::Command(*id).uid(), state },
            text: self.roles.command_name(&model[*id]),
        });
        let inside = condition.subconditions.iter().map(|id| {
            let Condition { target, evaluator, .. } = &model[*id];
            let text = match evaluator == &ALWAYS {
                true => self.roles.words.get("ESD_Properties_Always").to_owned(),
                false => shortened(&self.line(evaluator), 60),
            };
            let target = target.map(|target| format!("  → {target}")).unwrap_or_default();
            Listed { block: BlockAt { block: Block::Condition(*id).uid(), state }, text: format!("{text}{target}") }
        });
        let is_des = self.shown.file.is_dlse;
        let has_conditions = !condition.subconditions.is_empty();
        ConditionDetails {
            block: at,
            shared: 1,
            target: condition.target.map(|target| target.to_string()),
            test: self.expression(&condition.evaluator, None),
            pass: pass.collect(),
            subconditions: inside.collect(),
            is_first: true,
            is_last: true,
            can_hold_conditions: !is_des || has_conditions || condition.target.is_none() && condition.pass.is_empty(),
            can_hold_commands: !is_des || !has_conditions,
        }
    }

    fn line(&self, code: &[u8]) -> String {
        let chips = Chips { roles: self.roles.clone(), with_names: false };
        Chip::line(&chips.of_test(code))
    }

    fn command(&self, at: BlockAt, command: &Command) -> CommandDetails {
        let def = self.roles.catalog.and_then(|catalog| catalog.def_of(command));
        let (kind, count) = (command.kind(), command.args.len());
        let next = def.and_then(|def| def.args.get(count));
        let can_add = kind == CommandKind::CallMachine || kind == CommandKind::Game && def.is_none();
        let range = def.map(|def| (def.required_args(), def.args.len()));
        let wrong = range.filter(|(required, most)| !(*required..=*most).contains(&count));
        CommandDetails {
            block: at,
            what: match kind {
                CommandKind::Game => CommandWhat::Game,
                CommandKind::CallMachine => CommandWhat::Call { machine: command.id.to_string() },
                CommandKind::Return => CommandWhat::Return,
                CommandKind::Other => CommandWhat::Other,
            },
            name: self.roles.command_name(command),
            bank: command.bank,
            id: command.id,
            comment: def.and_then(|def| def.comment.clone()).filter(|comment| !comment.is_empty()),
            count_warning: wrong.map(|(required, most)| {
                self.roles.words.format("ESD_States_Arg_Count_TT", &[&count, &required, &most])
            }),
            args: (0..count).map(|index| self.arg(command, def, index)).collect(),
            next_arg: match next {
                Some(next) => Some(next.name.clone().unwrap_or_default()),
                None => can_add.then(String::new),
            },
            is_first: true,
            is_last: true,
        }
    }

    fn arg(&self, command: &Command, def: Option<&CallDef>, index: usize) -> ArgDetails {
        let arg = def.and_then(|def| def.args.get(index));
        let code = &command.args[index];
        let root = Expr::decode(code);
        let value = root.as_ref().filter(|root| root.strip().is_literal()).and_then(|root| {
            let (_, path) = root.literals().next()?;
            self.value(root, path, Some((command, index)))
        });
        ArgDetails {
            name: arg.and_then(|arg| arg.name.clone()).unwrap_or_else(|| format!("arg{index}")),
            what: arg.map(type_and_role),
            comment: arg.and_then(|arg| arg.comment.clone()),
            is_optional: arg.is_some_and(|arg| arg.optional),
            can_remove: index + 1 == command.args.len() && arg.is_none_or(|arg| arg.optional),
            value,
            expression: self.expression(code, Some((command, index))),
        }
    }

    /// `of`: the command whose argument it is, and which.
    fn expression(&self, code: &[u8], of: Option<(&Command, usize)>) -> Expression {
        let root = Expr::decode(code);
        let mut lines = Vec::new();
        let mut values = Vec::new();
        if let Some(root) = &root {
            self.code_lines(root, 0, &mut lines);
            if !root.strip().is_literal() {
                values.extend(root.literals().filter_map(|(_, path)| self.value(root, path, of)));
            }
        }
        let arg = of.and_then(|(command, index)| self.roles.catalog?.def_of(command)?.args.get(index));
        Expression {
            text: root.as_ref().map(|root| as_text(root, self.roles.catalog, arg)),
            values,
            bytes: hex(code),
            code: lines,
        }
    }

    fn code_lines(&self, expr: &Expr, depth: usize, lines: &mut Vec<CodeLine>) {
        let words = &self.roles.words;
        let count = expr.call_args().len();
        let text = match expr {
            Expr::Call(_) => match expr.function_id() {
                Some(id) => format!("{} (f{id}, {count} args)", self.roles.function_name(expr)),
                None => format!("call ({count} args)"),
            },
            Expr::Binary { op, .. } => binary_name(*op).to_owned(),
            Expr::Unary { op: SEPARATOR, .. } => words.get("ESD_Properties_Op_A6").to_owned(),
            Expr::Unary { op: STOP_IF_FALSE, .. } => words.get("ESD_Properties_Op_B7").to_owned(),
            Expr::Unary { op: MACHINE_ARG, .. } => "arg".to_owned(),
            Expr::Unary { op: op @ STORE..=0xAE, .. } => format!("r{} =", op - STORE),
            Expr::Unary { op, .. } => format!("op{op:02X}"),
            _ => expr.text(),
        };
        lines.push(CodeLine { depth, op: format!("{:02X}", op_of(expr)), text });
        let inside = if matches!(expr, Expr::Call(_)) { expr.call_args() } else { expr.children() };
        for part in inside {
            self.code_lines(part, depth + 1, lines);
        }
    }

    fn value(&self, root: &Expr, path: Vec<usize>, of: Option<(&Command, usize)>) -> Option<Value> {
        let node = root.at(&path)?;
        let (label, arg) = self.context(root, &path, of);
        let usage = self.roles.usage_at(root, &path, of);
        let text = match node {
            Expr::Int { value, .. } => value.to_string(),
            Expr::Float(value) => sb_params::format_f32(*value),
            Expr::Double(value) => sb_params::format_f64(*value),
            Expr::Text(text) => text.clone(),
            _ => return None,
        };
        let enum_def = arg.as_ref().and_then(|arg| self.roles.catalog?.enum_of(arg));
        let is_bool = arg.as_ref().is_some_and(|arg| arg.value_type == "bool") && matches!(&*text, "0" | "1");
        let options = enum_def.filter(|_| matches!(node, Expr::Int { .. })).map(|def| {
            let option = |(value, name): (&i64, &String)| EnumOption { value: value.to_string(), name: name.clone() };
            def.values.iter().map(option).collect()
        });
        Some(Value {
            path,
            label,
            what: arg.as_ref().map(super::chips::arg_line),
            comment: arg.and_then(|arg| arg.comment),
            look: match node {
                Expr::Float(_) => ValueLook::Float,
                Expr::Double(_) => ValueLook::Double,
                Expr::Text(_) => ValueLook::Text,
                _ if is_bool => ValueLook::Bool,
                _ => ValueLook::Int,
            },
            text,
            options: options.unwrap_or_default(),
            role: usage.as_ref().map(|usage| self.roles.describe(usage)),
            warning: usage.as_ref().and_then(|usage| self.roles.flag_warning(usage)),
            links: usage.as_ref().map(|usage| self.roles.links(usage)).unwrap_or_default(),
        })
    }

    /// Where a value is used, and what the catalogue says of it there: as an argument, or beside a function that it is
    /// compared with.
    fn context(&self, root: &Expr, path: &[usize], of: Option<(&Command, usize)>) -> (String, Option<ArgDef>) {
        let words = &self.roles.words;
        for end in (0..path.len()).rev() {
            let Some(around) = root.at(&path[..end]) else { break };
            let child = path[end];
            match around {
                Expr::Unary { op: SEPARATOR | STOP_IF_FALSE, .. } => {}
                Expr::Unary { op: op @ STORE..=0xAE, .. } => return (format!("r{} =", op - STORE), None),
                Expr::Call(_) => {
                    let index = child.saturating_sub(1);
                    let def = around.function_id().and_then(|id| self.roles.catalog?.function(id));
                    let arg = def.and_then(|def| def.args.get(index));
                    let name = arg.and_then(|arg| arg.name.clone()).unwrap_or_else(|| format!("arg{index}"));
                    return (format!("{} › {name}", self.roles.function_name(around)), arg.cloned());
                }
                Expr::Binary { op, sides } => {
                    let other = sides[1 - child.min(1)].strip();
                    let text = shortened(&self.line(&other.encode()), 32);
                    let returns = other.function_id().and_then(|id| self.roles.catalog?.function(id)?.returns.clone());
                    let arg = returns.filter(|returns| returns.enum_name.is_some()).map(|returns| ArgDef {
                        name: returns.name,
                        value_type: returns.value_type.unwrap_or_else(|| "enum".to_owned()),
                        enum_name: returns.enum_name,
                        ..ArgDef::default()
                    });
                    let op = binary_name(*op);
                    let label = if child == 1 { format!("{text} {op} …") } else { format!("… {op} {text}") };
                    return (label, arg);
                }
                _ => return (shortened(&self.line(&around.encode()), 32), None),
            }
        }
        let arg = of.and_then(|(command, index)| self.roles.catalog?.def_of(command)?.args.get(index));
        (words.get("ESD_Edit_Value").to_owned(), arg.cloned())
    }
}

/// The byte that stands for the operation itself.
fn op_of(expr: &Expr) -> u8 {
    match expr {
        Expr::Int { value, is_long: false } => (value + 64) as u8,
        Expr::Int { is_long: true, .. } => 0x82,
        Expr::Float(_) => 0x80,
        Expr::Double(_) => 0x81,
        Expr::Text(_) => 0xA5,
        Expr::Call(parts) => 0x83 + parts.len() as u8,
        Expr::Binary { op, .. } | Expr::Unary { op, .. } | Expr::Leaf(op) => *op,
    }
}

/// `int · EventFlag`
fn type_and_role(arg: &ArgDef) -> String {
    match &arg.role {
        Some(role) => format!("{} · {role}", arg.value_type),
        None => arg.value_type.clone(),
    }
}

/// The test of a condition, or an argument of a command.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEsdExpression")]
pub struct OfExpression {
    pub view: u32,
    pub block: BlockAt,
    pub arg: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfEsdValue")]
pub struct OfValue {
    pub of: OfExpression,
    pub path: Vec<usize>,
}

/// Its bytes, and for an argument the command with the index.
type CodeOf<'a> = (&'a [u8], Option<(&'a Command, usize)>);

fn code_of<'a>(shown: &Shown<'a>, of: OfExpression) -> Option<CodeOf<'a>> {
    match (shown.locate(of.block)?.block, of.arg) {
        (PlacedBlock::Condition { condition, .. }, None) => Some((&shown.model[condition].evaluator, None)),
        (PlacedBlock::Command { command, .. }, Some(index)) => {
            let command = &shown.model[command];
            Some((command.args.get(index)?, Some((command, index))))
        }
        _ => None,
    }
}

/// Null when it isn't there any more.
fn value(project: &Project, args: OfValue) -> Result<Option<Value>> {
    let Some(shown) = EsdViews::of(project, args.of.view)?.shown(project)? else { return Ok(None) };
    let page = Page { project, roles: Roles::new(project, shown.file)?, shown };
    let found = code_of(&shown, args.of);
    Ok(found.and_then(|(code, of)| page.value(&Expr::decode(code)?, args.path, of)))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CheckEsdText")]
pub struct CheckText {
    pub of: OfExpression,
    /// Null for the text that it has.
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CheckedEsdText")]
pub struct CheckedText {
    pub text: String,
    /// How many bytes it makes.
    pub size: Option<usize>,
    pub is_same: bool,
    /// Why it is no expression, and where, in UTF-16 units.
    pub problem: Option<String>,
    pub position: usize,
}

/// What a text would be as the test or argument.
fn text(project: &Project, args: CheckText) -> Result<CheckedText> {
    let gone = || AppError::not_found(words(project).get("ESD_Edit_Select_Block"));
    let shown = EsdViews::of(project, args.of.view)?.shown(project)?.ok_or_else(gone)?;
    let (code, of) = code_of(&shown, args.of).ok_or_else(gone)?;
    let catalog = Roles::new(project, shown.file)?.catalog;
    let arg = of.and_then(|(command, index)| catalog?.def_of(command)?.args.get(index));
    let text =
        args.text.unwrap_or_else(|| Expr::decode(code).map_or(String::new(), |expr| as_text(&expr, catalog, arg)));
    let made = recompile(code, &text, catalog, arg);
    Ok(CheckedText {
        size: made.as_ref().ok().map(Vec::len),
        is_same: made.as_deref().is_ok_and(|made| made == code),
        position: made.as_ref().err().map_or(0, |error| error.position),
        problem: made.err().map(|error| words(project).get(error.key).to_owned()),
        text,
    })
}

/// What transitions and calls can lead to. There are no `docs`, as it changes with the view as well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdChoices")]
pub struct Choices {
    pub version: u32,
    pub states: Vec<Choice>,
    pub machines: Vec<Choice>,
    /// How many arguments the machine reads that the view shows.
    pub args: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdChoice")]
pub struct Choice {
    /// The ID in the game.
    pub id: String,
    pub label: String,
}

fn choices(project: &Project, args: OfView) -> Result<Choices> {
    let version = project.version();
    let Some(shown) = EsdViews::of(project, args.view)?.shown(project)? else {
        return Ok(Choices { version, states: Vec::new(), machines: Vec::new(), args: 0 });
    };
    let roles = Roles::new(project, shown.file)?;
    let mut states: Vec<_> = shown.states.keys().copied().collect();
    states.sort_unstable();
    let state = |id: i64| {
        let title = roles.words.format("ESD_States_State_Title", &[&id]);
        let label = match shown.file.state_name(shown.machine, id) {
            Some(name) => format!("{title}  {name}"),
            None => title,
        };
        Choice { id: id.to_string(), label }
    };
    let mut machines: Vec<_> = shown.model.machines().keys().copied().collect();
    machines.sort_unstable();
    let machine = |id: i64| Choice { id: id.to_string(), label: roles.machine_title(id) };
    let of_shown: &Machine = shown.states;
    Ok(Choices {
        version,
        states: states.into_iter().map(state).collect(),
        machines: machines.into_iter().map(machine).collect(),
        args: shown.model.arg_count(of_shown),
    })
}

/// What the scripts of a kind can do. It stays as long as the view shows files of the same kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdCatalog")]
pub struct Known {
    pub commands: Vec<KnownCall>,
    pub functions: Vec<KnownCall>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "KnownEsdCall")]
pub struct KnownCall {
    /// 0 for a function.
    pub bank: i32,
    pub id: i32,
    pub name: String,
    pub tip: String,
    /// A file of the game itself uses it.
    pub seen: bool,
}

/// Null for a game or a kind of ESD without a catalogue, and without a file.
fn catalog(project: &Project, args: OfView) -> Result<Option<Known>> {
    let Some(shown) = EsdViews::of(project, args.view)?.shown(project)? else { return Ok(None) };
    let roles = Roles::new(project, shown.file)?;
    let Some(catalog) = roles.catalog else { return Ok(None) };
    let known = |def: &CallDef, id: String| {
        let args = def.args.iter().map(|arg| format!("{}: {}", arg.name.as_deref().unwrap_or("?"), arg.value_type));
        let unseen = (!def.seen).then(|| roles.words.get("ESD_Edit_Unseen_TT").to_owned());
        let first = format!("{id}  ({})", args.collect::<Vec<_>>().join(", "));
        let lines: Vec<_> = [Some(first), def.comment.clone(), unseen].into_iter().flatten().collect();
        Some(KnownCall { bank: def.bank, id: def.id, name: def.name.clone()?, tip: lines.join("\n"), seen: def.seen })
    };
    let sorted = |mut calls: Vec<KnownCall>| {
        calls.sort_by(|a, b| a.name.cmp(&b.name));
        calls
    };
    let commands = catalog.commands.values().filter_map(|def| known(def, format!("{}:{}", def.bank, def.id)));
    let functions = catalog.functions.values().filter_map(|def| known(def, format!("f{}", def.id)));
    Ok(Some(Known { commands: sorted(commands.collect()), functions: sorted(functions.collect()) }))
}
