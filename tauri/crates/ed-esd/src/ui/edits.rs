//! Edits of the blocks and machines that a view shows (`EsdEditCommands.cs`).

use std::sync::Arc;

use sb_contract::{AppError, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::place::{Place, PlacedBlock};
use super::roles::Roles;
use super::views::{as_text, parse_id, BlockAt, EsdViews};
use super::words;
use crate::esd_core::bank::edit;
use crate::esd_core::catalog::{ArgDef, CallDef, KindCatalog};
use crate::esd_core::checks::transitions_to;
use crate::esd_core::expr::{is_binary, set_literal, Expr, Literal, ALWAYS, CALL_STATUS, MACHINE_ARG, NEVER};
use crate::esd_core::expr_text::{new_call, recompile, replace_at, wrap};
use crate::esd_core::layout::{CommandsOf, ConditionsOf};
use crate::esd_core::structure_edit::{self as whole, NewState, Refusal};
use crate::esd_core::{Block, Command, CommandId, Condition, ConditionId, Editing, EsdModel, State};

pub(super) fn register(r: &mut Registry) {
    r.edit("esd/block/edit", edit_block);
    r.edit("esd/machine/edit", edit_machine);
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditOfEsdBlock")]
pub struct EditOfBlock {
    pub view: u32,
    /// Null for the selected one.
    pub block: Option<BlockAt>,
    pub edit: BlockEdit,
}

/// What is done with a block. What it adds is selected afterwards.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "EsdBlockEdit")]
pub enum BlockEdit {
    /// An empty state behind the state of the block, or behind all.
    AddState,
    Duplicate,
    Delete,
    MoveUp,
    MoveDown,
    /// Of a state, as the next four.
    InsertStateAfter,
    AddBranch,
    InsertCall {
        machine: String,
    },
    RemoveStep,
    AddTransition,
    AddCommand {
        command: NewCommand,
        place: CommandPlace,
    },
    /// Of a command: before another one, or at the end of the commands on entry of a state or of those of a condition.
    MoveTo {
        to: BlockAt,
    },
    /// Of a condition, as the next four. The target can be none.
    MakeUnique,
    SetAlways,
    SetNever,
    SetTarget {
        state: Option<String>,
    },
    AddSubcondition,
    /// The test of a condition or an argument of a command as text.
    SetText {
        arg: Option<usize>,
        text: String,
    },
    /// One value in it.
    SetValue {
        arg: Option<usize>,
        path: Vec<usize>,
        text: String,
    },
    /// Puts an expression in place of the one at a path, or an operator around it. Without a path into a test: an operator
    /// goes around it, and everything else is asked for as well, unless the test is only a number.
    PutExpression {
        arg: Option<usize>,
        path: Option<Vec<usize>>,
        expression: NewExpression,
    },
    /// Of a command, as the rest.
    ChangeCommand {
        bank: i32,
        id: i32,
    },
    SetMachine {
        machine: String,
    },
    AddArgument,
    RemoveArgument {
        arg: usize,
    },
    /// Adds the arguments that it must have, and removes those that the catalogue hasn't.
    FixArguments,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "NewEsdCommand")]
pub enum NewCommand {
    Known {
        bank: i32,
        id: i32,
    },
    /// `with_args`: with 0 for every argument that the machine reads.
    Call {
        machine: String,
        with_args: bool,
    },
    Return,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "EsdCommandPlace")]
pub enum CommandPlace {
    /// At the end of a list of the state or condition.
    Entry,
    During,
    Exit,
    Pass,
    /// Behind the command, or at the end of the commands on entry of the state or of those of the condition.
    Behind,
    /// As `Behind`, but before the command.
    Before,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "NewEsdExpression")]
pub enum NewExpression {
    Function { id: i32 },
    Operator { op: u8 },
    Int,
    Float,
    Text,
    Arg { index: i32 },
    CallStatus,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditOfEsdMachine")]
pub struct EditOfMachine {
    pub view: u32,
    pub edit: MachineEdit,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "EsdMachineEdit")]
pub enum MachineEdit {
    New,
    Duplicate {
        #[serde(with = "as_text")]
        #[ts(type = "string")]
        machine: i64,
    },
    Delete {
        #[serde(with = "as_text")]
        #[ts(type = "string")]
        machine: i64,
    },
}

/// What the view shows after an edit.
enum Then {
    /// What it did.
    Stay,
    Select(BlockAt),
    /// No block.
    Nothing,
}

fn select(block: Block, state: i64) -> Then {
    Then::Select(BlockAt { block: block.uid(), state })
}

/// The name of the step in the history: a key.
fn name_of(edit: &BlockEdit, place: Option<&Place>) -> &'static str {
    let is_state = place.is_some_and(|place| place.block == PlacedBlock::State);
    match edit {
        BlockEdit::AddState => "ESD_Edit_Add_State",
        BlockEdit::Duplicate if is_state => "ESD_Edit_Duplicate_State",
        BlockEdit::Duplicate => "ESD_Edit_Duplicate",
        BlockEdit::Delete if is_state => "ESD_Edit_Delete_State",
        BlockEdit::Delete => "ESD_Edit_Delete",
        BlockEdit::MoveUp => "ESD_Edit_Move_Up",
        BlockEdit::MoveDown => "ESD_Edit_Move_Down",
        BlockEdit::InsertStateAfter => "ESD_Edit_Insert_State_After",
        BlockEdit::AddBranch => "ESD_Edit_Add_Branch",
        BlockEdit::InsertCall { .. } => "ESD_Edit_Insert_Call",
        BlockEdit::RemoveStep => "ESD_Edit_Remove_Step",
        BlockEdit::AddTransition => "ESD_Edit_Add_Transition",
        BlockEdit::AddCommand { .. } => "ESD_Step_Insert_Command",
        BlockEdit::MoveTo { .. } => "ESD_Step_Move_Command",
        BlockEdit::MakeUnique => "ESD_Edit_Make_Unique",
        BlockEdit::SetAlways => "ESD_Edit_Set_Always",
        BlockEdit::SetNever => "ESD_Edit_Set_Never",
        BlockEdit::SetTarget { .. } => "ESD_Step_Set_Target",
        BlockEdit::AddSubcondition => "ESD_Edit_Add_Subcondition",
        BlockEdit::SetText { arg: None, .. }
        | BlockEdit::SetValue { arg: None, .. }
        | BlockEdit::PutExpression { arg: None, .. } => "ESD_Step_Set_Test",
        BlockEdit::SetText { .. } | BlockEdit::SetValue { .. } | BlockEdit::PutExpression { .. } => "ESD_Step_Set_Arg",
        BlockEdit::ChangeCommand { .. } => "ESD_Step_Change_Command",
        BlockEdit::SetMachine { .. } => "ESD_Step_Set_Machine",
        BlockEdit::AddArgument => "ESD_Properties_Add_Arg",
        BlockEdit::RemoveArgument { .. } => "ESD_Step_Remove_Arg",
        BlockEdit::FixArguments => "ESD_Properties_Fix_Args",
    }
}

fn edit_block(project: &mut Project, args: EditOfBlock) -> Result<()> {
    let EditOfBlock { view, block, edit: wanted } = args;
    project.take_back()?;
    let Some(shown) = EsdViews::of(project, view)?.shown(project)? else {
        return Err(AppError::invalid(words(project).get("ESD_States_No_Machine")));
    };
    let place = match block {
        Some(at) => shown.locate(at),
        None => shown.selected(),
    };
    let work = Work {
        machine: shown.machine,
        place,
        catalog: Roles::new(project, shown.file)?.catalog.cloned(),
        words: words(project),
    };
    let (file, name) = (shown.file.id, name_of(&wanted, place.as_ref()));
    let done = edit(project, view, file, name, |edit| work.run(edit, wanted))?;
    match done.map(|(then, _)| then) {
        None | Some(Then::Stay) => Ok(()),
        Some(Then::Select(at)) => EsdViews::select(project, view, Some(at)),
        Some(Then::Nothing) => EsdViews::select(project, view, None),
    }
}

fn edit_machine(project: &mut Project, args: EditOfMachine) -> Result<()> {
    let EditOfMachine { view, edit: wanted } = args;
    project.take_back()?;
    let Some(file) = EsdViews::of(project, view)?.file(project)? else {
        return Err(AppError::invalid(words(project).get("ESD_MachineList_No_File")));
    };
    let (file, is_des, words) = (file.id, file.is_dlse, words(project));
    let (name, is_deletion) = match wanted {
        MachineEdit::New => ("ESD_Edit_New_Machine", false),
        MachineEdit::Duplicate { .. } => ("ESD_Edit_Duplicate_Machine", false),
        MachineEdit::Delete { .. } => ("ESD_Edit_Delete_Machine", true),
    };
    let made = edit(project, view, file, name, |edit| {
        let made = match wanted {
            // Demon's Souls has no calls, so a machine is one that the game starts
            MachineEdit::New if is_des => Ok(whole::new_entry_machine(edit)),
            MachineEdit::New => whole::new_machine(edit),
            MachineEdit::Duplicate { machine } => whole::duplicate_machine(edit, machine),
            MachineEdit::Delete { machine } => whole::delete_machine(edit, machine).map(|()| machine),
        };
        made.map_err(|refusal| refused(&words, refusal))
    })?;
    // A view of a machine that is gone shows the first one
    match made {
        Some((machine, _)) if !is_deletion => EsdViews::select_machine(project, view, machine),
        _ => Ok(()),
    }
}

fn refused(words: &Localization, refusal: Refusal) -> AppError {
    AppError::refused(words.get(refusal.key()))
}

/// An edit of one machine.
struct Work {
    machine: i64,
    /// The block that it is about.
    place: Option<Place>,
    catalog: Option<KindCatalog>,
    words: Arc<Localization>,
}

impl Work {
    fn run(&self, edit: &mut Editing, wanted: BlockEdit) -> Result<Then> {
        let state = self.place.map(|place| place.state_id);
        match wanted {
            BlockEdit::AddState => {
                let Some(states) = edit.machine(self.machine) else { return Err(self.refuse("ESD_Edit_No_Machine")) };
                let id = whole::next_state_id(states);
                let new = edit.add_state(State::default());
                edit.insert_state(self.machine, id, new, state);
                Ok(select(Block::State(new), id))
            }
            BlockEdit::Duplicate => self.duplicate(edit),
            BlockEdit::Delete => self.delete(edit),
            BlockEdit::MoveUp => self.step(edit, true),
            BlockEdit::MoveDown => self.step(edit, false),
            BlockEdit::InsertStateAfter => self.made(whole::insert_after(edit, self.machine, self.state()?)),
            BlockEdit::AddBranch => self.made(whole::add_branch(edit, self.machine, self.state()?)),
            BlockEdit::InsertCall { machine } => {
                self.made(whole::insert_call(edit, self.machine, self.state()?, parse_id(&machine)?))
            }
            BlockEdit::RemoveStep => {
                let removed = whole::remove_step(edit, self.machine, self.state()?);
                removed.map(|_| Then::Nothing).map_err(|refusal| refused(&self.words, refusal))
            }
            BlockEdit::AddTransition => {
                let place = self.place()?;
                Ok(add_condition(edit, ConditionsOf::State(place.state), place.state_id))
            }
            BlockEdit::AddCommand { command, place } => {
                let command = self.new_command(edit, &command)?;
                let (list, index) = self.list_for(edit, place)?;
                let command = edit.add_command(command);
                list.get_mut(edit).insert(index, command);
                Ok(select(Block::Command(command), self.place()?.state_id))
            }
            BlockEdit::MoveTo { to } => self.move_to(edit, to),
            BlockEdit::MakeUnique => {
                let (condition, list, index) = self.condition()?;
                let copy = edit.clone_condition(condition);
                list.get_mut(edit)[index] = copy;
                Ok(select(Block::Condition(copy), self.place()?.state_id))
            }
            BlockEdit::SetAlways => self.set_code(edit, None, ALWAYS.to_vec()),
            BlockEdit::SetNever => self.set_code(edit, None, NEVER.to_vec()),
            BlockEdit::SetTarget { state } => {
                let target = state.as_deref().map(parse_id).transpose()?;
                let (condition, ..) = self.condition()?;
                if edit[condition].target != target {
                    edit.condition_mut(condition).target = target;
                }
                Ok(Then::Stay)
            }
            BlockEdit::AddSubcondition => {
                let (condition, ..) = self.condition()?;
                Ok(add_condition(edit, ConditionsOf::Condition(condition), self.place()?.state_id))
            }
            BlockEdit::SetText { arg, text } => {
                let code = self.code(edit, arg)?;
                let def = self.arg_def(edit, arg);
                let code = recompile(code, &text, self.catalog.as_ref(), def).map_err(|error| {
                    let why = self.words.get(error.key);
                    AppError::invalid(self.words.format("ESD_Properties_Text_Not_Applied", &[&why]))
                })?;
                self.set_code(edit, arg, code)
            }
            BlockEdit::SetValue { arg, path, text } => {
                let code = self.code(edit, arg)?;
                let root = Expr::decode(code);
                let old =
                    root.as_ref().and_then(|root| root.at(&path)).ok_or_else(|| self.refuse("ESD_Edit_No_Change"))?;
                let value = self.parse_value(old, &text)?;
                let code = set_literal(code, &path, value);
                let code = code.ok_or_else(|| self.not_a_number(old, &text))?;
                self.set_code(edit, arg, code)
            }
            BlockEdit::PutExpression { arg, path, expression } => self.put(edit, arg, path, &expression),
            BlockEdit::ChangeCommand { bank, id } => self.change_command(edit, bank, id),
            BlockEdit::SetMachine { machine } => {
                let (command, ..) = self.command()?;
                let machine = self.callee(edit, &machine)?;
                if edit[command].callee().is_some_and(|callee| callee != i64::from(machine)) {
                    edit.command_mut(command).id = machine;
                }
                Ok(Then::Stay)
            }
            BlockEdit::AddArgument => {
                let (command, ..) = self.command()?;
                let next = self.def_of(edit, command).and_then(|def| def.args.get(edit[command].args.len()));
                let value = Expr::default_of(next.map_or("int", |arg| &arg.value_type));
                edit.command_mut(command).args.push(value.encode());
                Ok(Then::Stay)
            }
            BlockEdit::RemoveArgument { arg } => {
                let (command, ..) = self.command()?;
                if arg < edit[command].args.len() {
                    edit.command_mut(command).args.remove(arg);
                }
                Ok(Then::Stay)
            }
            BlockEdit::FixArguments => {
                let (command, ..) = self.command()?;
                let Some(def) = self.def_of(edit, command) else { return Ok(Then::Stay) };
                let count = edit[command].args.len();
                if !(def.required_args()..=def.args.len()).contains(&count) {
                    let args = &mut edit.command_mut(command).args;
                    args.truncate(def.args.len());
                    let missing = def.args.iter().take(def.required_args()).skip(args.len());
                    args.extend(missing.map(|arg| Expr::default_of(&arg.value_type).encode()));
                }
                Ok(Then::Stay)
            }
        }
    }

    fn refuse(&self, key: &str) -> AppError {
        AppError::refused(self.words.get(key))
    }

    fn place(&self) -> Result<Place> {
        self.place.ok_or_else(|| self.refuse("ESD_Edit_Select_Block"))
    }

    /// The ID of the state that the edit is about.
    fn state(&self) -> Result<i64> {
        self.place().map(|place| place.state_id)
    }

    fn command(&self) -> Result<(CommandId, CommandsOf, usize)> {
        match self.place()?.block {
            PlacedBlock::Command { command, list, index } => Ok((command, list, index)),
            _ => Err(self.refuse("ESD_Edit_No_Command")),
        }
    }

    fn condition(&self) -> Result<(ConditionId, ConditionsOf, usize)> {
        match self.place()?.block {
            PlacedBlock::Condition { condition, list, index } => Ok((condition, list, index)),
            _ => Err(self.refuse("ESD_Edit_Select_Block")),
        }
    }

    fn made(&self, made: std::result::Result<NewState, Refusal>) -> Result<Then> {
        made.map(|NewState { id, state }| select(Block::State(state), id))
            .map_err(|refusal| refused(&self.words, refusal))
    }

    fn duplicate(&self, edit: &mut Editing) -> Result<Then> {
        let place = self.place()?;
        Ok(match place.block {
            PlacedBlock::State => {
                let Some(states) = edit.machine(self.machine) else { return Err(self.refuse("ESD_Edit_No_Machine")) };
                let id = whole::next_state_id(states);
                let copy = edit.clone_state(place.state);
                edit.insert_state(self.machine, id, copy, Some(place.state_id));
                select(Block::State(copy), id)
            }
            PlacedBlock::Command { command, list, index } => {
                let copy = edit.clone_command(command);
                list.get_mut(edit).insert(index + 1, copy);
                select(Block::Command(copy), place.state_id)
            }
            PlacedBlock::Condition { condition, list, index } => {
                let copy = edit.clone_condition(condition);
                list.get_mut(edit).insert(index + 1, copy);
                select(Block::Condition(copy), place.state_id)
            }
        })
    }

    fn delete(&self, edit: &mut Editing) -> Result<Then> {
        let place = self.place()?;
        match place.block {
            PlacedBlock::State => {
                if let Some(refusal) = delete_state_refusal(edit, self.machine, place.state_id, &self.words) {
                    return Err(AppError::refused(refusal));
                }
                edit.remove_state(self.machine, place.state_id);
                return Ok(Then::Nothing);
            }
            PlacedBlock::Command { list, index, .. } => drop(list.get_mut(edit).remove(index)),
            PlacedBlock::Condition { list, index, .. } => drop(list.get_mut(edit).remove(index)),
        }
        Ok(select(Block::State(place.state), place.state_id))
    }

    /// Changes places with the one before or after it. Nothing happens at the ends, nor with a state.
    fn step(&self, edit: &mut Editing, up: bool) -> Result<Then> {
        let other = |index: usize| if up { index.checked_sub(1) } else { Some(index + 1) };
        match self.place()?.block {
            PlacedBlock::State => {}
            PlacedBlock::Command { list, index, .. } => {
                if let Some(to) = other(index).filter(|to| *to < list.get(edit).len()) {
                    list.get_mut(edit).swap(index, to);
                }
            }
            PlacedBlock::Condition { list, index, .. } => {
                if let Some(to) = other(index).filter(|to| *to < list.get(edit).len()) {
                    list.get_mut(edit).swap(index, to);
                }
            }
        }
        Ok(Then::Stay)
    }

    fn move_to(&self, edit: &mut Editing, to: BlockAt) -> Result<Then> {
        let (command, from, index) = self.command()?;
        let Some(states) = edit.machine(self.machine) else { return Err(self.refuse("ESD_Edit_No_Machine")) };
        let target = super::place::locate(edit, states, to).ok_or_else(|| self.refuse("ESD_Edit_No_State"))?;
        let (list, to_index) = drop_target(edit, &target);
        match whole::move_command(edit, from, index, list, to_index) {
            Ok(()) => Ok(select(Block::Command(command), target.state_id)),
            Err(Refusal::NoChange) => Ok(Then::Stay),
            Err(refusal) => Err(refused(&self.words, refusal)),
        }
    }

    fn list_for(&self, model: &EsdModel, place: CommandPlace) -> Result<(CommandsOf, usize)> {
        let of = self.place()?;
        let list = match place {
            CommandPlace::Entry => CommandsOf::Entry(of.state),
            CommandPlace::During => CommandsOf::During(of.state),
            CommandPlace::Exit => CommandsOf::Exit(of.state),
            CommandPlace::Pass => CommandsOf::Pass(self.condition()?.0),
            CommandPlace::Before => return Ok(drop_target(model, &of)),
            CommandPlace::Behind => {
                let (list, index) = drop_target(model, &of);
                let is_command = matches!(of.block, PlacedBlock::Command { .. });
                return Ok((list, index + usize::from(is_command)));
            }
        };
        Ok((list, list.get(model).len()))
    }

    fn callee(&self, model: &EsdModel, machine: &str) -> Result<i32> {
        let id = parse_id(machine)?;
        let id = Some(id).filter(|id| model.machine(*id).is_some()).and_then(|id| i32::try_from(id).ok());
        id.ok_or_else(|| self.refuse("ESD_Edit_No_Machine"))
    }

    fn new_command(&self, model: &EsdModel, command: &NewCommand) -> Result<Command> {
        Ok(match command {
            NewCommand::Known { bank, id } => {
                let def = self.catalog.as_ref().and_then(|catalog| catalog.command(*bank, *id));
                let args = def.into_iter().flat_map(|def| &def.args).filter(|arg| !arg.optional);
                Command::new(*bank, *id, args.map(|arg| Expr::default_of(&arg.value_type).encode()).collect())
            }
            NewCommand::Call { machine, with_args } => {
                let id = self.callee(model, machine)?;
                let read =
                    model.machine(id.into()).filter(|_| *with_args).map_or(0, |machine| model.arg_count(machine));
                Command::new(6, id, vec![Expr::int(0).encode(); read])
            }
            NewCommand::Return => Command::new(7, -1, vec![Expr::int(0).encode()]),
        })
    }

    fn def_of(&self, model: &EsdModel, command: CommandId) -> Option<&CallDef> {
        self.catalog.as_ref()?.def_of(&model[command])
    }

    /// The argument in the catalogue.
    fn arg_def(&self, model: &EsdModel, arg: Option<usize>) -> Option<&ArgDef> {
        self.def_of(model, self.command().ok()?.0)?.args.get(arg?)
    }

    /// The bytecode of an argument of the command, or of the test of the condition.
    fn code<'a>(&self, model: &'a EsdModel, arg: Option<usize>) -> Result<&'a [u8]> {
        match arg {
            Some(arg) => {
                let code = model[self.command()?.0].args.get(arg);
                code.map(Vec::as_slice).ok_or_else(|| self.refuse("ESD_Edit_No_Command"))
            }
            None => Ok(&model[self.condition()?.0].evaluator),
        }
    }

    fn set_code(&self, edit: &mut Editing, arg: Option<usize>, code: Vec<u8>) -> Result<Then> {
        if self.code(edit, arg)? != code {
            match arg {
                Some(arg) => edit.command_mut(self.command()?.0).args[arg] = code,
                None => edit.condition_mut(self.condition()?.0).evaluator = code,
            }
        }
        Ok(Then::Stay)
    }

    fn parse_value(&self, old: &Expr, text: &str) -> Result<Literal> {
        let trimmed = text.trim();
        let value = match old {
            Expr::Text(_) => Some(Literal::Text(text.to_owned())),
            Expr::Int { .. } => parse_int(trimmed).map(Literal::Int),
            _ => trimmed.parse::<f64>().ok().filter(|value| value.is_finite()).map(Literal::Real),
        };
        value.ok_or_else(|| self.not_a_number(old, text))
    }

    fn not_a_number(&self, old: &Expr, text: &str) -> AppError {
        let key = match old {
            Expr::Int { .. } => "ESD_Properties_Not_An_Int",
            _ => "ESD_Properties_Not_A_Number",
        };
        AppError::invalid(self.words.format(key, &[&text]))
    }

    fn put(
        &self,
        edit: &mut Editing,
        arg: Option<usize>,
        path: Option<Vec<usize>>,
        expression: &NewExpression,
    ) -> Result<Then> {
        let code = self.code(edit, arg)?;
        let Some(root) = Expr::decode(code) else { return Err(self.refuse("ESD_Properties_Undecoded")) };
        let at = root.at(path.as_deref().unwrap_or_default()).ok_or_else(|| self.refuse("ESD_Edit_No_Change"))?;
        let node = match self.new_expression(expression, at) {
            Some(node) if path.is_some() || matches!(expression, NewExpression::Operator { .. }) => node,
            Some(node) if root.constant().is_some() => node,
            Some(node) => Expr::binary(0x98, root.clone(), node),
            None => return Ok(Then::Stay),
        };
        let code = replace_at(code, path.as_deref().unwrap_or_default(), node);
        self.set_code(edit, arg, code.ok_or_else(|| self.refuse("ESD_Text_Too_Deep"))?)
    }

    /// `at`: what is there now.
    fn new_expression(&self, expression: &NewExpression, at: &Expr) -> Option<Expr> {
        Some(match expression {
            NewExpression::Function { id } => new_call(self.catalog.as_ref()?.function(*id)?),
            NewExpression::Operator { op } if is_binary(*op) => wrap(at.clone(), *op),
            NewExpression::Operator { .. } => return None,
            NewExpression::Int => Expr::int(0),
            NewExpression::Float => Expr::default_of("float"),
            NewExpression::Text => Expr::default_of("string"),
            NewExpression::Arg { index } => Expr::unary(MACHINE_ARG, Expr::int(*index)),
            NewExpression::CallStatus => Expr::Leaf(CALL_STATUS),
        })
    }

    /// Makes a command of the game another one. An argument stays when the new command has the same kind of value at its
    /// place. The others get their default, those that are optional only as far as the old command had arguments.
    fn change_command(&self, edit: &mut Editing, bank: i32, id: i32) -> Result<Then> {
        let (command, ..) = self.command()?;
        let def = self.catalog.as_ref().and_then(|catalog| catalog.command(bank, id));
        let def = def.ok_or_else(|| self.refuse("ESD_Edit_No_Command"))?;
        let old = &edit[command];
        if (old.bank, old.id) == (bank, id) {
            return Ok(Then::Stay);
        }
        let old_def = self.def_of(edit, command);
        let keep = |index: usize, arg: &ArgDef| -> Option<Vec<u8>> {
            let default = || Expr::default_of(&arg.value_type).encode();
            let Some(code) = old.args.get(index) else { return (!arg.optional).then(default) };
            let had = match old_def.and_then(|def| def.args.get(index)) {
                Some(had) => Some(value_group(&had.value_type)),
                None => group_of(code),
            };
            let stays = had.is_none_or(|had| had == value_group(&arg.value_type));
            Some(if stays { code.clone() } else { default() })
        };
        let args = def.args.iter().enumerate().map_while(|(index, arg)| keep(index, arg)).collect();
        *edit.command_mut(command) = Command::new(bank, id, args);
        Ok(Then::Stay)
    }
}

/// Why a state can't be deleted: the machine starts there, or transitions still go to it.
pub(super) fn delete_state_refusal(model: &EsdModel, machine: i64, state: i64, words: &Localization) -> Option<String> {
    if state == 0 {
        return Some(words.get("ESD_Edit_Delete_Start_Refused").to_owned());
    }
    let count = transitions_to(model, model.machine(machine)?, state);
    (count > 0).then(|| words.format("ESD_Edit_Delete_Targeted_Refused", &[&state, &count]))
}

/// Where a command goes that is dropped on a block.
fn drop_target(model: &EsdModel, on: &Place) -> (CommandsOf, usize) {
    let end = |list: CommandsOf| (list, list.get(model).len());
    match on.block {
        PlacedBlock::State => end(CommandsOf::Entry(on.state)),
        PlacedBlock::Command { list, index, .. } => (list, index),
        PlacedBlock::Condition { condition, .. } => end(CommandsOf::Pass(condition)),
    }
}

/// A transition to the state itself that is never taken, until its test and target are set.
fn add_condition(edit: &mut Editing, list: ConditionsOf, state: i64) -> Then {
    let condition = Condition { target: Some(state), evaluator: NEVER.to_vec(), ..Condition::default() };
    let condition = edit.add_condition(condition);
    list.get_mut(edit).push(condition);
    select(Block::Condition(condition), state)
}

/// Decimal, or hexadecimal with `0x`, in the range of 32 bits.
fn parse_int(text: &str) -> Option<i64> {
    let (is_negative, digits) = text.strip_prefix('-').map_or((false, text), |rest| (true, rest));
    let hex = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X"));
    let value = match hex {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => digits.parse().ok()?,
    };
    let value = if is_negative { -value } else { value };
    i32::try_from(value).ok().map(i64::from)
}

/// Kinds of values that can stand for each other.
fn value_group(value_type: &str) -> &'static str {
    match value_type {
        "float" => "float",
        "string" => "string",
        _ => "int",
    }
}

/// `None` for bytes that aren't a single value.
fn group_of(code: &[u8]) -> Option<&'static str> {
    match Expr::decode(code)?.strip() {
        Expr::Int { .. } => Some("int"),
        Expr::Float(_) | Expr::Double(_) => Some("float"),
        Expr::Text(_) => Some("string"),
        _ => None,
    }
}
