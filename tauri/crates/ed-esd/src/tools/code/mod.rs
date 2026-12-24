//! The Code window: an ESD as a script that can be edited (`EsdScript.cs`, `EsdCodeView.cs`).
//!
//! ```text
//! # what the user calls the machine, only to be read
//! def x11(arg0):                       # x<n>: a sub-machine; m<ID>: any other
//!     # the comment of the state
//!     state 0:                         # commands on entry, those of while: and exit:, then the transitions
//!         ClearTalkListData()
//!         if GetTalkListEntryResult() == 1:
//!             OpenRegularShop(0, 99)   # commands of the transition, then the transitions in it, then where it leads:
//!             state 2:                 # a state that nothing else leads to,
//!                 ...
//!         elif arg0 > 2: goto 0        # or a jump
//!         else:                        # always taken
//!             goto 5
//!     state 5:                         # without transitions a state goes on to the next one
//!         return 0
//!         stop                         # and this one doesn't
//! ```
//!
//! How the states are placed is found out by [`structure`](crate::esd_core::structure). The text and what is read from it know nothing
//! of projects: [`write`] and [`read`].

mod hover;
mod names;
mod read;
mod write;

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_core::script_docs::ScriptHover;
use sb_edit::Edit;
use sb_project::project_model::{Aliases, ProjectModel};
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use names::{machine_id, machine_name, CodeNames, NoCommand};
pub use read::{read, CodeProblem, ReadCode, ReadCommand, ReadCondition, ReadMachine, ReadState};
pub use write::{expression, write, Code, MachineLines, Notes};

use super::{words, Tools};
use crate::esd_core::bank::{change_comments, edit_named, write_comments, EsdBank, EsdFile};
use crate::esd_core::catalog::{CallDef, KindCatalog};
use crate::esd_core::expr_text::function_name;
use crate::esd_core::{Block, CommandId, Condition, ConditionId, Editing, EsdModel, Machine, ObjectId, State, StateId};
use crate::ui::{BlockAt, EsdViews, OfView};

pub(super) fn register(r: &mut Registry) {
    r.query("esd/code/words", |project, args: OfView| code_words(project, args.view));
    r.query("esd/code/text", |project, args: OfView| code_text(project, args.view));
    r.edit("esd/code/apply", |project, args: ApplyCode| apply(project, &args));
    r.task("esd/code/write-comments", |cx, args: OfCode| write_comments(&cx, args.file));
    r.edit("esd/code/select", select);
    r.edit("esd/code/follow", follow);
    r.query("esd/code/hover", hover);
}

/// The last script of a view that was applied: its document, and the version that this gave it.
pub(super) type LastApplied = (DocId, u32);

fn catalog_of<'a>(project: &'a Project, file: &EsdFile) -> Result<Option<&'a KindCatalog>> {
    let bank = project.parts.get::<EsdBank>()?;
    let kind = bank.container(file.container)?.kind;
    Ok(bank.catalog.as_ref().and_then(|catalog| catalog.of(kind)))
}

/// What the scripts of a kind are written with.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EsdCodeWords")]
pub struct CodeWords {
    pub commands: Vec<CodeWord>,
    pub functions: Vec<CodeWord>,
}

/// One that has a name of its own.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EsdCodeWord")]
pub struct CodeWord {
    pub name: String,
    /// `GiveSpEffect(effect, [mode])` and what the catalogue says of it.
    pub signature: String,
}

fn code_word(name: &str, def: &CallDef) -> CodeWord {
    let args = def.args.iter().map(|arg| {
        let name = arg.name.as_deref().unwrap_or_default();
        if arg.optional {
            format!("[{name}]")
        } else {
            name.to_owned()
        }
    });
    let mut signature = format!("{name}({})", args.collect::<Vec<_>>().join(", "));
    if let Some(comment) = def.comment.as_deref().filter(|comment| !comment.is_empty()) {
        signature += &format!("  {comment}");
    }
    CodeWord { name: name.to_owned(), signature }
}

/// Null without a file, or a catalogue for it.
fn code_words(project: &Project, view: u32) -> Result<Option<CodeWords>> {
    let Some(file) = EsdViews::of(project, view)?.file(project)? else { return Ok(None) };
    let Some(catalog) = catalog_of(project, file)? else { return Ok(None) };
    let names = CodeNames::new(Some(catalog));
    let commands = names.named().filter_map(|(name, (bank, id))| Some(code_word(name, catalog.command(bank, id)?)));
    let functions = catalog.functions.iter().filter_map(|(id, def)| {
        let name = function_name(*id, Some(catalog));
        (def.name.as_ref() == Some(&name)).then(|| code_word(&name, def))
    });
    Ok(Some(CodeWords { commands: commands.collect(), functions: functions.collect() }))
}

/// The file that a view shows, as a script.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EsdCodeText")]
pub struct CodeText {
    /// Of the document.
    pub version: u32,
    pub file: u32,
    pub name: String,
    pub text: String,
    pub machines: Vec<CodeMachine>,
    /// Why the script doesn't give this very file back, so that it is only to be read.
    pub inexact: Option<String>,
    pub warnings: Vec<ToldProblem>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EsdCodeMachine")]
pub struct CodeMachine {
    /// The ID in the game.
    pub id: String,
    /// In the script.
    pub name: String,
    /// What the user calls it.
    pub alias: Option<String>,
    pub line: usize,
    /// The line and the ID of each state.
    pub states: Vec<(usize, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdCodeProblem")]
pub struct ToldProblem {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

fn tell(words: &Localization, problem: &CodeProblem) -> ToldProblem {
    let args: Vec<_> = problem.args.iter().map(|arg| arg as &dyn Argument).collect();
    ToldProblem { line: problem.line, column: problem.column, message: words.format(problem.key, &args) }
}

/// The comments that a script changes of blocks that stay as they are. One that is in several places is written at each, and changed
/// when it is at any of them.
fn new_comments<'r>(file: &EsdFile, model: &EsdModel, code: &'r ReadCode) -> Vec<read::Said<'r>> {
    let mut said = Vec::new();
    for state in code.machines.iter().flat_map(|machine| machine.states.values()) {
        if let Some(old) = state.old {
            state.comments(model, old, &mut said);
        }
    }
    said.retain(|said| is_other(file, said));
    said
}

/// Whether a comment is another one than a block has.
fn is_other(file: &EsdFile, (block, comment): &read::Said) -> bool {
    let old = file.comment(*block).map(|old| old.replace('\r', "")).unwrap_or_default();
    comment.unwrap_or_default().trim_end() != old.trim_end()
}

/// Null as long as the file isn't read.
fn code_text(project: &Project, view: u32) -> Result<Option<CodeText>> {
    let Some(file) = EsdViews::of(project, view)?.file(project)? else { return Ok(None) };
    let Some(model) = file.model() else { return Ok(None) };
    let (names, words) = (CodeNames::new(catalog_of(project, file)?), words(project));
    let aliases: &Aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let (name, comment) = (|machine| file.machine_name(aliases, machine), |block| file.comment(block));
    let Code { text, machines } = write(&names, model, Notes { comment: &comment, name: &name });

    // Or an edit could change what the user didn't touch
    let (inexact, warnings) = match read(&names, &text, model) {
        Err(problem) => (Some(tell(&words, &problem).message), Vec::new()),
        Ok(code) => {
            let (changed, added) = code.counts();
            let comments = new_comments(file, model, &code).len();
            let machines = changed + added + code.removed;
            let is_other = machines + comments > 0;
            let why = is_other.then(|| words.format("ESD_Code_Inexact_Detail", &[&machines, &comments]));
            (why, code.warnings.iter().map(|problem| tell(&words, problem)).collect())
        }
    };
    let machine = |MachineLines { id, line, states }: MachineLines| CodeMachine {
        id: id.to_string(),
        name: machine_name(id),
        alias: name(id).filter(|name| !name.trim().is_empty()).map(str::to_owned),
        line,
        states: states.into_iter().map(|(line, id)| (line, id.to_string())).collect(),
    };
    Ok(Some(CodeText {
        version: project.documents().version(file.container).unwrap_or_default(),
        file: file.id,
        name: file.name.clone(),
        text,
        machines: machines.into_iter().map(machine).collect(),
        inexact,
        warnings,
    }))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEsdCode")]
pub struct OfCode {
    pub file: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ApplyEsdCode")]
pub struct ApplyCode {
    /// Whose history gets the step.
    pub view: u32,
    pub file: u32,
    pub text: String,
    /// Of the document, when the text was typed.
    pub version: u32,
    /// It was typed over the script that this view applied just before, too.
    pub follows: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdCodeState")]
pub enum CodeState {
    Applied,
    /// It is what the file has. Its comments may be others.
    Unchanged,
    Refused,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AppliedEsdCode")]
pub struct AppliedCode {
    pub state: CodeState,
    /// Of the document, afterwards.
    pub version: u32,
    /// Why nothing was changed.
    pub problem: Option<ToldProblem>,
    /// Comments were changed. `esd/code/write-comments` writes them, unless they have to wait until the file is saved.
    pub has_new_comments: bool,
}

/// All of a script, or nothing of it, as one step.
fn apply(project: &mut Project, args: &ApplyCode) -> Result<AppliedCode> {
    EsdViews::of(project, args.view)?;
    let bank = project.parts.get::<EsdBank>()?;
    let model = bank.model(args.file)?;
    let Some(file) = bank.file(args.file) else { return Err(AppError::not_found("There is no such ESD")) };
    let doc = file.container;
    let version = |project: &Project| project.documents().version(doc).unwrap_or_default();
    let now = version(project);
    let last = project.parts.get::<Tools>().ok().and_then(|tools| tools.codes.get(&args.view).copied());
    if now > args.version && !(args.follows && last == Some((doc, now))) {
        return Err(AppError::conflict(words(project).get("ESD_Code_Outdated")));
    }
    let code = match read(&CodeNames::new(catalog_of(project, file)?), &args.text, model) {
        Ok(code) => code,
        Err(problem) => {
            let problem = Some(tell(&words(project), &problem));
            return Ok(AppliedCode { state: CodeState::Refused, version: now, problem, has_new_comments: false });
        }
    };

    let mut state = CodeState::Unchanged;
    let mut said = new_comments(file, model, &code);
    if code.is_changed() {
        let (changed, added) = code.counts();
        let name = words(project).format("ESD_Code_Edit", &[&changed, &added, &code.removed]);
        let made = edit_named(project, args.view, args.file, name, |edit| Ok(set_machines(edit, &code)))?;
        if let Some((of_new, _)) = made {
            state = CodeState::Applied;
            said.extend(of_new);
        }
    }
    let comments = said.into_iter().map(|(block, comment)| (block, comment.unwrap_or_default()));
    let has_new_comments = change_comments(project, args.file, comments)?;
    let version = version(project);
    project.parts.get_or_default::<Tools>().codes.insert(args.view, (doc, version));
    Ok(AppliedCode { state, version, problem: None, has_new_comments })
}

/// Gives the file the machines of a script. The answer is the comments of what is new in it.
fn set_machines<'r>(edit: &mut Editing, code: &'r ReadCode) -> Vec<read::Said<'r>> {
    // A command that several conditions had is still one where it stays, and new where it was changed
    let mut kept = HashSet::new();
    for state in code.machines.iter().flat_map(|machine| machine.states.values()).filter_map(|state| state.old) {
        kept.extend(edit[state].commands());
        for condition in edit.reachable(edit[state].conditions.iter().copied()) {
            kept.extend(&edit[condition].pass);
        }
    }
    let mut maker = Maker { edit, kept, said: Vec::new() };
    let mut machines = crate::esd_core::Machines::with_capacity(code.machines.len());
    for read in &code.machines {
        let same = maker.edit.machines().get(&read.id).filter(|_| !read.is_changed).cloned();
        let machine = same.unwrap_or_else(|| {
            let state = |(id, read): (&i64, &'r ReadState)| (*id, read.old.unwrap_or_else(|| maker.state(read)));
            Arc::new(read.states.iter().map(state).collect::<Machine>())
        });
        machines.insert(read.id, machine);
    }
    let Maker { edit, said, .. } = maker;
    *edit.machines_mut() = machines;
    said
}

struct Maker<'r, 'e, 'm> {
    edit: &'e mut Editing<'m>,
    kept: HashSet<CommandId>,
    said: Vec<read::Said<'r>>,
}

impl<'r> Maker<'r, '_, '_> {
    fn state(&mut self, read: &'r ReadState) -> StateId {
        let state = State {
            entry: self.commands(&read.entry),
            during: self.commands(&read.during),
            exit: self.commands(&read.exit),
            conditions: read.conditions.iter().map(|condition| self.condition(condition)).collect(),
        };
        let id = self.edit.add_state(state);
        self.said.push((id.uid(), read.comment.as_deref()));
        id
    }

    fn condition(&mut self, read: &'r ReadCondition) -> ConditionId {
        let condition = Condition {
            target: read.target,
            pass: self.commands(&read.pass),
            subconditions: read.subconditions.iter().map(|condition| self.condition(condition)).collect(),
            evaluator: read.evaluator.clone(),
        };
        let id = self.edit.add_condition(condition);
        self.said.push((id.uid(), read.comment.as_deref()));
        id
    }

    /// One that is as it was stays the same, with what belongs to it.
    fn commands(&mut self, read: &'r [ReadCommand]) -> Vec<CommandId> {
        let mut ids = Vec::with_capacity(read.len());
        for read in read {
            let old = read.old.filter(|old| self.kept.insert(*old));
            let id = old.unwrap_or_else(|| self.edit.add_command(read.command.clone()));
            self.said.push((id.uid(), read.comment.as_deref()));
            ids.push(id);
        }
        ids
    }
}

/// The machine and the state that the caret is in.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SelectEsdCode")]
pub struct SelectCode {
    pub view: u32,
    pub file: u32,
    /// What the script calls it.
    pub machine: String,
    /// The ID in the game. Null beside the states, and for one that has none yet.
    pub state: Option<String>,
}

/// Selects what the caret is in, unless the view shows another file by now, or the machine is only in the script.
fn select(project: &mut Project, args: SelectCode) -> Result<()> {
    let of_view = EsdViews::of(project, args.view)?;
    let Some(file) = of_view.file(project)?.filter(|file| file.id == args.file) else { return Ok(()) };
    let machine = machine_id(&args.machine).and_then(|id| Some((id, file.model()?.machine(id)?)));
    let Some((machine, states)) = machine else { return Ok(()) };
    let id = args.state.and_then(|state| state.parse().ok());
    let block = id.and_then(|id| Some(BlockAt { block: Block::State(*states.get(&id)?).uid(), state: id }));
    EsdViews::select_machine(project, args.view, machine)?;
    // A block of the state that is selected already stays so
    let now = EsdViews::of(project, args.view)?.shown(project)?.and_then(|shown| shown.selected());
    if now.map(|now| now.at().state) == block.map(|block| block.state) {
        return Ok(());
    }
    EsdViews::select(project, args.view, block)
}

/// Where Ctrl and a click on the name of a machine or the number after `goto` lead.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FollowEsdCode")]
pub struct FollowCode {
    pub view: u32,
    pub machine: String,
    pub state: Option<String>,
}

/// Goes there, so that the way back leads here.
fn follow(project: &mut Project, args: FollowCode) -> Result<()> {
    let no_machine = AppError::not_found(words(project).get("ESD_Edit_No_Machine"));
    let machine = machine_id(&args.machine).ok_or(no_machine)?;
    let state = args.state.and_then(|state| state.parse().ok());
    let shown = EsdViews::of(project, args.view)?.shown(project)?.map(|shown| shown.machine);
    if state.is_none() || shown != Some(machine) {
        EsdViews::go_to_machine(project, args.view, machine)?;
    }
    state.map_or(Ok(()), |state| EsdViews::go_to_state(project, args.view, state))
}

/// A word of a line that the mouse rests on.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "HoverEsdCode")]
pub struct HoverCode {
    pub file: u32,
    /// The whole line, as it is typed.
    pub line: String,
    /// Where the word is, in UTF-16 units.
    pub start: usize,
    pub end: usize,
}

fn hover(project: &Project, args: HoverCode) -> Result<Option<ScriptHover>> {
    let Some(file) = project.parts.get::<EsdBank>()?.file(args.file) else { return Ok(None) };
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    hover::hover(&words(project), game, catalog_of(project, file)?, &args)
}
