//! What the editor shows (`LuaEditorScreen.cs`): one binder with one of its scripts, and what the list of files is searched for.

use std::collections::HashSet;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::Filter;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::containers::is_same_name;
use super::loading::{open, read_text};
use super::{text, BinderKind, Contents, LuaBank, Script, ScriptContent, EDITOR, VIEW};

pub(super) fn register(r: &mut Registry) {
    r.query("lua/view", |project, (): ()| panel(project));
    r.task("lua/view/open", |cx: TaskContext, (): ()| open_shown(&cx));
    r.edit("lua/view/search", |project, search: Search| {
        LuaView::change(project, ViewChange::Filter, |view| view.search = search)
    });
    r.edit("lua/view/show-line", |project, args: ShowLine| LuaView::show_line(project, args.script, args.line));
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "LuaSearch")]
pub struct Search {
    pub text: String,
    /// A term has to be the whole text.
    pub exact: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ShowLuaLine")]
pub struct ShowLine {
    pub script: u32,
    /// From 1.
    pub line: usize,
}

/// What is gone meanwhile doesn't count.
#[derive(Debug, Default)]
pub struct LuaView {
    container: Option<DocId>,
    script: Option<u32>,
    search: Search,
    /// The binders whose scripts are listed.
    pub(super) unfolded: HashSet<DocId>,
    pub(super) folded_kinds: HashSet<BinderKind>,
    /// What to show once the binder is read.
    link: Option<Link>,
    jump: Option<Jump>,
    /// How many there were.
    jumps: u32,
    /// The script whose text the page applied last, and the revision that this gave it.
    pub(super) last_applied: Option<(u32, u32)>,
}

impl Part for LuaView {}

/// `<entry>[/<line>]`
#[derive(Debug, Clone)]
struct Link {
    entry: String,
    line: Option<usize>,
}

/// A line to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "LuaJump")]
pub struct Jump {
    pub script: u32,
    /// From 1.
    pub line: usize,
    /// Each jump has another, so that the same line can be shown again.
    pub number: u32,
}

/// There are no `docs`: it changes with the view as well as with the files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "LuaViewPanel")]
pub struct ViewPanel {
    pub version: u32,
    pub container: Option<ShownContainer>,
    pub script: Option<ShownScript>,
    pub search: Search,
    pub jump: Option<Jump>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ShownLuaContainer")]
pub struct ShownContainer {
    pub container: DocId,
    pub name: String,
    pub kind: BinderKind,
    /// It has only one script, which has no row of its own in `lua/files`.
    pub is_leaf: bool,
    /// Whether its scripts are here. If not, `lua/view/open` reads them.
    pub read: bool,
    /// Why it couldn't be read.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ShownLuaScript")]
pub struct ShownScript {
    pub script: u32,
    pub name: String,
    pub kind: BinderKind,
    /// Whether it is text. If not, `lua/view/open` makes it one.
    pub read: bool,
    /// Why it couldn't be decompiled, with the decompiler's words.
    pub problem: Option<String>,
}

fn panel(project: &Project) -> Result<ViewPanel> {
    let (view, bank) = (project.parts.get::<LuaView>()?, project.parts.get::<LuaBank>()?);
    let container = view.container.and_then(|container| bank.container(container).ok());
    let failed = |error: &AppError| match &error.details {
        Some(details) => format!("{}\n{details}", error.message),
        None => error.message.clone(),
    };
    Ok(ViewPanel {
        version: project.version(),
        container: container.map(|container| ShownContainer {
            container: container.doc,
            name: container.name.clone(),
            kind: container.kind,
            is_leaf: container.is_leaf(),
            read: container.is_read(),
            problem: match &container.contents {
                Contents::Failed(error) => Some(failed(error)),
                _ => None,
            },
        }),
        script: view.shown(bank).map(|script| ShownScript {
            script: script.id,
            name: script.entry_name.clone(),
            kind: script.kind,
            read: script.text().is_some(),
            problem: match &script.content {
                ScriptContent::Failed(error) => Some(failed(error)),
                _ => None,
            },
        }),
        search: view.search.clone(),
        jump: view.jump.filter(|jump| bank.script(jump.script).is_ok()),
    })
}

impl LuaView {
    pub fn container(&self) -> Option<DocId> {
        self.container
    }

    /// The chosen script, or else the first of the binder.
    pub fn shown<'a>(&self, bank: &'a LuaBank) -> Option<&'a Script> {
        let container = bank.container(self.container?).ok()?;
        let chosen = self.script.filter(|script| container.scripts().contains(script));
        chosen.or(container.scripts().first().copied()).and_then(|script| bank.script(script).ok())
    }

    pub(super) fn filter(&self) -> Filter {
        Filter::parse(&self.search.text, self.search.exact)
    }

    pub(super) fn change(project: &mut Project, what: ViewChange, change: impl FnOnce(&mut Self)) -> Result<()> {
        change(project.parts.get_mut::<Self>()?);
        emit(project, what);
        Ok(())
    }

    /// Shows a binder with its first script. One that isn't read is empty until `lua/view/open` ran.
    pub fn select_container(project: &mut Project, container: DocId) -> Result<()> {
        project.parts.get::<LuaBank>()?.container(container)?;
        if project.parts.get::<Self>()?.container == Some(container) {
            return Ok(());
        }
        Self::change(project, ViewChange::Active, |view| {
            (view.container, view.script, view.link) = (Some(container), None, None);
        })
    }

    pub fn select_script(project: &mut Project, script: u32) -> Result<()> {
        let bank = project.parts.get::<LuaBank>()?;
        let container = bank.script(script)?.container;
        let shown = project.parts.get::<Self>()?.shown(bank).map(|shown| shown.id);
        Self::change(project, if shown == Some(script) { ViewChange::Filter } else { ViewChange::Active }, |view| {
            (view.container, view.script, view.link) = (Some(container), Some(script), None);
            view.unfolded.insert(container);
        })
    }

    /// Shows a line of a script, counted from 1.
    pub fn show_line(project: &mut Project, script: u32, line: usize) -> Result<()> {
        Self::select_script(project, script)?;
        Self::change(project, ViewChange::Selection, |view| {
            view.jumps = view.jumps.wrapping_add(1);
            view.jump = Some(Jump { script, line, number: view.jumps });
        })
    }

    /// Follows `select/<binder>[/<entry>[/<line>]]`. When the binder isn't read, it is shown and `lua/view/open` goes on.
    pub(super) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let ["select", name, rest @ ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let bank = project.parts.get::<LuaBank>()?;
        let no_file = || AppError::not_found(text(project, "LUA_Data_Failed_To_Find_File", &[name]));
        let container = bank.find(name).ok_or_else(no_file)?;
        let (doc, is_waiting) = (container.doc, matches!(container.contents, Contents::NotRead));
        Self::select_container(project, doc)?;
        let line = rest.get(1).and_then(|line| line.trim().parse().ok());
        // Without an entry the line is one of the first script
        let link = rest.first().map(|entry| Link { entry: (*entry).to_owned(), line });
        match link {
            Some(link) if is_waiting => Self::change(project, ViewChange::Active, |view| view.link = Some(link)),
            Some(link) => Self::follow(project, doc, &link),
            None => Ok(()),
        }
    }

    fn follow(project: &mut Project, container: DocId, link: &Link) -> Result<()> {
        let bank = project.parts.get::<LuaBank>()?;
        let is_it = |script: &&Script| link.entry.is_empty() || is_same_name(&script.entry_name, &link.entry);
        let script = bank.scripts_of(bank.container(container)?).find(is_it).map(|script| script.id);
        let Some(script) = script else {
            return Err(AppError::not_found(text(project, "LUA_Script_Missing", &[&link.entry])));
        };
        match link.line {
            Some(line) => Self::show_line(project, script, line),
            None => Self::select_script(project, script),
        }
    }
}

/// Reads the binder that is shown, unless it is read, follows a link that waited for it, and makes the script text. Why one of them
/// can't be read is in the panel.
fn open_shown(cx: &TaskContext) -> Result<()> {
    let Some(container) = cx.read(|project| Ok(project.parts.get::<LuaView>()?.container))? else { return Ok(()) };
    let read = open(cx, container);
    cx.check()?;
    let script = cx.edit(|project| {
        let view = project.parts.get::<LuaView>()?;
        if view.container == Some(container) {
            if let Some(link) = view.link.clone() {
                LuaView::change(project, ViewChange::Active, |view| view.link = None)?;
                if read.is_ok() {
                    LuaView::follow(project, container, &link)?;
                }
            }
        }
        // Another one can be shown meanwhile, which has a call of its own
        let view = project.parts.get::<LuaView>()?;
        Ok(view.shown(project.parts.get::<LuaBank>()?).map(|script| script.id))
    })?;
    if let Some(script) = script {
        if read_text(cx, script).is_err() {
            cx.check()?;
        }
    }
    // Also when it couldn't be read: the page asks for the reason
    cx.edit(|project| {
        emit(project, ViewChange::Active);
        Ok(())
    })
}

pub(super) fn emit(project: &Project, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view: VIEW, change }));
}
