//! The views of the Model Editor and the models they show or keep (`ModelViewHandler.cs`, and what `ModelEditorView.cs` does
//! to load a model).

use std::collections::{BTreeSet, HashSet};

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::SelectMode;
use sb_contract::{AppError, DocId, Event, HistoryId, Part, Project, Result};
use sb_edit::{Edit, TakenHistory};
use sb_settings::Settings;

use super::reading::is_same;
use super::{text, ModelBank, EDITOR};
use crate::ui_lists::{ModelJump, Page};

/// There is always one view. A closed one leaves its place empty for the next, so that the numbers of the others stay.
pub struct ModelViews {
    views: Vec<Option<ModelView>>,
    active: u32,
}

impl Part for ModelViews {}

impl Default for ModelViews {
    fn default() -> Self {
        Self { views: vec![Some(ModelView::default())], active: 0 }
    }
}

/// What a view shows and has selected. Every view has its own undo history.
#[derive(Default)]
pub struct ModelView {
    pub(crate) turntable: crate::scene::Turntable,
    pub(crate) preview: crate::preview::Preview,
    model: Option<DocId>,
    loading: Option<Loading>,
    /// In the order they were selected.
    selection: Vec<u32>,
    selected: HashSet<u32>,
    /// The model root can be selected even though it has no object ID.
    root_selected: bool,
    /// The models that were shown before and keep their history, the last one at the end.
    parked: Vec<Parked>,
    /// What the lists of the page keep.
    pub(crate) page: Page,
}

/// A model whose files are being read for a view, also when it is the one that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loading {
    pub container: u32,
    pub name: String,
    /// Tells it from every other load of the project, also after the editor was loaded again.
    ticket: u32,
}

/// What a view needs to read its model again.
pub(super) struct Reload {
    pub model: DocId,
    pub container: u32,
    pub name: String,
    /// Of the project, when it began.
    pub version: u32,
    /// For [`ModelViews::end_load`].
    pub ticket: u32,
}

/// A model that a view showed before, with its history and selection.
pub struct Parked {
    pub model: DocId,
    history: TakenHistory,
    selection: Vec<u32>,
}

/// What [`ModelViews::begin_load`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Begun {
    /// The view shows it already.
    Shown(DocId),
    /// Its files are to be read, for [`ModelViews::end_load`].
    Reading(u32),
}

impl Parked {
    /// Its undo and redo steps.
    pub fn steps(&self) -> usize {
        self.history.len()
    }

    fn docs(&self) -> BTreeSet<DocId> {
        self.history.docs().into_iter().chain([self.model]).collect()
    }
}

impl ModelView {
    /// Display-only rotation, independent of every other view of the same document.
    pub fn display_rotation(&self) -> sb_io::Quaternion {
        self.turntable.rotation()
    }

    /// The model it shows. `None` while another one is loaded. One that is read again stays.
    pub fn model(&self) -> Option<DocId> {
        self.model
    }

    /// The model that is being loaded.
    pub fn loading(&self) -> Option<&Loading> {
        self.loading.as_ref()
    }

    /// The models it keeps, the last one shown at the end.
    pub fn parked(&self) -> &[Parked] {
        &self.parked
    }

    /// The selected objects of the model, in the order they were selected.
    pub fn selection(&self) -> &[u32] {
        &self.selection
    }

    pub fn is_selected(&self, object: u32) -> bool {
        self.selected.contains(&object)
    }

    pub(crate) fn root_selected(&self) -> bool {
        self.root_selected
    }

    fn set_selection(&mut self, objects: impl IntoIterator<Item = u32>) {
        self.page.jump = None;
        self.root_selected = false;
        self.selection.clear();
        self.selected.clear();
        self.add(objects);
    }

    fn add(&mut self, objects: impl IntoIterator<Item = u32>) {
        self.selection.extend(objects.into_iter().filter(|object| self.selected.insert(*object)));
    }

    fn remove(&mut self, objects: &HashSet<u32>) -> bool {
        let before = self.selection.len();
        self.selection.retain(|object| !objects.contains(object));
        self.selected.retain(|object| !objects.contains(object));
        self.selection.len() != before
    }
}

/// The undo history of a view.
pub fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

impl ModelViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&ModelView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    pub(crate) fn get_mut(&mut self, view: u32) -> Result<&mut ModelView> {
        self.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)
    }

    /// What the lists keep of a view. Call [`emit`](Self::emit) after a change.
    pub(crate) fn page_mut(project: &mut Project, view: u32) -> Result<&mut Page> {
        Ok(&mut project.parts.get_mut::<Self>()?.get_mut(view)?.page)
    }

    pub(crate) fn emit(project: &Project, view: u32, change: ViewChange) {
        emit(project, view, change);
    }

    /// The open views by their numbers.
    pub fn open_views(&self) -> impl Iterator<Item = (u32, &ModelView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// The view that shows a model.
    pub fn showing(&self, model: DocId) -> Option<u32> {
        self.open_views().find(|(_, view)| view.model == Some(model)).map(|(number, _)| number)
    }

    /// The view that keeps a model it showed before.
    pub fn keeping(&self, model: DocId) -> Option<u32> {
        let keeps = |view: &ModelView| view.parked.iter().any(|parked| parked.model == model);
        self.open_views().find(|(_, view)| keeps(view)).map(|(number, _)| number)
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
        views.views[free] = Some(ModelView::default());
        if activate {
            views.active = free as u32;
        }
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// Unsaved edits of its models stay. The last view can't be closed.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused("The last view stays open"));
        }
        Self::release(project, |project| {
            project.forget(history(view))?;
            crate::collision::close(project, view);
            crate::edge::close(project, view);
            let views = project.parts.get_mut::<Self>()?;
            views.views[view as usize] = None;
            if views.active == view {
                views.active = views.open_views().last().map_or(0, |(number, _)| number);
            }
            Ok(())
        })?;
        crate::search_massedit::forget(project, view);
        crate::transfer_export::forget(project, view);
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.active != view {
            views.get_mut(view)?.page.jump = None;
        }
        views.active = view;
        Ok(())
    }

    /// Selects objects of the model that the view shows. Others are left out.
    pub fn select(project: &mut Project, view: u32, objects: &[u32], mode: SelectMode) -> Result<()> {
        Self::page_mut(project, view)?.cancel_target();
        Self::select_in(project, view, objects, mode, None)
    }

    pub(crate) fn select_link(project: &mut Project, view: u32, object: u32) -> Result<()> {
        let jump = ModelJump { request: project.new_id(), object };
        Self::select_in(project, view, &[object], SelectMode::Replace, Some(jump))
    }

    fn select_in(
        project: &mut Project,
        view: u32,
        objects: &[u32],
        mode: SelectMode,
        jump: Option<ModelJump>,
    ) -> Result<()> {
        let shown = project.parts.get::<Self>()?.get(view)?;
        let doc = shown.model.and_then(|model| project.parts.get::<ModelBank>().ok()?.doc(model));
        let known: Vec<u32> =
            objects.iter().copied().filter(|object| doc.is_some_and(|doc| doc.place(*object).is_some())).collect();
        let shown = project.parts.get_mut::<Self>()?.get_mut(view)?;
        let before = shown.selection.clone();
        let was_root = shown.root_selected;
        let was_jump = shown.page.jump.take();
        let root = shown.model.is_some_and(|model| objects.contains(&model.0));
        let select_root = match mode {
            SelectMode::Replace => root,
            SelectMode::Add => root || was_root,
            SelectMode::Toggle => root != was_root,
        };
        match mode {
            SelectMode::Replace => shown.set_selection(known),
            SelectMode::Add => shown.add(known),
            SelectMode::Toggle => {
                let (off, on): (Vec<u32>, Vec<u32>) = known.iter().partition(|object| shown.is_selected(**object));
                shown.remove(&off.into_iter().collect());
                shown.add(on);
            }
        }
        shown.root_selected = select_root && shown.selection.is_empty();
        shown.page.jump = jump;
        if shown.selection != before || shown.root_selected != was_root || jump != was_jump {
            emit(project, view, ViewChange::Selection);
        }
        Ok(())
    }

    /// Objects that were removed can't stay selected. Actions that remove some call it.
    pub fn deselect(project: &mut Project, objects: &[u32]) {
        let objects: HashSet<_> = objects.iter().copied().collect();
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        let mut changed = Vec::new();
        for (number, view) in (0..).zip(&mut views.views) {
            let Some(view) = view else { continue };
            if view.remove(&objects) {
                view.page.jump = None;
                changed.push(number);
            }
        }
        for view in changed {
            emit(project, view, ViewChange::Selection);
        }
    }

    /// Makes room for a model in a view (`ModelEditorView.LoadModel`). The one that is shown is kept with its history if it
    /// has any, or else closed; its unsaved edits stay in either case. The same model again drops the history.
    pub(super) fn begin_load(project: &mut Project, view: u32, container: u32, name: &str) -> Result<Begun> {
        project.take_back()?;
        let bank = project.parts.get::<ModelBank>()?;
        // The spelling of the file
        let open = bank.find(container, name).map(|doc| doc.id);
        bank.container(container)?;
        let views = project.parts.get::<Self>()?;
        let before = views.get(view)?.model;
        let is_it = |shown: &ModelView| {
            let is_loading = |loading: &Loading| loading.container == container && is_same(&loading.name, name);
            open.is_some() && shown.model == open || shown.loading.as_ref().is_some_and(is_loading)
        };
        if let Some((other, _)) = views.open_views().find(|(number, shown)| *number != view && is_it(shown)) {
            let message = text(project, "MODEL_View_Model_Open_In_Other_View", &[&name, &other]);
            return Err(AppError::refused(message));
        }
        if let Some((model, keeper)) = open.and_then(|model| Some((model, views.keeping(model)?))) {
            if keeper != view {
                Self::drop_parked(project, model, Some("MODEL_History_Dropped_Other_View"))?;
            }
        }

        Self::release(project, |project| {
            let shown = project.parts.get_mut::<Self>()?.get_mut(view)?;
            shown.loading = None;
            let kept = shown.parked.iter().position(|parked| Some(parked.model) == open);
            let kept = kept.map(|at| shown.parked.remove(at));
            match before {
                Some(before) => Self::put_away(project, view, before, open == Some(before))?,
                // A tool can have edited a model here
                None => project.keep_only(history(view), open.as_slice())?,
            }
            let shown = project.parts.get_mut::<Self>()?.get_mut(view)?;
            shown.set_selection([]);
            let Some(Parked { model, history: steps, selection }) = kept else { return Ok(()) };
            shown.model = Some(model);
            let count = steps.len();
            project.restore(history(view), steps)?;
            tracing::info!("{}", text(project, "MODEL_History_Restored", &[&name, &count]));
            // Restoring this history is part of the load. A pending link can still select another object.
            Self::select_in(project, view, &selection, SelectMode::Replace, None)
        })?;
        if let Some(open) = open {
            // One that something else needed until now. Its file can have changed since
            Self::close_unused(project, open)?;
        }
        let begun = match open.filter(|model| project.documents().is_open(*model)) {
            // The view kept it, it has edits that aren't saved, or a step of another view needs it
            Some(model) => {
                project.parts.get_mut::<Self>()?.get_mut(view)?.model = Some(model);
                Self::enforce_limit(project, view)?;
                Begun::Shown(model)
            }
            None => {
                let ticket = project.new_id();
                let loading = Loading { container, name: name.to_owned(), ticket };
                project.parts.get_mut::<Self>()?.get_mut(view)?.loading = Some(loading);
                Begun::Reading(ticket)
            }
        };
        emit(project, view, ViewChange::Active);
        Ok(begun)
    }

    /// The model that a view shows is to be read again, and what is unsaved in it goes. Until [`end_load`](Self::end_load) the
    /// view can't edit it, and it isn't saved (`ReloadModelFromDisk` unloads it first). A step of another view can still change
    /// it, which its version tells.
    pub(super) fn begin_reload(project: &mut Project, view: u32) -> Result<Reload> {
        project.take_back()?;
        let shown = project.parts.get::<Self>()?.get(view)?;
        if let Some(loading) = shown.loading() {
            return Err(AppError::refused(text(project, "MODEL_View_Wait_For_Load", &[&loading.name])));
        }
        let model = shown.model().ok_or_else(|| AppError::not_found("The view shows no model"))?;
        let doc = project.parts.get::<ModelBank>()?.open(model)?;
        let (container, name) = (doc.container, doc.name.clone());
        let ticket = project.new_id();
        let loading = Loading { container, name: name.clone(), ticket };
        project.parts.get_mut::<Self>()?.get_mut(view)?.loading = Some(loading);
        emit(project, view, ViewChange::Active);
        Ok(Reload { model, container, name, version: project.version(), ticket })
    }

    /// Whether the model is being read again for the view that shows it.
    pub(super) fn is_reloading(&self, model: DocId) -> bool {
        self.open_views().any(|(_, view)| view.model == Some(model) && view.loading.is_some())
    }

    /// Whether the files that were read for a view are still wanted. It ends the load. Call
    /// [`enforce_limit`](Self::enforce_limit) once the view shows the model.
    pub(super) fn end_load(project: &mut Project, view: u32, ticket: u32) -> bool {
        let shown = project.parts.get_mut::<Self>().and_then(|views| views.get_mut(view));
        let Ok(shown) = shown else { return false };
        let is_wanted = shown.loading.as_ref().is_some_and(|loading| loading.ticket == ticket);
        if is_wanted {
            shown.loading = None;
            emit(project, view, ViewChange::Active);
        }
        is_wanted
    }

    /// After [`end_load`](Self::end_load).
    pub(super) fn show(project: &mut Project, view: u32, model: DocId) -> Result<()> {
        let shown = project.parts.get_mut::<Self>()?.get_mut(view)?;
        shown.model = Some(model);
        shown.set_selection([]);
        emit(project, view, ViewChange::Active);
        Ok(())
    }

    /// Tells that something of a model changed beside its edits.
    pub(super) fn notify(project: &Project, model: DocId) {
        if let Some(view) = project.parts.get::<Self>().ok().and_then(|views| views.showing(model)) {
            emit(project, view, ViewChange::Active);
        }
    }

    /// Takes the model out of a view, with its history. Its unsaved edits stay (`UnloadModel`).
    pub fn unload(project: &mut Project, view: u32) -> Result<()> {
        project.take_back()?;
        project.parts.get::<Self>()?.get(view)?;
        Self::release(project, |project| {
            crate::collision::close(project, view);
            crate::edge::close(project, view);
            let shown = project.parts.get_mut::<Self>()?.get_mut(view)?;
            shown.model = None;
            shown.loading = None;
            shown.set_selection([]);
            project.forget(history(view))
        })?;
        Self::enforce_limit(project, view)?;
        emit(project, view, ViewChange::Active);
        Ok(())
    }

    /// Takes the shown model out of the view, and keeps it when it has steps and may be kept.
    fn put_away(project: &mut Project, view: u32, model: DocId, is_same: bool) -> Result<()> {
        let steps = project.take(history(view))?;
        crate::collision::close(project, view);
        crate::edge::close(project, view);
        let is_kept = parked_limit(project) > 0 && !steps.is_empty() && !is_same;
        let shown = project.parts.get_mut::<Self>()?.get_mut(view)?;
        shown.model = None;
        if is_kept {
            let selection = shown.selection.clone();
            shown.parked.push(Parked { model, history: steps, selection });
        }
        Ok(())
    }

    /// Drops the history of a model that a view keeps, and closes it when it is saved.
    pub fn forget_parked(project: &mut Project, model: DocId) -> Result<()> {
        Self::drop_parked(project, model, None)
    }

    fn drop_parked(project: &mut Project, model: DocId, reason: Option<&str>) -> Result<()> {
        let Some(view) = project.parts.get::<Self>()?.keeping(model) else { return Ok(()) };
        let shown = project.parts.get_mut::<Self>()?.get_mut(view)?;
        let Some(at) = shown.parked.iter().position(|parked| parked.model == model) else { return Ok(()) };
        let parked = shown.parked.remove(at);
        let steps = parked.steps();
        if let (Some(reason), Some(doc)) = (reason, project.parts.get::<ModelBank>()?.doc(model)) {
            tracing::info!("{}", text(project, reason, &[&doc.name, &steps, &view]));
        }
        for model in parked.docs() {
            Self::close_unused(project, model)?;
        }
        emit(project, view, ViewChange::History);
        Ok(())
    }

    /// Drops the oldest models over the limit, those without unsaved edits first. A load only does it at its end, as by its
    /// own name the model can turn out to be one that is kept.
    pub(super) fn enforce_limit(project: &mut Project, view: u32) -> Result<()> {
        loop {
            let parked = project.parts.get::<Self>()?.get(view)?.parked();
            if parked.len() <= parked_limit(project) {
                return Ok(());
            }
            let documents = project.documents();
            let saved = parked.iter().find(|parked| !documents.is_unsaved(parked.model));
            let Some(model) = saved.or(parked.first()).map(|parked| parked.model) else { return Ok(()) };
            Self::drop_parked(project, model, Some("MODEL_History_Dropped_Limit"))?;
        }
    }

    /// The models that views show or keep, and those that a step of a history needs.
    fn used(project: &Project) -> BTreeSet<DocId> {
        let mut used = project.docs_in_history();
        for (_, view) in project.parts.get::<Self>().iter().flat_map(|views| views.open_views()) {
            used.extend(view.model);
            used.extend(view.parked.iter().flat_map(Parked::docs));
        }
        used
    }

    /// Closes a model that nothing needs anymore, so that the next load reads its file again.
    pub(super) fn close_unused(project: &mut Project, model: DocId) -> Result<()> {
        let is_open = project.parts.get::<ModelBank>()?.doc(model).is_some();
        if is_open && !project.documents().is_unsaved(model) && !Self::used(project).contains(&model) {
            ModelBank::close_doc(project, model)?;
        }
        Ok(())
    }

    /// For a change of what views show or keep, or of their histories: closes the models that nothing needs since then.
    pub(super) fn release<R>(project: &mut Project, change: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        let before = Self::used(project);
        let result = change(project);
        for model in before.difference(&Self::used(project)) {
            Self::close_unused(project, *model)?;
        }
        result
    }
}

fn parked_limit(project: &Project) -> usize {
    let limit = project.shared.get::<Settings>().model_editor.ModelEditor_History_Parked_Limit;
    usize::try_from(limit).unwrap_or(0)
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let (editor, project_id) = (EDITOR.to_owned(), project.id);
    project.emit(Event::ViewChanged(ViewChanged { project: project_id, editor, view, change }));
}
