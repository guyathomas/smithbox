//! What each view shows and has selected (`EmevdSelection.cs`, `EmevdViewHandler.cs`).

use std::collections::{HashMap, HashSet};

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, Event, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::Filter;
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::roles::MapNames;
use super::{history, words, OfView, EDITOR};
use crate::emevd_core::{decompile, read_files, rows, At, ClipLine, EmevdData, EventDoc, EventFile};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/views", |project, (): ()| {
        let views = project.parts.get::<EmevdViews>()?;
        Ok(OpenViews { views: views.open_views().map(|(view, _)| view).collect(), active: views.active() })
    });
    r.edit("emevd/view/open", |project, (): ()| EmevdViews::open(project));
    r.edit("emevd/view/close", |project, args: OfView| EmevdViews::close(project, args.view));
    r.edit("emevd/view/activate", |project, args: OfView| EmevdViews::activate(project, args.view));
    r.edit("emevd/view/search", |project, args: SearchInView| {
        EmevdViews::search(project, args.view, args.list, args.search)
    });
    r.edit("emevd/view/select-file", |project, args: SelectFile| {
        EmevdViews::select_file(project, args.view, args.file)
    });
    r.edit("emevd/view/select-event", |project, args: SelectEvent| {
        EmevdViews::select_event(project, args.view, args.event)
    });
    r.edit("emevd/view/select-line", |project, args: SelectLine| {
        EmevdViews::select_line(project, args.view, args.line, args.how)
    });
    r.edit("emevd/view/select-lines", |project, args: SelectLines| {
        EmevdViews::select_lines(project, args.view, &args.lines)
    });
    r.edit("emevd/view/jump", |project, args: Jump| EmevdViews::jump_to(project, args.view, args.to));
    r.edit("emevd/view/back", |project, args: OfView| EmevdViews::back(project, args.view));
    r.edit("emevd/view/collapse", |project, args: Collapse| {
        EmevdViews::collapse(project, args.view, args.line, args.collapsed)
    });
    r.task("emevd/view/open-file", |cx: TaskContext, args: OfView| open_file(&cx, args.view));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "OpenEmevdViews")]
pub struct OpenViews {
    pub views: Vec<u32>,
    pub active: u32,
}

/// The views of the editor. There is always one. A closed one leaves its place empty for the next, so that the numbers of the
/// others stay.
#[derive(Debug)]
pub struct EmevdViews {
    views: Vec<Option<EmevdView>>,
    active: u32,
    /// The copied lines. Every view of the project can paste them.
    pub(super) copied: Vec<ClipLine>,
    pub(crate) map_names: MapNames,
}

impl Part for EmevdViews {}

impl Default for EmevdViews {
    fn default() -> Self {
        Self { views: vec![Some(EmevdView::default())], active: 0, copied: Vec::new(), map_names: MapNames::default() }
    }
}

/// Files, events and lines are there by their ids of the project. Those that are gone meanwhile don't count.
#[derive(Debug, Clone, Default)]
pub struct EmevdView {
    file: Option<u32>,
    event: Option<u32>,
    lines: HashSet<u32>,
    /// The line that was clicked last. `None` for the header of the event.
    active: Option<u32>,
    /// Where a selection with Shift begins.
    anchor: Option<u32>,
    /// Where jumps came from: an event, or a line of one.
    back: Vec<u32>,
    searches: HashMap<Searched, Search>,
    /// The lines that head a collapsed block.
    collapsed: HashSet<u32>,
    /// What to show once the file is read.
    link: Option<Link>,
}

/// `<event ID>[/<line>]`
#[derive(Debug, Clone, Copy)]
struct Link {
    event: i64,
    line: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
#[ts(rename = "EmevdSearched")]
pub enum Searched {
    Files,
    Events,
    Script,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdSearch")]
pub struct Search {
    pub text: String,
    /// A term has to be the whole text.
    pub exact: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchInEmevdView")]
pub struct SearchInView {
    pub view: u32,
    pub list: Searched,
    pub search: Search,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectEmevdFile")]
pub struct SelectFile {
    pub view: u32,
    pub file: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectEmevdEvent")]
pub struct SelectEvent {
    pub view: u32,
    pub event: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "SelectEmevdBy")]
pub enum SelectBy {
    /// Only this one.
    One,
    /// This one too, or not any more.
    Toggle,
    /// All from the one that was chosen first.
    Range,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectEmevdLine")]
pub struct SelectLine {
    pub view: u32,
    /// Null for the header of the event.
    pub line: Option<u32>,
    pub how: SelectBy,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SelectEmevdLines")]
pub struct SelectLines {
    pub view: u32,
    pub lines: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "JumpInEmevdView")]
pub struct Jump {
    pub view: u32,
    /// An event or a line.
    pub to: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "CollapseEmevdBlock")]
pub struct Collapse {
    pub view: u32,
    /// The line that heads the block. Null for all blocks of the event.
    pub line: Option<u32>,
    pub collapsed: bool,
}

impl EmevdView {
    pub fn file<'a>(&self, project: &'a Project) -> Result<Option<&'a EventFile>> {
        let data = EmevdData::of(project)?;
        Ok(self.file.and_then(|file| data.file(file).ok()))
    }

    /// The event that is shown, with its file.
    pub fn event<'a>(&self, project: &'a Project) -> Result<Option<At<'a>>> {
        let data = EmevdData::of(project)?;
        Ok(self.event.and_then(|event| data.find_event(event).ok()))
    }

    pub(super) fn is_file(&self, file: u32) -> bool {
        self.file == Some(file)
    }

    pub(super) fn is_event(&self, event: u32) -> bool {
        self.event == Some(event)
    }

    pub fn search(&self, what: Searched) -> Search {
        self.searches.get(&what).cloned().unwrap_or_default()
    }

    pub(super) fn filter(&self, what: Searched) -> Filter {
        self.searches.get(&what).map(|search| Filter::parse(&search.text, search.exact)).unwrap_or_default()
    }

    /// The indexes of the selected lines in the event.
    pub fn selected(&self, event: &EventDoc) -> Vec<usize> {
        let lines = event.lines().iter().enumerate();
        lines.filter(|(_, line)| self.lines.contains(line)).map(|(index, _)| index).collect()
    }

    /// The line that the properties are of. `None` for the header.
    pub fn active(&self, event: &EventDoc) -> Option<usize> {
        let active = self.active.and_then(|active| event.lines().iter().position(|line| *line == active));
        active.or_else(|| self.selected(event).first().copied())
    }

    pub(super) fn is_collapsed(&self, line: u32) -> bool {
        self.collapsed.contains(&line)
    }

    fn show_event(&mut self, event: Option<u32>) {
        self.event = event;
        self.select(Vec::new());
    }

    /// The first one is the active one.
    fn select(&mut self, lines: Vec<u32>) {
        self.active = lines.first().copied();
        self.anchor = self.active;
        self.lines = lines.into_iter().collect();
    }
}

impl EmevdViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&EmevdView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub fn of(project: &Project, view: u32) -> Result<&EmevdView> {
        project.parts.get::<Self>()?.get(view)
    }

    pub fn open_views(&self) -> impl Iterator<Item = (u32, &EmevdView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// The new view is the active one.
    pub fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(EmevdView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. Its steps go with it.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused(words(project).get("EMEVD_View_Last")));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        project.parts.get_mut::<EmevdData>()?.show(view, None);
        crate::tools::forget(project, view);
        crate::merge::forget(project, view);
        project.forget(history(view))?;
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    pub(super) fn change(
        project: &mut Project,
        view: u32,
        what: ViewChange,
        change: impl FnOnce(&mut EmevdView),
    ) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        let shown = views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?;
        change(shown);
        let file = shown.file;
        // So that "save the current file" knows which
        project.parts.get_mut::<EmevdData>()?.show(view, file);
        emit(project, view, what);
        Ok(())
    }

    pub fn search(project: &mut Project, view: u32, what: Searched, search: Search) -> Result<()> {
        Self::change(project, view, ViewChange::Filter, |view| drop(view.searches.insert(what, search)))
    }

    /// Shows a file, without an event. One that isn't read is empty until [`open_file`] ran.
    pub fn select_file(project: &mut Project, view: u32, file: u32) -> Result<()> {
        EmevdData::of(project)?.file(file)?;
        if Self::of(project, view)?.is_file(file) {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| {
            (view.file, view.link) = (Some(file), None);
            view.show_event(None);
        })
    }

    /// Shows an event of the file that the view shows, with its header selected.
    pub fn select_event(project: &mut Project, view: u32, event: u32) -> Result<()> {
        let file = EmevdData::of(project)?.find_event(event)?.file.id;
        if Self::of(project, view)?.is_event(event) {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| {
            (view.file, view.link) = (Some(file), None);
            view.show_event(Some(event));
        })
    }

    pub fn select_line(project: &mut Project, view: u32, line: Option<u32>, how: SelectBy) -> Result<()> {
        let mut shown = Self::of(project, view)?.clone();
        let Some(at) = shown.event(project)? else { return Ok(()) };
        let lines = at.event.lines();
        let place = |line: Option<u32>| line.and_then(|line| lines.iter().position(|other| *other == line));
        let Some((line, index)) = line.and_then(|line| Some((line, place(Some(line))?))) else {
            // The header is only selected alone
            return Self::change(project, view, ViewChange::Selection, |view| view.select(Vec::new()));
        };
        match how {
            SelectBy::One => return Self::show(project, view, &[line]),
            SelectBy::Toggle => {
                shown.active = shown.active(at.event).map(|active| lines[active]);
                if shown.lines.insert(line) {
                    shown.active = Some(line);
                } else {
                    shown.lines.remove(&line);
                    if shown.active == Some(line) {
                        shown.active = shown.selected(at.event).last().map(|last| lines[*last]);
                    }
                }
                shown.anchor = shown.active;
            }
            SelectBy::Range => {
                let from = place(shown.anchor).unwrap_or(index);
                shown.lines = lines[from.min(index)..=from.max(index)].iter().copied().collect();
                (shown.active, shown.anchor) = (Some(line), Some(lines[from]));
            }
        }
        Self::change(project, view, ViewChange::Selection, |view| *view = shown)
    }

    pub fn select_lines(project: &mut Project, view: u32, lines: &[u32]) -> Result<()> {
        let Some(at) = Self::of(project, view)?.event(project)? else { return Ok(()) };
        let lines: HashSet<_> = lines.iter().collect();
        let lines = at.event.lines().iter().filter(|line| lines.contains(line)).copied().collect();
        Self::change(project, view, ViewChange::Selection, |view| view.select(lines))
    }

    /// Shows an event or a line, wherever it is, and remembers where the view was.
    pub fn jump_to(project: &mut Project, view: u32, to: u32) -> Result<()> {
        let from = Self::of(project, view)?;
        let from = from.active.or(from.event).filter(|from| *from != to);
        Self::show(project, view, &[to])?;
        Self::change(project, view, ViewChange::Selection, |view| view.back.extend(from))
    }

    /// Where the last jump came from. Events and lines that were deleted since are passed over.
    pub fn back(project: &mut Project, view: u32) -> Result<()> {
        let mut back = Self::of(project, view)?.back.clone();
        let data = EmevdData::of(project)?;
        let to = std::iter::from_fn(|| back.pop()).find(|to| data.find(*to).is_ok());
        Self::change(project, view, ViewChange::Selection, |view| view.back = back)?;
        to.map_or(Ok(()), |to| Self::show(project, view, &[to]))
    }

    pub(super) fn can_go_back(project: &Project, view: &EmevdView) -> bool {
        EmevdData::of(project).is_ok_and(|data| view.back.iter().any(|to| data.find(*to).is_ok()))
    }

    /// Shows an event with these lines of it, or the first of them that is an event. A search that hides the event goes, and
    /// blocks open that hide the first line.
    pub(crate) fn show(project: &mut Project, view: u32, objects: &[u32]) -> Result<()> {
        let data = EmevdData::of(project)?;
        let Some((first, at)) = objects.iter().find_map(|object| Some((*object, data.find(*object).ok()?))) else {
            return Ok(());
        };
        let mut shown = Self::of(project, view)?.clone();
        let is_other = shown.event != Some(at.event.uid);
        (shown.file, shown.event, shown.link) = (Some(at.file.id), Some(at.event.uid), None);
        let selected: HashSet<_> = objects.iter().collect();
        let mut lines: Vec<u32> = match at.line {
            Some(_) => at.event.lines().iter().filter(|line| selected.contains(line)).copied().collect(),
            None => Vec::new(),
        };
        // The first one that was named is the active one
        if let Some(place) = lines.iter().position(|line| *line == first) {
            lines[..=place].rotate_right(1);
        }
        shown.select(lines);
        if let Some(line) = at.line {
            shown.open_around(data, &at, line);
        }
        if !super::lists::is_event_listed(project, &shown, &at) {
            shown.searches.remove(&Searched::Events);
        }
        let what = if is_other { ViewChange::Active } else { ViewChange::Selection };
        let is_opened = shown.collapsed.len() != Self::of(project, view)?.collapsed.len();
        Self::change(project, view, if is_opened { ViewChange::Active } else { what }, |view| *view = shown)
    }

    /// Without a line for all blocks of the event.
    pub fn collapse(project: &mut Project, view: u32, line: Option<u32>, collapsed: bool) -> Result<()> {
        let shown = Self::of(project, view)?;
        let Some(at) = shown.event(project)? else { return Ok(()) };
        let lines = match line {
            Some(line) => vec![line],
            None => {
                let script = EmevdData::of(project)?.script(at.content, at.event.event());
                let rows = rows(&decompile(&script), &|_| false).rows;
                let heads = rows.iter().filter(|row| row.end_row.is_some());
                heads.map(|row| at.event.lines()[row.line]).collect()
            }
        };
        Self::change(project, view, ViewChange::Filter, |view| match collapsed {
            true => view.collapsed.extend(lines),
            false => view.collapsed.retain(|line| !lines.contains(line)),
        })
    }

    /// Follows `search/<value>`, or `select/<file>[/<event ID>[/<line>]]`, in the active view. When the file isn't read, the view shows it and
    /// [`open_file`] goes on.
    pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        if let ["search", value] = command {
            crate::tools::ask(project, value)?;
            let view = project.parts.get::<Self>()?.active();
            return Self::change(project, view, ViewChange::Filter, |_| {});
        }
        let ["select", file, rest @ ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let view = project.parts.get::<Self>()?.active();
        let data = EmevdData::of(project)?;
        let no_file = || AppError::not_found(words(project).format("EMEVD_Link_No_File", &[file]));
        let file = data.file_named(file).ok_or_else(no_file)?;
        let (id, is_read, can_read) = (file.id, file.content().is_some(), file.problem().is_none());
        let line = rest.get(1).and_then(|line| line.parse().ok());
        let link = rest.first().and_then(|event| event.parse().ok()).map(|event| Link { event, line });
        let Some(link) = link else { return Self::select_file(project, view, id) };
        if is_read {
            return Self::follow(project, view, id, link);
        }
        Self::select_file(project, view, id)?;
        match can_read {
            true => Self::change(project, view, ViewChange::Active, |view| view.link = Some(link)),
            false => Ok(()),
        }
    }

    pub(crate) fn files_changed(project: &Project) -> Result<()> {
        for (view, _) in project.parts.get::<Self>()?.open_views() {
            emit(project, view, ViewChange::Filter);
        }
        Ok(())
    }

    pub(crate) fn show_link(project: &mut Project, view: u32, file: u32, event: Option<i64>) -> Result<()> {
        let target = EmevdData::of(project)?.file(file)?;
        let Some(event) = event else { return Self::select_file(project, view, file) };
        let link = Link { event, line: None };
        if target.content().is_some() {
            return Self::follow(project, view, file, link);
        }
        Self::select_file(project, view, file)?;
        Self::change(project, view, ViewChange::Active, |view| view.link = Some(link))
    }

    fn follow(project: &mut Project, view: u32, file: u32, link: Link) -> Result<()> {
        let file = EmevdData::of(project)?.file(file)?;
        let Some(event) = file.with_id(link.event) else {
            let (id, name) = (link.event, file.name.clone());
            Self::select_file(project, view, file.id)?;
            return Err(AppError::not_found(words(project).format("EMEVD_Link_No_Event", &[&id, &name])));
        };
        let line = link.line.and_then(|line| event.lines().get(line).copied());
        let to = line.unwrap_or(event.uid);
        Self::jump_to(project, view, to)
    }
}

impl EmevdView {
    /// Opens the collapsed blocks that hide a line.
    fn open_around(&mut self, data: &EmevdData, at: &At, line: usize) {
        if self.collapsed.is_empty() {
            return;
        }
        let (lines, script) = (at.event.lines(), data.script(at.content, at.event.event()));
        let nodes = decompile(&script);
        // One block may be in another
        while let Some(head) = {
            let found = rows(&nodes, &|head| self.collapsed.contains(&lines[head]));
            found.hidden.get(&line).map(|row| found.rows[*row].line)
        } {
            self.collapsed.remove(&lines[head]);
        }
    }
}

/// Reads the file that a view shows, unless it is read, and follows a link that waited for it. The view may show another file
/// meanwhile.
fn open_file(cx: &TaskContext, view: u32) -> Result<()> {
    let Some(file) = cx.read(|project| Ok(EmevdViews::of(project, view)?.file))? else { return Ok(()) };
    let read = read_files(cx, &[file]);
    cx.edit(|project| {
        let Ok(shown) = EmevdViews::of(project, view) else { return Ok(()) };
        if !shown.is_file(file) {
            return Ok(());
        }
        let link = shown.link;
        // Also when it couldn't be read: the page asks for the reason
        EmevdViews::change(project, view, ViewChange::Active, |view| view.link = None)?;
        let is_read = EmevdData::of(project)?.file(file)?.content().is_some();
        link.filter(|_| is_read).map_or(Ok(()), |link| EmevdViews::follow(project, view, file, link))
    })?;
    read.map(drop)
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}
