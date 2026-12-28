use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::SelectMode;
use sb_contract::{AppError, Event, HistoryId, Part, Project, Result};

use super::navigate::PendingLink;
use super::{MapSession, EDITOR};
use crate::page::{MapJump, Page};

/// The history of a view. A map is open in one view, so its steps are all there.
pub const fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

/// The views of the Map Editor. There is always one. A closed one leaves its place empty for the next, so that the numbers
/// of the others stay (`MapViewHandler.cs`).
#[derive(Debug, Clone)]
pub struct MapViews {
    views: Vec<Option<MapView>>,
    active: u32,
    pub(super) pending: Option<PendingLink>,
    jump: Option<MapJump>,
    framed: bool,
}

impl Part for MapViews {}

impl Default for MapViews {
    fn default() -> Self {
        Self { views: vec![Some(MapView::default())], active: 0, pending: None, jump: None, framed: false }
    }
}

#[derive(Debug, Clone)]
struct Instance(u32);

impl Default for Instance {
    fn default() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// What one view shows and has selected (`MapSelection`, `ViewportSelection`).
#[derive(Debug, Clone, Default)]
pub struct MapView {
    instance: Instance,
    map: Option<String>,
    /// In the order they were selected, also of several maps.
    objects: Vec<u32>,
    selected: HashSet<u32>,
    changed: Changed,
    pub(crate) page: Page,
}

/// What the page wasn't told yet.
#[derive(Debug, Clone, Copy, Default)]
struct Changed {
    map: bool,
    selection: bool,
}

impl MapView {
    /// The slot can be reused after closing a view. Retained tool state and pending
    /// operations must also match this identity before affecting its successor.
    pub fn instance(&self) -> u32 {
        self.instance.0
    }

    /// The map that is picked in the list (`SelectedMapID`). It needn't be open.
    pub fn map(&self) -> Option<&str> {
        self.map.as_deref()
    }

    pub fn show_map(&mut self, name: Option<&str>) {
        if self.map.as_deref() != name {
            self.map = name.map(str::to_owned);
            self.changed.map = true;
        }
        // The user can have selected another one, which isn't open, in the list
        self.changed.map |= self.page.follow(name);
    }

    /// The selected objects, in the order they were selected.
    pub fn objects(&self) -> &[u32] {
        &self.objects
    }

    pub fn is_selected(&self, object: u32) -> bool {
        self.selected.contains(&object)
    }

    pub fn select(&mut self, objects: &[u32], mode: SelectMode) {
        match mode {
            SelectMode::Replace => {
                self.objects.clear();
                self.selected.clear();
                self.add(objects);
            }
            SelectMode::Add => self.add(objects),
            SelectMode::Toggle => {
                let (off, on): (Vec<u32>, Vec<u32>) = objects.iter().partition(|object| self.is_selected(**object));
                self.remove(&off.into_iter().collect());
                self.add(&on);
            }
        }
        self.changed.selection = true;
    }

    /// Something is selected in a list of the page.
    pub(crate) fn note_selection(&mut self) {
        self.changed.selection = true;
    }

    fn add(&mut self, objects: &[u32]) {
        self.objects.extend(objects.iter().copied().filter(|object| self.selected.insert(*object)));
    }

    fn remove(&mut self, objects: &HashSet<u32>) -> bool {
        let before = self.objects.len();
        self.objects.retain(|object| !objects.contains(object));
        self.selected.retain(|object| !objects.contains(object));
        self.objects.len() != before
    }
}

impl MapViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&MapView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    /// The numbers of the open views.
    pub fn open_views(&self) -> impl Iterator<Item = (u32, &MapView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// An explicit link, unlike an ordinary mouse selection, also reveals and frames the object.
    pub(crate) fn jump(&self, view: u32) -> Option<MapJump> {
        self.jump.filter(|_| self.active == view)
    }

    pub(crate) fn needs_frame(&self, view: u32) -> Option<MapJump> {
        self.jump(view).filter(|_| !self.framed)
    }

    pub(crate) fn mark_framed(&mut self) {
        self.framed = true;
    }

    pub(super) fn cancel_jump(&mut self) {
        self.pending = None;
        self.jump = None;
    }

    /// Reveal and frame an already resolved object in its owning map and view.
    /// Looking it up again by name could select a different occurrence.
    pub fn go_to(project: &mut Project, object: u32) -> Result<()> {
        let owner = project.parts.get::<MapSession>()?.map_of(object)?;
        let (view, map) = (owner.view(), owner.name().to_owned());
        Self::update(project, view, |shown| {
            shown.show_map(Some(&map));
            shown.select(&[object], SelectMode::Replace);
        })?;
        let request = project.new_id();
        let views = project.parts.get_mut::<Self>()?;
        views.active = view;
        views.jump = Some(MapJump { request, object });
        views.framed = false;
        Ok(())
    }

    /// Changes a view and tells the page.
    pub fn update<R>(project: &mut Project, view: u32, change: impl FnOnce(&mut MapView) -> R) -> Result<R> {
        let views = project.parts.get_mut::<Self>()?;
        let shown = views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?;
        let result = change(shown);
        let changed = std::mem::take(&mut shown.changed);
        if changed.map || changed.selection {
            views.cancel_jump();
        }
        for (is_changed, change) in [(changed.map, ViewChange::Active), (changed.selection, ViewChange::Selection)] {
            if is_changed {
                emit(project, view, change);
            }
        }
        Ok(result)
    }

    /// The new view is the active one.
    pub fn open(project: &mut Project) -> Result<u32> {
        Self::add_view(project, true)
    }

    /// A link may have selected a target before the shell restores the remaining tabs.
    pub(crate) fn restore(project: &mut Project) -> Result<u32> {
        Self::add_view(project, false)
    }

    fn add_view(project: &mut Project, activate: bool) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(MapView::default());
        if activate {
            views.cancel_jump();
            views.active = free as u32;
        }
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// Fails for the last view, which stays open.
    pub(super) fn check_close(&self, view: u32) -> Result<()> {
        self.get(view)?;
        match self.open_views().count() {
            0 | 1 => Err(AppError::refused("The last view stays open")),
            _ => Ok(()),
        }
    }

    /// The last one can't be closed. Its maps have to be closed before.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        project.parts.get::<Self>()?.check_close(view)?;
        crate::scene::close_view(project, view);
        let views = project.parts.get_mut::<Self>()?;
        views.views[view as usize] = None;
        views.cancel_jump();
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        super::ViewData::forget(project, view);
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.active != view {
            views.cancel_jump();
        }
        views.active = view;
        Ok(())
    }

    /// Objects that were removed can't stay selected, whatever view has them. Actions that remove objects call it.
    pub fn deselect(project: &mut Project, objects: &[u32]) {
        let objects = objects.iter().copied().collect();
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        let removed = (0..).zip(&mut views.views).filter_map(|(number, view)| {
            let is_changed = view.as_mut()?.remove(&objects);
            is_changed.then_some(number)
        });
        let removed: Vec<u32> = removed.collect();
        if !removed.is_empty() {
            views.cancel_jump();
        }
        for view in removed {
            emit(project, view, ViewChange::Selection);
        }
    }
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

/// Tells the page that something of a view is another now.
pub(crate) fn emit(project: &Project, view: u32, change: ViewChange) {
    let (editor, project_id) = (EDITOR.to_owned(), project.id);
    project.emit(Event::ViewChanged(ViewChanged { project: project_id, editor, view, change }));
}
