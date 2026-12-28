use std::collections::{HashMap, HashSet};

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::SelectMode;
use sb_contract::{AppError, DocId, Event, Part, Project, Result};
use sb_params::DetachedRow;

use crate::bank::ParamBanks;
use crate::ui_mass_edit::Structured;

/// How many places Back remembers.
const PAST: usize = 5;

/// The views of the Param Editor. There is always one. A closed one leaves its place empty for the next, so that the
/// numbers of the others stay (`ParamViewHandler.cs`).
#[derive(Debug, Clone)]
pub struct ParamViews {
    views: Vec<Option<ParamView>>,
    active: u32,
}

impl Part for ParamViews {}

impl Default for ParamViews {
    fn default() -> Self {
        Self { views: vec![Some(ParamView::default())], active: 0 }
    }
}

/// What one view shows and has selected. Every param keeps its own selection and searches (`ParamSelection.cs`).
#[derive(Debug, Clone, Default)]
pub struct ParamView {
    param: Option<DocId>,
    stay: Option<DocId>,
    /// Request number, row and field path of the most recent finder jump.
    pub(crate) field_reveal: Option<(u32, u32, String)>,
    states: HashMap<DocId, State>,
    /// Where Back leads, the last one at the end.
    past: Vec<(DocId, Option<u32>)>,
    table_search: String,
    changed: Changed,
}

#[derive(Debug, Clone, Default)]
struct State {
    active: Option<u32>,
    /// The ID that the active row had when it was removed.
    removed_id: Option<i32>,
    /// In the order they were selected.
    rows: Vec<u32>,
    selected: HashSet<u32>,
    compare_row: Option<u32>,
    compare_field: Option<u32>,
    row_search: String,
    field_search: String,
}

/// What the page wasn't told yet.
#[derive(Debug, Clone, Copy, Default)]
struct Changed {
    active: bool,
    selection: bool,
    filter: bool,
}

impl State {
    fn add(&mut self, rows: &[u32]) {
        self.rows.extend(rows.iter().copied().filter(|row| self.selected.insert(*row)));
    }

    /// `ids` has the rows that were removed, with their IDs.
    fn remove(&mut self, ids: &HashMap<u32, i32>) -> bool {
        let before = self.rows.len();
        self.rows.retain(|row| !ids.contains_key(row));
        self.selected.retain(|row| !ids.contains_key(row));
        let removed_id = self.active.and_then(|row| ids.get(&row)).copied();
        if removed_id.is_some() {
            (self.active, self.removed_id) = (None, removed_id);
        }
        removed_id.is_some() || self.rows.len() != before
    }

    fn clear(&mut self) {
        self.rows.clear();
        self.selected.clear();
    }

    fn set_active(&mut self, row: Option<u32>) {
        (self.active, self.removed_id) = (row, None);
        self.clear();
        self.add(row.as_slice());
    }
}

impl ParamView {
    /// The param it shows. Also set while a stay param is shown instead; [`stay`](Self::stay) says so.
    pub fn param(&self) -> Option<DocId> {
        self.param
    }

    /// Dark Souls III: the stay param that is shown. The selection of [`param`](Self::param) stays but is hidden.
    pub fn stay(&self) -> Option<DocId> {
        self.stay
    }

    fn state(&self) -> Option<&State> {
        self.states.get(&self.param?)
    }

    fn state_mut(&mut self) -> Option<&mut State> {
        self.states.get_mut(&self.param?)
    }

    /// The selected rows of the param, in the order they were selected.
    pub fn rows(&self) -> &[u32] {
        self.state().map_or(&[], |state| &state.rows)
    }

    pub fn is_selected(&self, row: u32) -> bool {
        self.state().is_some_and(|state| state.selected.contains(&row))
    }

    /// The row whose fields are shown. It needn't be selected.
    pub fn active_row(&self) -> Option<u32> {
        self.state()?.active
    }

    /// The ID of the row that was active until it was removed. `None` when another was chosen since, or none.
    pub fn removed_id(&self) -> Option<i32> {
        self.state()?.removed_id.filter(|_| self.active_row().is_none())
    }

    /// The row to compare the active one with. It can have been deleted since.
    pub fn compare_row(&self) -> Option<u32> {
        self.state()?.compare_row
    }

    /// The field that the rows are compared by, as its index in the paramdef.
    pub fn compare_field(&self) -> Option<u32> {
        self.state()?.compare_field
    }

    pub fn row_search(&self) -> &str {
        self.state().map_or("", |state| &state.row_search)
    }

    pub fn field_search(&self) -> &str {
        self.state().map_or("", |state| &state.field_search)
    }

    /// What is searched for among the groups of table params. It stays when another param is shown.
    pub fn table_search(&self) -> &str {
        &self.table_search
    }

    pub fn can_go_back(&self) -> bool {
        self.stay.is_some() && self.param.is_some() || !self.past.is_empty()
    }

    fn remember(&mut self, param: DocId, row: Option<u32>) {
        if let Some(last) = self.past.last_mut().filter(|last| last.0 == param) {
            if last.1.is_none() {
                last.1 = row;
            }
            if last.1 == row {
                return;
            }
        }
        if let Some(shown) = self.param {
            self.past.push((shown, self.active_row()));
        }
        if self.past.len() > PAST {
            self.past.remove(0);
        }
    }

    pub fn select_param(&mut self, param: DocId) {
        if self.param != Some(param) {
            self.remember(param, None);
        }
        self.show(param);
    }

    fn show(&mut self, param: DocId) {
        self.field_reveal = None;
        self.changed.active |= self.param != Some(param) || self.stay.is_some();
        self.stay = None;
        self.param = Some(param);
        self.states.entry(param).or_default();
    }

    pub fn select_stay(&mut self, stay: DocId) {
        self.field_reveal = None;
        self.changed.active |= self.stay != Some(stay);
        self.stay = Some(stay);
    }

    /// Makes this the active and only selected row, or selects nothing.
    pub fn select_row(&mut self, row: Option<u32>) {
        let (Some(param), active) = (self.param, self.active_row()) else { return };
        if active != row {
            self.remember(param, active);
        }
        self.set_active(row);
    }

    pub(super) fn set_active(&mut self, row: Option<u32>) {
        self.field_reveal = None;
        if let Some(state) = self.state_mut() {
            state.set_active(row);
            self.changed.selection = true;
        }
    }

    /// Selects rows of the param it shows. `active` is the one that was clicked.
    ///
    /// With several rows in the place of others the active row stays when it is one of them: it is where a range began.
    /// Adding and toggling leave it as it is.
    pub fn select(&mut self, rows: &[u32], mode: SelectMode, active: Option<u32>) {
        let before = self.active_row();
        match (mode, rows) {
            (SelectMode::Replace, []) => return self.select_row(None),
            (SelectMode::Replace, _) => {
                let new = before.filter(|row| rows.contains(row));
                let new = new.or(active.filter(|row| rows.contains(row))).or(rows.first().copied());
                self.select_row(new);
                if let Some(state) = self.state_mut() {
                    state.clear();
                    state.add(rows);
                }
            }
            (SelectMode::Add, _) => self.add_rows(rows),
            (SelectMode::Toggle, _) => {
                let Some(state) = self.state_mut() else { return };
                let (off, on): (Vec<u32>, Vec<u32>) = rows.iter().partition(|row| state.selected.contains(row));
                let off: HashSet<_> = off.into_iter().collect();
                state.rows.retain(|row| !off.contains(row));
                state.selected.retain(|row| !off.contains(row));
                state.add(&on);
                self.changed.selection = true;
            }
        }
        if before.is_none() && mode != SelectMode::Replace {
            if let Some(state) = self.state_mut() {
                state.active = state.rows.last().copied();
            }
        }
    }

    fn add_rows(&mut self, rows: &[u32]) {
        if let Some(state) = self.state_mut() {
            state.add(rows);
            self.changed.selection = true;
        }
    }

    pub fn set_compare_row(&mut self, row: Option<u32>) {
        if let Some(state) = self.state_mut() {
            state.compare_row = row;
            self.changed.selection = true;
        }
    }

    pub fn set_compare_field(&mut self, field: Option<u32>) {
        if let Some(state) = self.state_mut() {
            state.compare_field = field;
            self.changed.selection = true;
        }
    }

    pub fn set_row_search(&mut self, text: impl Into<String>) {
        if let Some(state) = self.state_mut() {
            state.row_search = text.into();
            self.changed.filter = true;
        }
    }

    pub fn set_field_search(&mut self, text: impl Into<String>) {
        self.field_reveal = None;
        if let Some(state) = self.state_mut() {
            state.field_search = text.into();
            self.changed.filter = true;
        }
    }

    pub fn set_table_search(&mut self, text: impl Into<String>) {
        self.table_search = text.into();
        self.changed.filter = true;
    }

    /// Goes back to the row or param before. A stay param only makes room for the param behind it. `exists` says whether
    /// a row wasn't deleted meanwhile.
    pub fn back(&mut self, exists: impl Fn(u32) -> bool) {
        if let (Some(_), Some(param)) = (self.stay, self.param) {
            return self.show(param);
        }
        let Some(mut place) = self.past.pop() else { return };
        let is_empty = |place: &(DocId, Option<u32>)| !place.1.is_some_and(&exists);
        if is_empty(&place) {
            place = self.past.pop().unwrap_or(place);
        }
        self.show(place.0);
        self.set_active(place.1.filter(|row| exists(*row)));
    }
}

impl ParamViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&ParamView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    /// The numbers of the open views.
    pub fn open_views(&self) -> impl Iterator<Item = (u32, &ParamView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// Changes a view and tells the page.
    pub fn update<R>(project: &mut Project, view: u32, change: impl FnOnce(&mut ParamView) -> R) -> Result<R> {
        let views = project.parts.get_mut::<Self>()?;
        let shown = views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?;
        let result = change(shown);
        let changed = std::mem::take(&mut shown.changed);
        for (is_changed, change) in [
            (changed.active, ViewChange::Active),
            (changed.selection, ViewChange::Selection),
            (changed.filter, ViewChange::Filter),
        ] {
            if is_changed {
                emit(project, view, change);
            }
        }
        Ok(result)
    }

    /// The new view is the active one.
    pub fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(ParamView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed.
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
        Structured::forget(project, view);
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    /// Rows that were removed can't stay selected, whatever view has them. Actions that remove rows call it with what
    /// [`DocEdit::remove`](crate::bank::DocEdit::remove) returned.
    pub fn deselect(project: &mut Project, removed: &[(usize, u32, DetachedRow)]) {
        Self::deselect_ids(project, &removed.iter().map(|(_, row, data)| (*row, data.id)).collect());
    }

    /// [`deselect`](Self::deselect) for rows and the IDs they had.
    pub(crate) fn deselect_ids(project: &mut Project, ids: &HashMap<u32, i32>) {
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        let mut changed = Vec::new();
        for (number, view) in (0..).zip(&mut views.views) {
            let Some(view) = view else { continue };
            let shown = view.param;
            for (doc, state) in &mut view.states {
                if state.remove(ids) && Some(*doc) == shown {
                    changed.push(number);
                }
            }
        }
        for view in changed {
            emit(project, view, ViewChange::Selection);
        }
    }

    /// Params that are gone can't be shown, and Back can't lead to them. A view that shows one is empty afterwards. What
    /// closes params calls it.
    pub fn forget(project: &mut Project, params: &[DocId]) {
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        let mut changed = Vec::new();
        for (number, view) in (0..).zip(&mut views.views) {
            let Some(view) = view else { continue };
            view.states.retain(|param, _| !params.contains(param));
            let places = view.past.len();
            view.past.retain(|(param, _)| !params.contains(param));
            if view.past.len() != places {
                // What is left can be the same place twice, or the one that is shown
                view.past.dedup();
                let here = view.param.map(|param| (param, view.active_row()));
                view.past.pop_if(|place| Some(*place) == here);
            }
            let shown = view.param.take_if(|param| params.contains(param));
            if shown.is_some() || view.past.len() != places {
                changed.push(number);
            }
        }
        for view in changed {
            emit(project, view, ViewChange::Active);
        }
    }

    /// The view, when it is open and shows this param.
    pub(super) fn showing(project: &Project, view: Option<u32>, doc: DocId) -> Option<(u32, &ParamView)> {
        let number = view?;
        let view = project.parts.get::<Self>().ok()?.get(number).ok()?;
        (view.param == Some(doc)).then_some((number, view))
    }

    /// For params that were read again: the same views with the same params and searches. The rows have new ids, so none is
    /// selected.
    pub(crate) fn moved(mut self, old: &ParamBanks, new: &ParamBanks) -> Self {
        let param = |doc: DocId| Some(new.primary.get(&old.doc(doc)?.name)?.id);
        let stay = |doc: DocId| {
            let name = &old.stay_param(doc.0)?.name;
            Some(new.primary.stay_params().iter().find(|stay| stay.name == *name)?.id)
        };
        for view in self.views.iter_mut().flatten() {
            let kept = std::mem::take(&mut view.states).into_iter().filter_map(|(doc, state)| {
                let State { compare_field, row_search, field_search, .. } = state;
                Some((param(doc)?, State { compare_field, row_search, field_search, ..State::default() }))
            });
            view.states = kept.collect();
            view.param = view.param.and_then(param);
            view.stay = view.stay.and_then(stay);
            view.past.clear();
            view.field_reveal = None;
        }
        self
    }

    pub(crate) fn announce(project: &Project) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views() {
            emit(project, number, ViewChange::Active);
        }
    }
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let (editor, project_id) = ("param".to_owned(), project.id);
    project.emit(Event::ViewChanged(ViewChanged { project: project_id, editor, view, change }));
}
