//! The Code window: an event file as a script that can be edited (`EmevdCode.cs`, `EmevdCodeView.cs`).
//!
//! ```text
//! # the event's comment
//! event 11002800 restart:                       # its name, only to be read
//!     IfEventFlag(Main, On, EventFlag, X0_4)    # X<source>_<size>: a parameter of the event
//!     SkipIfConditionGroupStateUncompiled(Pass, And01):   # a skip with the lines it skips, without their count
//!         SetEventFlag(X4_4, On)
//!         SkipIfEventFlag(break, On, ...)       # a skip to the end of the block it is in (break 2: of two blocks)
//!     else:                                     # 1000[03] Skip Unconditionally over the else part
//!         WaitFixedTimeSeconds(1.5)
//!     GotoIfEventFlag(3, On, ...):              # a goto with the lines up to its label
//!         ...
//!     Label3()
//!     switch:                                   # gotos in a row, what comes after them, and a case for each label
//!         GotoIf...(5, ...)
//!         GotoIf...(6, ...)
//!     default:
//!         ...
//!     case:
//!         Label5()
//!         ...
//!     raw(2003, 66, "01000000", X0_4@0)         # bytes as they are, with the parameters that write them
//!     EndUnconditionally(End) layer 3
//! ```
//!
//! The text and what is read from it know nothing of projects: [`write`] and [`read`].

mod hover;
mod lines;
mod names;
mod read;
mod write;

use std::sync::{Arc, OnceLock};

use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_scripts::emevd::InstrDef;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use names::CodeNames;
pub use read::{read, read_line, ArgSpan, CodeProblem, ReadCode, ReadEvent};
pub use write::{write, Code, CodeBlock, Language, Written};

use super::{of_view, of_view_mut, words, Tools};
use crate::emevd_core::{
    event_name, run, set_comments, write_comments, Content, EmevdData, EventEdit, EventFile, EventSource, Flow,
};
use crate::ui::{EmevdViews, OfView};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/code/words", |project, (): ()| code_words(project));
    r.query("emevd/code/text", |project, args: OfView| code_text(project, args.view));
    r.edit("emevd/code/apply", |project, args: ApplyCode| apply(project, &args));
    r.task("emevd/code/write-comments", |cx, (): ()| write_comments(&cx));
    r.edit("emevd/code/select", select);
    r.edit("emevd/code/follow", follow);
    r.query("emevd/code/hover", |project, args: HoverCode| hover::hover(project, &args));
}

/// The names, made when they are needed first.
pub(super) type Names = OnceLock<Arc<CodeNames>>;

/// The last script of a view that was applied: its document, and the version that this gave it.
pub(super) type LastApplied = Option<(DocId, u32)>;

fn names(project: &Project) -> Result<Arc<CodeNames>> {
    let new = || Ok(Arc::new(CodeNames::new(&EmevdData::of(project)?.catalog)));
    let Ok(tools) = project.parts.get::<Tools>() else { return new() };
    match tools.names.get() {
        Some(names) => Ok(names.clone()),
        None => {
            let names = new()?;
            Ok(tools.names.get_or_init(|| names).clone())
        }
    }
}

/// What the scripts of a game are written with.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EmevdCodeWords")]
pub struct CodeWords {
    pub instructions: Vec<CodeInstruction>,
    /// Each name of a value once.
    pub values: Vec<CodeValue>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EmevdCodeInstruction")]
pub struct CodeInstruction {
    /// Null when it can only be written by its numbers.
    pub name: Option<String>,
    /// `i2003_66`, which every one has.
    pub key: String,
    pub signature: String,
    /// The argument with the ID of the event that it starts.
    pub call: Option<usize>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EmevdCodeValue")]
pub struct CodeValue {
    pub name: String,
    pub list: String,
}

/// `SetEventFlag(Event Flag ID, State)`
fn signature(name: &str, def: &InstrDef) -> String {
    let args = def.args.iter().map(|arg| match arg.optional {
        true => format!("[{}]", arg.display_name()),
        false => arg.display_name(),
    });
    format!("{name}({})", args.collect::<Vec<_>>().join(", "))
}

fn code_words(project: &Project) -> Result<CodeWords> {
    let (names, data) = (names(project)?, EmevdData::of(project)?);
    let instruction = |def: &InstrDef| {
        let own = names.own_name(def.bank, def.id).map(str::to_owned);
        let key = format!("i{}_{}", def.bank, def.id);
        let form: Vec<_> = def.args.iter().collect();
        let call = match Flow::of(data.catalog.game.as_deref(), def.bank, def.id) {
            Flow::Call(offset) => write::offsets_of(&form).iter().position(|at| *at == offset),
            _ => None,
        };
        CodeInstruction { signature: signature(own.as_ref().unwrap_or(&key), def), name: own, key, call }
    };
    let instructions = data.catalog.classes.values().flat_map(|class| class.instructions.values());
    let mut values: Vec<_> = names
        .values()
        .map(|(name, list)| {
            let list = data.catalog.find_enum(list).map(|list| list.display_name()).unwrap_or_default();
            CodeValue { name: name.to_owned(), list: list.to_owned() }
        })
        .collect();
    values.sort_unstable_by(|a, b| (&a.name, &a.list).cmp(&(&b.name, &b.list)));
    values.dedup_by(|a, b| a.name == b.name);
    Ok(CodeWords { instructions: instructions.map(instruction).collect(), values })
}

/// The file that a view shows, as a script.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EmevdCodeText")]
pub struct CodeText {
    /// Of the document.
    pub version: u32,
    pub file: u32,
    pub name: String,
    pub text: String,
    pub events: Vec<CodeEvent>,
    /// The lines of the text that events and their lines are in, each with the id of the event or line, in the order of the text.
    pub blocks: Vec<(usize, u32)>,
    /// Why the script doesn't give this very file back, so that it is only to be read.
    pub inexact: Option<String>,
    pub warnings: Vec<ToldProblem>,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(rename = "EmevdCodeEvent")]
pub struct CodeEvent {
    /// The ID in the game.
    #[ts(type = "number")]
    pub id: i64,
    pub event: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdCodeProblem")]
pub struct ToldProblem {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

fn tell(words: &Localization, problem: &CodeProblem) -> ToldProblem {
    let args: Vec<_> = problem.args.iter().map(|arg| arg as &dyn Argument).collect();
    ToldProblem { line: problem.line, column: problem.column, message: words.format(problem.key, &args) }
}

/// How many comments a script would change.
fn changed_comments(content: &Content, code: &ReadCode) -> usize {
    let is_other = |block: u32, comment: &Option<String>| content.comment(block) != comment.as_deref();
    let of_event = |read: &ReadEvent| {
        let Some(event) = read.old.map(|old| &content.events()[old]) else { return 0 };
        let lines = event.lines().iter().zip(&read.comments).filter(|(line, comment)| is_other(**line, comment));
        usize::from(is_other(event.uid, &read.comment)) + lines.count()
    };
    code.events.iter().map(of_event).sum()
}

/// Null as long as the file isn't read.
fn code_text(project: &Project, view: u32) -> Result<Option<CodeText>> {
    let Some(file) = EmevdViews::of(project, view)?.file(project)? else { return Ok(None) };
    let Some(content) = file.content() else { return Ok(None) };
    let (names, words) = (names(project)?, words(project));
    let language = Language { layouts: EmevdData::of(project)?.layouts(content), names: &names };
    let events: Vec<_> = content.events().iter().map(|event| event.event()).collect();
    let written = content.events().iter().map(|event| Written {
        event: event.event(),
        name: event_name(project, file, event.event()),
        comment: content.comment(event.uid),
        comments: event.lines().iter().map(|line| content.comment(*line)).collect(),
    });
    let Code { text, blocks } = write(language, &written.collect::<Vec<_>>());

    // Or an edit could change what the user didn't touch
    let (inexact, warnings) = match read(language, &text, &events) {
        Err(problem) => (Some(tell(&words, &problem).message), Vec::new()),
        Ok(code) => {
            let (changed, added) = code.counts();
            let (events, comments) = (changed + added + code.removed, changed_comments(content, &code));
            let is_other = code.is_changed() || comments > 0;
            let why = is_other.then(|| words.format("EMEVD_Code_Inexact_Detail", &[&events, &comments]));
            (why, code.warnings.iter().map(|problem| tell(&words, problem)).collect())
        }
    };
    let block = |block: &CodeBlock| {
        let event = &content.events()[block.event];
        (block.at, block.instruction.map_or(event.uid, |line| event.lines()[line]))
    };
    Ok(Some(CodeText {
        version: project.documents().version(content.doc).unwrap_or_default(),
        file: file.id,
        name: file.name.clone(),
        text,
        events: content.events().iter().map(|event| CodeEvent { id: event.event().id, event: event.uid }).collect(),
        blocks: blocks.iter().map(block).collect(),
        inexact,
        warnings,
    }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ApplyEmevdCode")]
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
#[ts(rename = "EmevdCodeState")]
pub enum CodeState {
    Applied,
    /// It is what the file has. Its comments may be others.
    Unchanged,
    Refused,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AppliedEmevdCode")]
pub struct AppliedCode {
    pub state: CodeState,
    /// Of the document, afterwards.
    pub version: u32,
    /// Why nothing was changed.
    pub problem: Option<ToldProblem>,
    /// Comments were changed. `emevd/code/write-comments` writes those that don't have to wait until the file is saved.
    pub has_new_comments: bool,
}

/// All of a script, or nothing of it, as one step.
fn apply(project: &mut Project, args: &ApplyCode) -> Result<AppliedCode> {
    let doc = EmevdData::of(project)?.file(args.file)?.read()?.doc;
    let version = |project: &Project| project.documents().version(doc).unwrap_or_default();
    let now = version(project);
    let last = of_view(project, args.view).and_then(|tools| tools.code);
    if now > args.version && !(args.follows && last == Some((doc, now))) {
        return Err(AppError::conflict(words(project).get("EMEVD_Code_Outdated")));
    }
    let names = names(project)?;
    let data = EmevdData::of(project)?;
    let content = data.file(args.file)?.read()?;
    let language = Language { layouts: data.layouts(content), names: &names };
    let events: Vec<_> = content.events().iter().map(|event| event.event()).collect();
    let code = match read(language, &args.text, &events) {
        Ok(code) => code,
        Err(problem) => {
            let problem = Some(tell(&words(project), &problem));
            let (state, version) = (CodeState::Refused, now);
            return Ok(AppliedCode { state, version, problem, has_new_comments: false });
        }
    };

    let (changed, added) = code.counts();
    let name = words(project).format("EMEVD_Code_Edit", &[&changed, &added, &code.removed]);
    let mut blocks = Vec::new();
    let made = run(project, args.view, |project| {
        let mut step = EventEdit::new(project)?;
        blocks = set_events(&mut step, args.file, &code)?;
        Ok(step.finish(name))
    })?;
    let comments = blocks.into_iter().map(|(block, comment)| (block, comment.unwrap_or_default()));
    let has_new_comments = set_comments(project, args.file, comments)?;
    let state = if made.is_some() { CodeState::Applied } else { CodeState::Unchanged };
    let version = version(project);
    of_view_mut(project, args.view)?.code = Some((doc, version));
    Ok(AppliedCode { state, version, problem: None, has_new_comments })
}

/// The changes of the events, and which event or line has which comment then.
fn set_events<'c>(step: &mut EventEdit, file: u32, code: &'c ReadCode) -> Result<Vec<(u32, Option<&'c str>)>> {
    let data = step.data();
    let content = data.file(file)?.read()?;
    let mut comments = Vec::new();
    let mut add = |event: u32, lines: &[u32], read: &'c ReadEvent| {
        comments.push((event, read.comment.as_deref()));
        comments.extend(lines.iter().copied().zip(read.comments.iter().map(Option::as_deref)));
    };
    let mut sources = Vec::with_capacity(code.events.len());
    for read in &code.events {
        let Some(old) = read.old.map(|old| &content.events()[old]) else {
            sources.push(EventSource::New(read.event.clone()));
            continue;
        };
        sources.push(EventSource::Old(old.uid));
        if !read.is_changed {
            add(old.uid, old.lines(), read);
            continue;
        }
        step.set_rest_behavior(old.uid, read.event.rest_behavior)?;
        // Lines that stay keep what belongs to them: that they are selected, and their comments
        let lines = lines::matched(&old.event().instructions, &read.event.instructions);
        let line_sources = lines.iter().zip(&read.event.instructions);
        let line_sources = line_sources.map(|(line, new)| line.source(old.lines(), new)).collect();
        let uids = step.set_lines(old.uid, line_sources, read.event.parameters.clone())?;
        for ((line, uid), new) in lines.iter().zip(&uids).zip(&read.event.instructions) {
            if line.is_patched() {
                step.set_args(*uid, 0, &new.arg_data)?;
            }
        }
        add(old.uid, &uids, read);
    }
    let uids = step.set_events(file, sources)?;
    for (read, uid) in code.events.iter().zip(uids).filter(|(read, _)| read.old.is_none()) {
        // The ids of its lines come right after its own
        let lines: Vec<_> = (uid + 1..).take(read.event.instructions.len()).collect();
        add(uid, &lines, read);
    }
    Ok(comments)
}

/// An event or a line that the caret is in.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectEmevdCode")]
pub struct SelectCode {
    pub view: u32,
    pub block: u32,
}

/// Selects what the caret is in, unless the view shows another file by now.
fn select(project: &mut Project, args: SelectCode) -> Result<()> {
    let data = EmevdData::of(project)?;
    let Ok(at) = data.find(args.block) else { return Ok(()) };
    let shown = EmevdViews::of(project, args.view)?;
    if shown.file(project)?.map(|file| file.id) != Some(at.file.id) {
        return Ok(());
    }
    EmevdViews::show(project, args.view, &[args.block])
}

/// The ID of an event that a line of a file starts.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FollowEmevdCode")]
pub struct FollowCode {
    pub view: u32,
    pub file: u32,
    #[ts(type = "number")]
    pub id: i64,
}

/// Goes to the event, if there is one.
fn follow(project: &mut Project, args: FollowCode) -> Result<()> {
    let data = EmevdData::of(project)?;
    let target = data.resolve(data.file(args.file)?, args.id).map(|(_, event)| event.uid);
    target.map_or(Ok(()), |target| EmevdViews::jump_to(project, args.view, target))
}

/// A word of a line that the mouse rests on.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "HoverEmevdCode")]
pub struct HoverCode {
    pub file: u32,
    /// The whole line, as it is typed.
    pub line: String,
    /// Where the word is, in UTF-16 units.
    pub start: usize,
    pub end: usize,
    /// The ID of the event that the line is in.
    #[ts(type = "number | null")]
    pub event: Option<i64>,
}

fn file_of(data: &EmevdData, id: u32) -> Result<(&EventFile, &Content)> {
    let file = data.file(id)?;
    Ok((file, file.read()?))
}
