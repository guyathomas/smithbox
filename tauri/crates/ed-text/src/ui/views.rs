//! What each view shows and has selected (`TextViewSelection.cs`, `TextViewHandler.cs`, `TextCommandQueue.cs`).

use std::collections::{HashMap, HashSet};

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::{ListSelection, SelectMode};
use sb_contract::{AppError, DocId, Event, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::Filter;
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::listing::Listing;
use super::lists::listed_fmgs;
use super::{history, words, OfView, EDITOR};
use crate::text_core::{language_name, read_containers, Container, FmgDoc, TextBanks};

pub(super) fn register(r: &mut Registry) {
    r.edit("text/view/open", |project, (): ()| TextViews::open(project));
    r.edit("text/view/close", |project, args: OfView| TextViews::close(project, args.view));
    r.edit("text/view/activate", |project, args: OfView| TextViews::activate(project, args.view));
    r.edit("text/view/search", |project, args: SearchInView| {
        TextViews::search(project, args.view, args.list, args.search)
    });
    r.edit("text/view/select-container", |project, args: SelectContainer| {
        TextViews::select_container(project, args.view, args.container)
    });
    r.edit("text/view/select-file", |project, args: SelectFile| TextViews::select_fmg(project, args.view, args.fmg));
    r.edit("text/view/select-near", |project, args: SelectNear| TextViews::select_near(project, args.view, args.index));
    r.edit("text/view/find", find);
    r.task("text/view/open-container", |cx: TaskContext, args: OfView| open_container(&cx, args.view));
}

/// The views of the editor. There is always one. A closed one leaves its place empty for the next, so that the numbers of the
/// others stay.
#[derive(Debug)]
pub struct TextViews {
    views: Vec<Option<TextView>>,
    active: u32,
}

impl Part for TextViews {}

impl Default for TextViews {
    fn default() -> Self {
        Self { views: vec![Some(TextView::default())], active: 0 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TextView {
    container: Option<u32>,
    fmg: Option<DocId>,
    /// Those that were deleted stay in here, and are selected again when an undo brings them back. With the search `deleted`
    /// they are entries of the game.
    rows: HashSet<u32>,
    /// The one that was clicked last.
    active: Option<u32>,
    searches: HashMap<TextSearched, TextSearch>,
    /// What to show once the container is read.
    link: Option<Link>,
}

/// `<language>/<container>/<file>/<ID>`
#[derive(Debug, Clone)]
struct Link {
    language: String,
    container: String,
    fmg: String,
    id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
pub enum TextSearched {
    Containers,
    Files,
    Entries,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TextSearch {
    pub text: String,
    /// A term has to be the whole text.
    pub exact: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchInTextView")]
pub struct SearchInView {
    pub view: u32,
    pub list: TextSearched,
    pub search: TextSearch,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectTextContainer")]
pub struct SelectContainer {
    pub view: u32,
    pub container: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectTextFile")]
pub struct SelectFile {
    pub view: u32,
    pub fmg: DocId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectTextNear")]
pub struct SelectNear {
    pub view: u32,
    /// In the FMG.
    pub index: usize,
}

/// Looks for an ID or, when there is a text, for entries that contain it.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FindTextEntry")]
pub struct FindEntry {
    pub view: u32,
    pub id: i32,
    /// Case doesn't count.
    pub text: Option<String>,
    /// Begins behind the active entry, so that doing it again finds the next one. Otherwise at the top.
    pub from_selection: bool,
}

impl TextView {
    /// The id of the container.
    pub fn container_id(&self) -> Option<u32> {
        self.container
    }

    pub fn container<'a>(&self, project: &'a Project) -> Result<Option<&'a Container>> {
        let banks = project.parts.get::<TextBanks>()?;
        Ok(self.container.and_then(|id| banks.primary.container(id)))
    }

    pub fn fmg<'a>(&self, project: &'a Project) -> Result<Option<&'a FmgDoc>> {
        let banks = project.parts.get::<TextBanks>()?;
        Ok(self.fmg.and_then(|id| banks.doc(id)))
    }

    pub fn search(&self, what: TextSearched) -> TextSearch {
        self.searches.get(&what).cloned().unwrap_or_default()
    }

    pub(super) fn filter(&self, what: TextSearched) -> Filter {
        self.searches.get(&what).map(|search| Filter::parse(&search.text, search.exact)).unwrap_or_default()
    }

    pub(super) fn is_selected(&self, entry: u32) -> bool {
        self.rows.contains(&entry)
    }

    /// The selected entries that the list shows, in its order. Those of the game with the search `deleted` aren't among them.
    pub fn selected(&self, project: &Project) -> Result<Vec<u32>> {
        let Some(fmg) = self.fmg(project)?.filter(|_| !self.rows.is_empty()) else { return Ok(Vec::new()) };
        let listing = Listing::of(project, self)?;
        let is_one = |(index, entry): &(usize, &u32)| self.rows.contains(*entry) && listing.has(fmg, *index);
        Ok(fmg.uids().iter().enumerate().filter(is_one).map(|(_, entry)| *entry).collect())
    }

    /// The entry whose text can be edited, also when the list doesn't show it.
    pub fn active(&self, project: &Project) -> Result<Option<u32>> {
        let fmg = self.fmg(project)?;
        Ok(self.active.filter(|entry| fmg.is_some_and(|fmg| fmg.index(*entry).is_some())))
    }

    fn select_one(&mut self, entry: Option<u32>) {
        self.rows = entry.into_iter().collect();
        self.active = entry;
    }

    fn select_rows(&mut self, selection: &ListSelection, current: &FmgDoc) {
        let ids = selection.ids.iter().copied();
        match selection.mode {
            SelectMode::Replace => {
                self.rows = ids.collect();
                // A range begins at the active one
                let kept = self.active.filter(|row| self.rows.len() > 1 && self.rows.contains(row));
                self.active = kept.or(selection.active).or(selection.ids.first().copied());
            }
            SelectMode::Add => {
                self.rows.extend(ids);
                self.active = selection.active.or(self.active);
            }
            SelectMode::Toggle => {
                self.rows.retain(|row| current.index(*row).is_some());
                for row in ids {
                    // The last one stays, as in C#
                    if !self.rows.contains(&row) {
                        self.rows.insert(row);
                    } else if self.rows.len() > 1 {
                        self.rows.remove(&row);
                    }
                }
                self.active = selection.active.or(self.active).filter(|row| self.rows.contains(row));
                self.active =
                    self.active.or_else(|| current.uids().iter().copied().find(|row| self.rows.contains(row)));
            }
        }
    }
}

impl TextViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&TextView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub fn open_views(&self) -> impl Iterator<Item = (u32, &TextView)> {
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
        views.views[free] = Some(TextView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. Its steps go with it.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused(words(project).get("TEXT_View_Last")));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        project.forget(history(view))?;
        crate::tools::forget(project, view);
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    fn change(project: &mut Project, view: u32, what: ViewChange, change: impl FnOnce(&mut TextView)) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        change(views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?);
        emit(project, view, what);
        Ok(())
    }

    pub fn search(project: &mut Project, view: u32, what: TextSearched, search: TextSearch) -> Result<()> {
        Self::change(project, view, ViewChange::Filter, |view| drop(view.searches.insert(what, search)))
    }

    /// Shows a container with its first file and entry. One that isn't read is empty until [`open_container`] ran.
    pub fn select_container(project: &mut Project, view: u32, container: u32) -> Result<()> {
        let found = project.parts.get::<TextBanks>()?.primary.container(container);
        let is_read = found.ok_or_else(|| AppError::not_found("The file isn't there any more"))?.is_read();
        if project.parts.get::<Self>()?.get(view)?.container == Some(container) && is_read {
            return Ok(());
        }
        Self::show_container(project, view, container)?;
        Self::show_first(project, view)
    }

    fn show_container(project: &mut Project, view: u32, container: u32) -> Result<()> {
        Self::change(project, view, ViewChange::Active, |view| {
            (view.container, view.fmg, view.link) = (Some(container), None, None);
            view.select_one(None);
        })
    }

    /// The first file in the list, unless one is shown.
    fn show_first(project: &mut Project, view: u32) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?;
        if shown.fmg.is_some() {
            return Ok(());
        }
        match listed_fmgs(project, shown)?.first().copied() {
            Some(fmg) => Self::select_fmg(project, view, fmg),
            None => Ok(()),
        }
    }

    /// Shows a file of the container that the view shows, with the first entry of the list.
    pub fn select_fmg(project: &mut Project, view: u32, fmg: DocId) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?;
        let own = shown.container(project)?;
        if shown.fmg == Some(fmg) || !own.is_some_and(|own| own.fmgs().iter().any(|own| own.id == fmg)) {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| {
            view.fmg = Some(fmg);
            view.select_one(None);
        })?;
        Self::select_near(project, view, 0)
    }

    /// Selects the entry at this place of the FMG. When the list doesn't show it, the next one that it does, or else the last
    /// one before it.
    pub fn select_near(project: &mut Project, view: u32, index: usize) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?;
        let Some(fmg) = shown.fmg(project)? else { return Ok(()) };
        let listing = Listing::of(project, shown)?;
        let count = fmg.uids().len();
        let is_listed = |index: &usize| listing.has(fmg, *index);
        let next = (index.min(count)..count).find(is_listed);
        let near = next.or_else(|| (0..index.min(count)).rev().find(is_listed)).map(|index| fmg.uids()[index]);
        Self::change(project, view, ViewChange::Selection, |view| view.select_one(near))
    }

    pub fn select_rows(project: &mut Project, view: u32, selection: &ListSelection) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?;
        let Some(fmg) = shown.fmg(project)? else { return Ok(()) };
        let mut changed = shown.clone();
        changed.select_rows(selection, fmg);
        Self::change(project, view, ViewChange::Selection, |view| *view = changed)
    }

    /// Selects one entry, wherever it is. The search goes when it hides the entry, so that the user sees it.
    pub fn reveal_entry(project: &mut Project, view: u32, entry: u32) -> Result<()> {
        let banks = project.parts.get::<TextBanks>()?;
        let Some((fmg, index)) = banks.find(entry) else { return Ok(()) };
        let (fmg_id, container) = (fmg.id, banks.container_of(fmg.id).map(|container| container.id));
        if !container.is_some_and(|container| banks.primary.container(container).is_some()) {
            return Ok(());
        }
        let mut shown = project.parts.get::<Self>()?.get(view)?.clone();
        (shown.container, shown.fmg, shown.link) = (container, Some(fmg_id), None);
        shown.select_one(Some(entry));
        if !Listing::of(project, &shown)?.has(fmg, index) {
            shown.searches.remove(&TextSearched::Entries);
        }
        Self::change(project, view, ViewChange::Active, |view| *view = shown)
    }

    /// Shows what an undo or redo changed. The selection stays when it has the entry. Of a deleted one only the file is shown.
    pub(crate) fn reveal(project: &mut Project, view: u32, entry: u32) -> Result<()> {
        let banks = project.parts.get::<TextBanks>()?;
        let shown = project.parts.get::<Self>()?.get(view)?;
        let Some(fmg) = banks.doc_of(entry) else { return Ok(()) };
        if banks.find(entry).is_some() {
            return match shown.fmg == Some(fmg) && (shown.is_selected(entry) || shown.active == Some(entry)) {
                true => Ok(()),
                false => Self::reveal_entry(project, view, entry),
            };
        }
        if shown.fmg == Some(fmg) {
            return Ok(());
        }
        let Some(container) = banks.container_of(fmg).map(|container| container.id) else { return Ok(()) };
        if shown.container != Some(container) {
            Self::show_container(project, view, container)?;
        }
        Self::select_fmg(project, view, fmg)
    }

    /// Follows `select/<language>/<container>/<file>/<ID>`, in the active view. When the container isn't read, the view shows it
    /// and [`open_container`] goes on.
    pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let ["select", language, container, fmg, id, ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let own = |part: &&str| (*part).to_owned();
        let link = Link { language: own(language), container: own(container), fmg: own(fmg), id: own(id) };
        let view = project.parts.get::<Self>()?.active();
        Self::follow(project, view, link)
    }

    fn follow(project: &mut Project, view: u32, link: Link) -> Result<()> {
        let id = link.id.parse::<i32>().ok();
        let banks = project.parts.get::<TextBanks>()?;
        // The named one first. The others, in the order in which the game uses them, are for an entry that it doesn't have
        let names = ["", "_dlc02", "_dlc2", "_dlc01", "_dlc1"].map(|end| format!("{}{end}", link.container));
        let containers = names.iter().flat_map(|name| {
            let is_it = |container: &&Container| {
                *container.file.name == **name && language_name(container.language) == link.language
            };
            banks.primary.containers().iter().filter(is_it)
        });
        for container in containers {
            if !container.is_read() && container.problem().is_none() {
                let container = container.id;
                Self::show_container(project, view, container)?;
                return Self::change(project, view, ViewChange::Active, |view| view.link = Some(link));
            }
            let fmgs = container.fmgs().iter().filter(|fmg| fmg.name == link.fmg);
            let found = fmgs.filter_map(|fmg| Some(fmg.uids()[fmg.first_with_id(id?)?])).next();
            if let Some(entry) = found {
                return Self::reveal_entry(project, view, entry);
            }
        }
        let place = format!("{} › {}", link.container, link.fmg);
        Err(AppError::not_found(words(project).format("TEXT_Link_Not_Found", &[&link.id, &place])))
    }
}

/// Reads the container that a view shows, unless it is read, and shows its first file or what a link asked for. Another
/// container may be selected meanwhile.
fn open_container(cx: &TaskContext, view: u32) -> Result<()> {
    let container = cx.read(|project| Ok(project.parts.get::<TextViews>()?.get(view)?.container))?;
    let Some(container) = container else { return Ok(()) };
    let read = read_containers(cx, &[container]);
    cx.edit(|project| {
        let Ok(shown) = project.parts.get::<TextViews>()?.get(view) else { return Ok(()) };
        if shown.container != Some(container) {
            return Ok(());
        }
        match shown.link.clone() {
            Some(link) => {
                TextViews::change(project, view, ViewChange::Active, |view| view.link = None)?;
                let followed = TextViews::follow(project, view, link);
                TextViews::show_first(project, view)?;
                followed
            }
            // Also when it couldn't be read: the page asks for the reason
            None => {
                TextViews::change(project, view, ViewChange::Active, |_| ())?;
                TextViews::show_first(project, view)
            }
        }
    })?;
    read.map(drop)
}

/// Selects the next entry that has the ID or the text. `false` when there is none (`TextFindMenu.cs`).
fn find(project: &mut Project, args: FindEntry) -> Result<bool> {
    let shown = project.parts.get::<TextViews>()?.get(args.view)?;
    let Some(fmg) = shown.fmg(project)? else { return Ok(false) };
    let count = fmg.uids().len();
    let active = shown.active(project)?.filter(|_| args.from_selection).and_then(|entry| fmg.index(entry));
    let start = active.map_or(0, |index| index + 1);
    let is_match = |index: &usize| {
        let entry = &fmg.entries()[*index];
        match args.text.as_deref() {
            Some("") => false,
            Some(part) => entry.text.as_deref().is_some_and(|text| sb_core::matching::contains_ignore_case(text, part)),
            None => entry.id == args.id,
        }
    };
    let Some(found) = (0..count).map(|n| (start + n) % count).find(is_match) else { return Ok(false) };
    let entry = fmg.uids()[found];
    TextViews::reveal_entry(project, args.view, entry)?;
    Ok(true)
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}
