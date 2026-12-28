use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Project, Result};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::history;
use crate::analysis::LastSearches;
use crate::bank::{Binder, MaterialBank, EDITOR};
use crate::material::{MaterialKinds, MaterialSource};
use crate::props::PropertySection;

/// The open views and which of them links use (`MaterialViewHandler.cs`, `MaterialSelection.cs`).
#[derive(Debug, Clone)]
pub struct MaterialViews {
    /// A closed one leaves a gap, which the next new one takes.
    views: Vec<Option<MaterialView>>,
    active: u32,
    /// What a new view shows.
    first: MaterialSource,
}

impl sb_contract::Part for MaterialViews {}

#[derive(Debug, Clone)]
pub struct MaterialView {
    source: MaterialSource,
    /// Of the MTDs and of the MATBINs, so that each has its own when the user goes back to it.
    selections: [Selection; 2],
    /// Of the parameters and of the textures.
    searches: [PropertySearch; 2],
    /// Above the containers and above the files.
    list_searches: [PropertySearch; 2],
    /// Only materials that are all of these kinds are listed.
    kinds: MaterialKinds,
    changed: Changed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub binder: Option<DocId>,
    /// Always one that can be read.
    pub file: Option<u32>,
}

/// What is typed above a list or the properties. For those, `val:` before it looks for values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PropertySearch {
    pub text: String,
    /// The whole text, not a part of it.
    pub exact: bool,
}

/// The lists that have a search of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "SearchedMaterials")]
pub enum SearchedList {
    Containers,
    Files,
}

#[derive(Debug, Clone, Copy, Default)]
struct Changed {
    active: bool,
    selection: bool,
    filter: bool,
}

impl MaterialView {
    fn new(source: MaterialSource) -> Self {
        Self {
            source,
            selections: Default::default(),
            searches: Default::default(),
            list_searches: Default::default(),
            kinds: MaterialKinds::default(),
            changed: Changed::default(),
        }
    }

    pub fn source(&self) -> MaterialSource {
        self.source
    }

    pub fn selection(&self) -> Selection {
        self.selections[self.source as usize]
    }

    pub fn search(&self, section: PropertySection) -> &PropertySearch {
        &self.searches[section as usize]
    }

    pub fn list_search(&self, list: SearchedList) -> &PropertySearch {
        &self.list_searches[list as usize]
    }

    pub fn set_list_search(&mut self, list: SearchedList, search: PropertySearch) {
        self.changed.filter |= self.list_searches[list as usize] != search;
        self.list_searches[list as usize] = search;
    }

    pub fn kinds(&self) -> MaterialKinds {
        self.kinds
    }

    pub fn set_kinds(&mut self, kinds: MaterialKinds) {
        self.changed.filter |= self.kinds != kinds;
        self.kinds = kinds;
    }

    /// Shows the MTDs or the MATBINs, with what was selected there.
    pub fn select_source(&mut self, source: MaterialSource) {
        self.changed.active |= self.source != source;
        self.source = source;
    }

    fn select(&mut self, selection: Selection) {
        let old = &mut self.selections[self.source as usize];
        self.changed.active |= old.binder != selection.binder;
        self.changed.selection |= old.file != selection.file;
        *old = selection;
    }

    /// No file of the binder is selected then, as in C#, also when it was this one before.
    pub fn select_binder(&mut self, source: MaterialSource, binder: DocId) {
        self.select_source(source);
        self.select(Selection { binder: Some(binder), file: None });
    }

    /// The file is one of the binder.
    pub fn select_file(&mut self, source: MaterialSource, binder: DocId, file: u32) {
        self.select_source(source);
        self.select(Selection { binder: Some(binder), file: Some(file) });
    }

    /// `None` searches both, as a click on a problem does: it can be in either.
    pub fn set_search(&mut self, section: Option<PropertySection>, search: &PropertySearch) {
        for section in section.map_or(PropertySection::ALL.to_vec(), |section| vec![section]) {
            let old = &mut self.searches[section as usize];
            self.changed.filter |= old != search;
            old.clone_from(search);
        }
    }
}

impl MaterialViews {
    /// One view. It shows the MTDs if there are any.
    pub(crate) fn new(bank: &MaterialBank) -> Self {
        let has = |source| bank.binders().iter().any(|binder| binder.source == source);
        let first = match has(MaterialSource::Matbin) && !has(MaterialSource::Mtd) {
            true => MaterialSource::Matbin,
            false => MaterialSource::Mtd,
        };
        Self { views: vec![Some(MaterialView::new(first))], active: 0, first }
    }

    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&MaterialView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    /// The numbers of the open views.
    pub fn open_views(&self) -> impl Iterator<Item = (u32, &MaterialView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// Changes a view and tells the page.
    pub fn update<R>(project: &mut Project, view: u32, change: impl FnOnce(&mut MaterialView) -> R) -> Result<R> {
        let views = project.parts.get_mut::<Self>()?;
        let shown = views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?;
        let result = change(shown);
        let changed = std::mem::take(&mut shown.changed);
        emit_changed(project, view, changed);
        Ok(result)
    }

    /// The new view is the active one.
    pub fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(MaterialView::new(views.first));
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. What was done in the view can't be undone any more.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused("The last view stays open"));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        project.forget(history(view))?;
        project.parts.get::<LastSearches>()?.forget(view);
        sb_core::merge::editor::forget::<crate::merge::Materials>(project, view);
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    /// A file that was removed can't stay selected, whatever view has it.
    pub(super) fn revalidate(project: &mut Project) {
        let (Ok(bank), Ok(views)) = (project.parts.get::<MaterialBank>(), project.parts.get::<Self>()) else { return };
        let selected = views.open_views().flat_map(|(_, view)| view.selections).filter_map(|selection| selection.file);
        let gone: Vec<_> = selected.filter(|file| bank.find(*file).is_none()).collect();
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        let mut changed = Vec::new();
        for (number, view) in (0..).zip(&mut views.views) {
            let Some(view) = view else { continue };
            for (source, selection) in view.selections.iter_mut().enumerate() {
                if selection.file.is_some_and(|file| gone.contains(&file)) {
                    selection.file = None;
                    if source == view.source as usize {
                        changed.push(number);
                    }
                }
            }
        }
        for view in changed {
            emit(project, view, ViewChange::Selection);
        }
    }

    /// For materials that were read again: the same views with the same binders and files, if those are still there.
    pub(crate) fn moved(mut self, old: &MaterialBank, new: &MaterialBank) -> Self {
        let moved = |selection: Selection| {
            let before = old.binder(selection.binder?)?;
            let is_same = |binder: &&Binder| binder.source == before.source && binder.path == before.path;
            let binder = new.binders().iter().find(is_same)?;
            let key = selection.file.and_then(|file| Some(&old.find(file)?.2.key));
            let is_same = |key: &std::sync::Arc<str>| {
                binder.files().iter().find(|file| file.key == *key && file.material().is_some())
            };
            Some(Selection { binder: Some(binder.doc), file: key.and_then(is_same).map(|file| file.id) })
        };
        for view in self.views.iter_mut().flatten() {
            view.selections = view.selections.map(|selection| moved(selection).unwrap_or_default());
        }
        self.first = Self::new(new).first;
        self
    }

    pub(crate) fn announce(project: &Project) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views() {
            emit(project, number, ViewChange::Active);
        }
    }
}

/// Follows a link, which is what comes after `material/` (`MaterialCommandQueue.cs`): `select/<path of a material>`
/// shows it in the active view. Models have such paths; only the file name counts. Nothing happens when there is no such
/// material.
pub fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let ["select", path @ ..] = command else {
        return Err(AppError::unsupported(format!("There is no \"material/{}\"", command.join("/"))));
    };
    let view = project.parts.get::<MaterialViews>()?.active();
    if let Some(file) = project.parts.get::<MaterialBank>()?.file_of(&path.join("/")) {
        reveal(project, view, &[file]);
    }
    Ok(())
}

/// Selects a file in a view, of whatever binder and kind it is.
pub fn reveal(project: &mut Project, view: u32, files: &[u32]) {
    let Ok(bank) = project.parts.get::<MaterialBank>() else { return };
    let place = |file: &u32| Some((bank.material(*file).ok()?.0, *file));
    let Some((binder, file)) = files.iter().find_map(place) else { return };
    let (source, doc) = (binder.source, binder.doc);
    // The view can have been closed since
    let _ = MaterialViews::update(project, view, |view| view.select_file(source, doc, file));
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit_changed(project: &Project, view: u32, changed: Changed) {
    for (is_changed, change) in [
        (changed.active, ViewChange::Active),
        (changed.selection, ViewChange::Selection),
        (changed.filter, ViewChange::Filter),
    ] {
        if is_changed {
            emit(project, view, change);
        }
    }
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let (editor, project_id) = (EDITOR.to_owned(), project.id);
    project.emit(Event::ViewChanged(ViewChanged { project: project_id, editor, view, change }));
}
