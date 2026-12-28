//! What each view shows and has selected (`GparamSelection.cs`, `GparamViewHandler.cs`, `GparamCommandQueue.cs`).

use std::collections::{HashMap, HashSet};

use parking_lot::Mutex;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::{ListSelection, SelectMode};
use sb_contract::{AppError, DocId, Event, Part, Project, Result, TaskContext};
use sb_core::filter::Filter;
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{history, text, EDITOR};
use crate::gparam_core::{list, open, Field, GparamDoc, GparamFiles, Group};
use crate::search_massedit::{self, Resolved, Spots};
use crate::transfer;

/// The views of the editor. There is always one. A closed one leaves its place empty for the next, so that the numbers of the
/// others stay.
#[derive(Debug)]
pub struct GparamViews {
    views: Vec<Option<GparamView>>,
    active: u32,
    /// The ids of the files in the list, by their paths. A list needs numbers, and not every file is open.
    files: Mutex<HashMap<String, u32>>,
}

impl Part for GparamViews {}

impl Default for GparamViews {
    fn default() -> Self {
        Self { views: vec![Some(GparamView::default())], active: 0, files: Mutex::default() }
    }
}

/// A group or a field. After an import, or when a file was read again, it is found by its key.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    id: Option<u32>,
    key: String,
}

#[derive(Debug, Clone, Default)]
pub struct GparamView {
    file: Option<VfsPath>,
    /// Why the file couldn't be opened.
    failed: Option<String>,
    group: Option<Place>,
    field: Option<Place>,
    /// What to select once the file is open.
    wanted: Option<Wanted>,
    /// Those that were deleted stay in here, and are selected again when an undo brings them back.
    rows: HashSet<u32>,
    /// The one that was clicked last.
    active: Option<u32>,
    searches: HashMap<Searched, Search>,
    /// What Duplicate adds to the ID of a value.
    pub duplicate_offset: i32,
}

#[derive(Debug, Clone)]
enum Wanted {
    /// The ID of a value of the field, from a link.
    Id(String),
    /// A result of a search.
    Spots(Spots),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
pub enum Searched {
    Files,
    Groups,
    Fields,
    Values,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Search {
    pub text: String,
    /// A term has to be the whole text.
    pub exact: bool,
}

/// What is there of what a view has selected.
#[derive(Clone, Copy, Default)]
pub struct Shown<'a> {
    pub doc: Option<&'a GparamDoc>,
    pub group: Option<(u32, &'a Group)>,
    pub field: Option<(u32, &'a Field)>,
}

impl GparamView {
    pub fn file(&self) -> Option<&VfsPath> {
        self.file.as_ref()
    }

    pub fn failed(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    pub fn search(&self, what: Searched) -> Search {
        self.searches.get(&what).cloned().unwrap_or_default()
    }

    pub(super) fn filter(&self, what: Searched) -> Filter {
        self.searches.get(&what).map(|search| Filter::parse(&search.text, search.exact)).unwrap_or_default()
    }

    /// What is open and wasn't deleted.
    pub fn shown<'a>(&self, project: &'a Project) -> Result<Shown<'a>> {
        let files = project.parts.get::<GparamFiles>()?;
        let Some(doc) = self.file.as_ref().and_then(|file| files.docs().find(|doc| doc.file.path == *file)) else {
            return Ok(Shown::default());
        };
        let group = self.group.as_ref().and_then(|place| {
            let id = place.id.filter(|id| doc.group(*id).is_some()).or_else(|| doc.group_by_key(&place.key))?;
            Some((id, doc.group(id)?))
        });
        let field = self.field.as_ref().zip(group).and_then(|(place, (group, _))| {
            let is_there = |id: &u32| doc.field(*id).is_some_and(|field| field.group == group);
            let id = place.id.filter(is_there).or_else(|| doc.field_by_key(group, &place.key))?;
            Some((id, doc.field(id)?))
        });
        Ok(Shown { doc: Some(doc), group, field })
    }

    /// The selected values of the field, in their order.
    pub fn rows(&self, shown: &Shown) -> Vec<u32> {
        let rows = shown.field.map_or(&[][..], |(_, field)| &field.rows);
        rows.iter().copied().filter(|row| self.rows.contains(row)).collect()
    }

    pub fn active(&self, shown: &Shown) -> Option<u32> {
        self.active.filter(|row| shown.field.is_some_and(|(_, field)| field.rows.contains(row)))
    }

    fn select_file(&mut self, file: VfsPath) {
        *self = Self {
            file: Some(file),
            searches: std::mem::take(&mut self.searches),
            duplicate_offset: self.duplicate_offset,
            ..Self::default()
        };
    }

    fn clear_rows(&mut self) {
        self.rows.clear();
        (self.active, self.wanted) = (None, None);
    }

    fn select_rows(&mut self, selection: &ListSelection, current: &[u32]) {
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
                self.rows.retain(|row| current.contains(row));
                for row in ids {
                    // The last one stays, as in C#
                    if !self.rows.contains(&row) {
                        self.rows.insert(row);
                    } else if self.rows.len() > 1 {
                        self.rows.remove(&row);
                    }
                }
                self.active = selection.active.or(self.active).filter(|row| self.rows.contains(row));
                self.active = self.active.or_else(|| current.iter().copied().find(|row| self.rows.contains(row)));
            }
        }
        self.wanted = None;
    }

    /// Selects what a link or a search asked for, once the file is open. `false` when it isn't there.
    fn find_wanted(&mut self, project: &Project) -> Result<bool> {
        if self.wanted.is_none() {
            return Ok(true);
        }
        let shown = self.shown(project)?;
        let Some(doc) = shown.doc else { return Ok(true) };
        let rows = match self.wanted.take() {
            None => return Ok(true),
            // The last one with this ID
            Some(Wanted::Id(wanted)) => {
                let rows = shown.field.into_iter().flat_map(|(field, _)| doc.rows(field));
                rows.filter(|(_, row)| row.id.to_string() == wanted).last().map(|(row, _)| row)
            }
            Some(Wanted::Spots(spots)) => {
                let Some(Resolved { group, field, row }) = spots.resolve(doc) else { return Ok(false) };
                let place = |id, key: &String| Place { id: Some(id), key: key.clone() };
                let is_other_group = shown.group.is_none_or(|(shown, _)| shown != group);
                self.group = doc.group(group).map(|found| place(group, &found.key));
                if let Some((id, field)) = field.and_then(|id| Some((id, doc.field(id)?))) {
                    if shown.field.is_some_and(|(shown, _)| shown == id) && row.is_none() {
                        return Ok(true);
                    }
                    self.field = Some(place(id, &field.key));
                } else if is_other_group {
                    self.field = None;
                } else {
                    return Ok(true);
                }
                row
            }
        };
        self.rows = rows.into_iter().collect();
        self.active = rows;
        Ok(true)
    }
}

impl GparamViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&GparamView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub fn open_views(&self) -> impl Iterator<Item = (u32, &GparamView)> {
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
        views.views[free] = Some(GparamView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. Its steps go with it.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused(text(project, "GPARAM_View_Last")));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        project.forget(history(view))?;
        search_massedit::forget(project, view);
        transfer::forget(project, view);
        crate::merge::forget(project, view);
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    fn change<R>(
        project: &mut Project,
        view: u32,
        what: ViewChange,
        change: impl FnOnce(&mut GparamView) -> R,
    ) -> Result<R> {
        let views = project.parts.get_mut::<Self>()?;
        let shown = views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?;
        let result = change(shown);
        emit(project, view, what);
        Ok(result)
    }

    pub fn search(project: &mut Project, view: u32, what: Searched, search: Search) -> Result<()> {
        Self::change(project, view, ViewChange::Filter, |view| {
            view.searches.insert(what, search);
        })
    }

    pub fn set_duplicate_offset(project: &mut Project, view: u32, offset: i32) -> Result<()> {
        Self::change(project, view, ViewChange::Selection, |view| view.duplicate_offset = offset)
    }

    /// Shows a file once [`open_file`] has read it. One that is shown already stays as it is, but it is tried again after a failure.
    pub fn select_file(project: &mut Project, view: u32, file: VfsPath) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?;
        if shown.file() == Some(&file) && shown.failed.is_none() {
            return Ok(());
        }
        Self::change(project, view, ViewChange::Active, |view| view.select_file(file))
    }

    pub fn select_group(project: &mut Project, view: u32, group: u32) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?.shown(project)?;
        let Some(found) = shown.doc.and_then(|doc| doc.group(group)) else { return Ok(()) };
        if shown.group.is_some_and(|(shown, _)| shown == group) {
            return Ok(());
        }
        let place = Place { id: Some(group), key: found.key.clone() };
        Self::change(project, view, ViewChange::Active, |view| {
            (view.group, view.field) = (Some(place), None);
            view.clear_rows();
        })
    }

    pub fn select_field(project: &mut Project, view: u32, field: u32) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?.shown(project)?;
        let found = shown.doc.and_then(|doc| doc.field(field));
        let found = found.filter(|found| shown.group.is_some_and(|(group, _)| group == found.group));
        let Some(found) = found.filter(|_| shown.field.is_none_or(|(shown, _)| shown != field)) else {
            return Ok(());
        };
        let place = Place { id: Some(field), key: found.key.clone() };
        Self::change(project, view, ViewChange::Active, |view| {
            view.field = Some(place);
            view.clear_rows();
        })
    }

    pub fn select_rows(project: &mut Project, view: u32, selection: &ListSelection) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?.shown(project)?;
        let current = shown.field.map(|(_, field)| field.rows.clone()).unwrap_or_default();
        Self::change(project, view, ViewChange::Selection, |view| view.select_rows(selection, &current))
    }

    /// Follows `view/<file>[/<key of a group>[/<key of a field>[/<ID>]]]`, in the active view. The file is read afterwards, when
    /// the page sees that it isn't open.
    pub(crate) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let ["view", name, rest @ ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let file = find_linked(project, name)?;
        let view = project.parts.get::<Self>()?.active();
        let place = |at: usize| rest.get(at).map(|key| Place { id: None, key: (*key).to_owned() });
        let (group, field) = (place(0), place(1));
        let wanted = rest.get(2).map(|id| Wanted::Id((*id).to_owned()));
        Self::change(project, view, ViewChange::Active, |view| {
            view.select_file(file);
            (view.group, view.field, view.wanted) = (group, field, wanted);
        })?;
        Self::find_wanted(project, view).map(|_| ())
    }

    /// Shows what a search found: a file, or something in it. `false` when it isn't there any more. A file that isn't open is read
    /// afterwards, as with a link.
    pub(crate) fn jump(project: &mut Project, view: u32, file: VfsPath, to: Option<Spots>) -> Result<bool> {
        Self::select_file(project, view, file)?;
        Self::activate(project, view)?;
        Self::change(project, view, ViewChange::Active, |view| view.wanted = to.map(Wanted::Spots))?;
        Self::find_wanted(project, view)
    }

    /// `false` when the file is open and doesn't have it.
    fn find_wanted(project: &mut Project, view: u32) -> Result<bool> {
        let mut shown = project.parts.get::<Self>()?.get(view)?.clone();
        let is_there = shown.find_wanted(project)?;
        Self::change(project, view, ViewChange::Active, |view| *view = shown)?;
        Ok(is_there)
    }

    /// The id of a file in the list.
    pub(super) fn file_id(&self, project: &Project, path: &VfsPath) -> u32 {
        *self.files.lock().entry(path.key().to_owned()).or_insert_with(|| project.new_id())
    }

    pub(super) fn file_by_id<'a>(&self, project: &'a Project, id: u32) -> Option<&'a FileEntry> {
        let files = self.files.lock();
        list(project).ok()?.iter().find(|file| files.get(file.path.key()) == Some(&id))
    }

    /// The list of files changed, or how they compare with the game's.
    pub(crate) fn files_changed(project: &mut Project, gone: Option<&VfsPath>) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        for view in views.views.iter_mut().flatten() {
            if gone.is_some() && view.file.as_ref() == gone {
                *view = GparamView { searches: std::mem::take(&mut view.searches), ..GparamView::default() };
            }
        }
        let open: Vec<_> = views.open_views().map(|(number, _)| number).collect();
        for view in open {
            emit(project, view, ViewChange::Active);
        }
        Ok(())
    }
}

/// Reads the file that a view shows, unless it is open. Another one may be selected meanwhile.
pub(super) fn open_file(cx: &TaskContext, view: u32) -> Result<()> {
    let file = cx.read(|project| Ok(project.parts.get::<GparamViews>()?.get(view)?.file().cloned()))?;
    let Some(file) = file else { return Ok(()) };
    let opened: Result<DocId> = open(cx, &file);
    cx.edit(|project| {
        let Ok(shown) = project.parts.get::<GparamViews>()?.get(view) else { return Ok(()) };
        if shown.file() != Some(&file) {
            return Ok(());
        }
        let failed = opened.as_ref().err().map(|error| error.message.clone());
        GparamViews::change(project, view, ViewChange::Active, |view| view.failed = failed)?;
        if GparamViews::find_wanted(project, view)? {
            return Ok(());
        }
        Err(AppError::refused(text(project, "GPARAM_SearchTool_Stale_Result")))
    })?;
    opened.map(|_| ())
}

/// Whether the list has a file: of Bloodborne's two kinds only one is shown.
pub(crate) fn is_listed(project: &Project, file: &FileEntry) -> bool {
    let is_bloodborne = project.parts.get::<ProjectModel>().is_ok_and(|model| model.descriptor.project_type == BB);
    let has_binders = project.shared.get::<Settings>().gparam_editor.GparamEditor_File_List_Display_BB_BND_Files;
    !is_bloodborne || (&*file.extension == "gparambnd") == has_binders
}

pub(super) const BB: sb_contract::ProjectType = sb_contract::ProjectType::BB;

/// The file with this name, if possible one that the list shows. Otherwise the last one, as in C#.
fn find_linked(project: &Project, name: &str) -> Result<VfsPath> {
    let named = || list(project).unwrap_or_default().iter().filter(|file| file.name.eq_ignore_ascii_case(name));
    let found = named().rev().find(|file| is_listed(project, file)).or_else(|| named().next_back());
    found.map(|file| file.path.clone()).ok_or_else(|| {
        let words = project.shared.get::<Localization>();
        AppError::not_found(words.format("GPARAM_File_Not_In_List", &[&name]))
    })
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}

/// The name of a file as the list has it.
pub(super) fn name_of(project: &Project, path: &VfsPath) -> String {
    let entry = list(project).ok().and_then(|files| files.iter().find(|file| file.path == *path));
    entry.map_or_else(|| path.file_name().to_owned(), |file| file.name.to_string())
}
