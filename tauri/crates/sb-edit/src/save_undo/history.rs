use std::any::Any;
use std::collections::{BTreeSet, HashMap};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::{Arc, LazyLock};

use sb_contract::event::{Cause, DocChanged, FilesChanged, ViewChange, ViewChanged};
use sb_contract::{
    Action, AppError, ChangedIds, Changes, Description, DocId, Event, HistoryId, Part, Project, Result, Reveal, StepId,
    UnsavedFile,
};
use sb_settings::settings::Localization;

use super::commands::{StepInfo, Steps};
use super::compound::{with_failures, Compound, Merged};
use super::documents::{DocKey, Documents, UnsavedRule};
use super::save::SaveTurn;

/// Everything that changes documents, with their undo histories and unsaved marks (tauri/docs/architecture/backend.md §5).
///
/// An action that is running can't call these; a group or trial can call `execute`, `group`, `trial` and the ones that
/// only read. When something panics here, the histories stay usable and the panic goes on.
pub trait Edit {
    /// Does an action and makes it a step that can be undone. A live value is taken back first, so build an action that
    /// keeps old values after [`take_back`](Self::take_back). The answer is what changed.
    fn execute(&mut self, history: HistoryId, action: Box<dyn Action>) -> Result<Changes>;

    /// `None` when there is nothing to undo.
    fn undo(&mut self, history: HistoryId) -> Result<Option<Changes>>;

    /// Undoes the most recent individual edit of this object, crossing only
    /// edits explicitly declared independent. A group or any other action
    /// stops the search. Neither ordinary undo nor redo skips any steps.
    fn undo_independent(&mut self, history: HistoryId, object: u32) -> Result<Option<Changes>>;

    /// `None` when there is nothing to redo.
    fn redo(&mut self, history: HistoryId) -> Result<Option<Changes>>;

    /// Undoes the steps after this one, and then it. Nothing happens when it isn't a step to undo. When one step fails or is
    /// refused, those before it stay undone.
    fn undo_to(&mut self, history: HistoryId, step: StepId) -> Result<Changes>;

    /// Redoes the steps up to this one, and it. Like [`undo_to`](Self::undo_to).
    fn redo_to(&mut self, history: HistoryId, step: StepId) -> Result<Changes>;

    /// Shows a value while it is dragged, typed or picked: no step, no unsaved mark. There is one in a project, and the
    /// next one, any edit, undo or save takes it back. Call [`take_back`](Self::take_back) before you build the action, or it
    /// keeps the last live value as the old one.
    fn live(&mut self, history: HistoryId, action: Box<dyn Action>) -> Result<Changes>;

    /// Takes the live value back, if there is one. When that fails it counts as an edit without a step, and only this call
    /// gives the error.
    fn take_back(&mut self) -> Result<()>;

    /// Takes the live value back if it was shown for this history: `live/cancel`.
    fn cancel_live(&mut self, history: HistoryId) -> Result<()>;

    /// Runs something and undoes every action it executed, also after an error. No events, and nothing is unsaved afterwards.
    /// Whatever isn't part of a document has to be put back by the caller.
    fn trial<R>(&mut self, run: impl FnOnce(&mut Project) -> Result<R>) -> Result<R>;

    /// Makes one step of all actions that `run` executes, in whatever history. After an error all of them are undone. No
    /// action, no step.
    fn group<R>(
        &mut self,
        history: HistoryId,
        description: Description,
        run: impl FnOnce(&mut Project) -> Result<R>,
    ) -> Result<(R, Changes)>;

    /// Records an action that is done already, such as a painted stroke, with what it changed. Never refused, because the
    /// change is there.
    fn push_done(&mut self, history: HistoryId, action: Box<dyn Action>, changes: Changes) -> Result<()>;

    /// Changes documents in a way that can't be undone, such as reading them again. Drops the steps that touched them.
    /// After an error `change` must have left them as they were; the steps stay then.
    fn replace(&mut self, docs: &[DocId], change: impl FnOnce(&mut Project) -> Result<Replaced>) -> Result<()>;

    /// Drops the steps of all histories that touched a document, and those that don't say what they touched. Gives their
    /// number. The other documents keep what a dropped step did. [`close_doc`](Self::close_doc) and
    /// [`replace`](Self::replace) do this themselves.
    fn drop_touching(&mut self, doc: DocId) -> Result<usize>;

    /// How many steps [`drop_touching`](Self::drop_touching) would drop, for the question before a file is unloaded.
    fn count_touching(&self, doc: DocId) -> usize;

    /// Drops the steps of a history that touched none of these documents.
    fn keep_only(&mut self, history: HistoryId, docs: &[DocId]) -> Result<()>;

    /// Takes a history out, to give it back when what it belongs to is shown again. Its documents stay open meanwhile.
    fn take(&mut self, history: HistoryId) -> Result<TakenHistory>;

    /// Puts a history back in place of the one that is there. Without the steps whose documents were closed or replaced
    /// in the meantime.
    fn restore(&mut self, history: HistoryId, steps: TakenHistory) -> Result<()>;

    /// Drops a history, when its view is closed.
    fn forget(&mut self, history: HistoryId) -> Result<()>;

    /// Discard old undo steps after a new edit in a size-limited history.
    /// This does not change documents, their save points or pending redo steps.
    fn trim_undo(&mut self, history: HistoryId, keep: usize) -> Result<()>;

    /// The history list and what the menu needs.
    fn steps(&self, history: HistoryId) -> Steps;

    /// The documents that steps still need.
    fn docs_in_history(&self) -> BTreeSet<DocId>;

    /// The documents that each step of a history touched, those that were undone too. Empty for a step that didn't say.
    fn docs_of_steps(&self, history: HistoryId) -> Vec<(StepId, Vec<DocId>)>;

    fn documents(&self) -> &Documents;

    /// Call it when the document is in the project's data, in the same edit. `Conflict` when it is open already.
    fn open_doc(&mut self, key: DocKey, rule: UnsavedRule) -> Result<DocId>;

    /// Call it before the document leaves the project's data, because a live value in it is taken back. Drops the steps that
    /// touched it and gives their number.
    fn close_doc(&mut self, doc: DocId) -> Result<usize>;

    /// The document was changed by nobody knows what, and is unsaved until the next save. For `Editor::mark_unsaved`.
    fn mark_unsaved(&mut self, doc: DocId);

    /// Fails with `Conflict` when a document was changed since the project had this version, or shows a live value. For
    /// tasks that computed an edit from what they read.
    fn check_version(&self, doc: DocId, version: u32) -> Result<()>;

    /// Sends `files-changed` if `Editor::unsaved` gives something else than the last time. Everything here does so by itself;
    /// it is for editors with unsaved marks of their own.
    fn update_unsaved(&mut self);

    /// Whether a save is running, of any editor. Ask it with the unsaved files before you close a project.
    fn is_saving(&self) -> bool;
}

/// How documents are after [`Edit::replace`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replaced {
    /// As in their files.
    AsSaved,
    /// Not saved yet.
    Unsaved,
}

/// The steps of a history that was set aside.
#[derive(Default)]
pub struct TakenHistory {
    history: History,
    drops: u32,
}

impl TakenHistory {
    pub fn len(&self) -> usize {
        self.history.undo.len() + self.history.redo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The documents its steps need.
    pub fn docs(&self) -> BTreeSet<DocId> {
        self.history.all().flat_map(|step| step.docs.iter().copied()).collect()
    }
}

struct Step {
    id: StepId,
    action: Box<dyn Action>,
    /// Everything it ever touched.
    docs: BTreeSet<DocId>,
}

impl Step {
    /// A step that doesn't say what it touched may have touched anything.
    fn touches(&self, doc: DocId) -> bool {
        self.docs.is_empty() || self.docs.contains(&doc)
    }
}

/// Both with the next one last.
#[derive(Default)]
struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl History {
    fn all(&self) -> impl Iterator<Item = &Step> {
        self.undo.iter().chain(&self.redo)
    }

    /// Drops the steps that don't satisfy `keep` and gives their number.
    fn retain(&mut self, keep: impl Fn(&Step) -> bool) -> usize {
        let before = self.undo.len() + self.redo.len();
        self.undo.retain(&keep);
        self.redo.retain(&keep);
        before - self.undo.len() - self.redo.len()
    }
}

struct Live {
    history: HistoryId,
    action: Box<dyn Action>,
    docs: Vec<DocId>,
}

/// A group or trial that is running.
#[derive(Default)]
struct Frame {
    actions: Vec<Box<dyn Action>>,
    changes: Merged,
    /// The versions of its documents before it.
    versions: HashMap<DocId, u32>,
    /// Documents in an unknown state, because something couldn't be put back.
    broken: Vec<DocId>,
}

#[derive(Default)]
pub(super) struct Histories {
    histories: HashMap<HistoryId, History>,
    live: Option<Live>,
    frames: Vec<Frame>,
    is_running: bool,
    /// What the last `files-changed` said.
    unsaved: Vec<UnsavedFile>,
    pub turn: Arc<SaveTurn>,
}

impl Part for Histories {}

pub(super) fn histories(project: &mut Project) -> &mut Histories {
    project.parts.get_or_default()
}

fn docs(project: &mut Project) -> &mut Documents {
    project.parts.get_or_default()
}

pub(super) fn has_live(project: &Project) -> bool {
    project.parts.get::<Histories>().is_ok_and(|h| h.live.is_some())
}

enum Failure {
    Error(AppError),
    Panic(Box<dyn Any + Send>),
}

impl From<AppError> for Failure {
    fn from(error: AppError) -> Self {
        Self::Error(error)
    }
}

/// The panic goes on once everything here is in order again.
fn raise<T>(result: Result<T, Failure>) -> Result<T> {
    result.map_err(|failure| match failure {
        Failure::Error(error) => error,
        Failure::Panic(panic) => resume_unwind(panic),
    })
}

fn guarded<T>(run: impl FnOnce() -> Result<T>) -> Result<T, Failure> {
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(result) => result.map_err(Failure::Error),
        Err(panic) => Err(Failure::Panic(panic)),
    }
}

fn run_action(project: &mut Project, run: impl FnOnce(&mut Project) -> Result<Changes>) -> Result<Changes, Failure> {
    histories(project).is_running = true;
    let result = guarded(|| run(project));
    histories(project).is_running = false;
    result
}

/// For whatever may not be called by an action.
fn check_idle(project: &mut Project) -> Result<()> {
    match histories(project).is_running {
        true => Err(AppError::internal("An action tried to run another edit")),
        false => Ok(()),
    }
}

/// For whatever may not be called in a group or trial either. Takes a live value back.
fn begin(project: &mut Project) -> Result<()> {
    check_idle(project)?;
    if !histories(project).frames.is_empty() {
        return Err(AppError::internal("This can't be part of a group or a trial"));
    }
    project.take_back()
}

fn check_allowed(project: &Project, history: HistoryId) -> Result<()> {
    let reason = project.shared.editor(history.editor).and_then(|editor| editor.refuse(project, history));
    reason.map_or(Ok(()), |reason| Err(AppError::refused(reason)))
}

/// Gives the documents a new version and tells everyone.
fn announce(project: &mut Project, cause: Cause, changes: &Changes) {
    let version = project.next_version();
    for doc in &changes.docs {
        docs(project).set_version(*doc, version);
    }
    project.emit(Event::DocChanged(DocChanged {
        project: project.id,
        cause,
        version,
        docs: changes.docs.clone(),
        ids: changes.ids.clone(),
    }));
    if let Some(Reveal { editor, view, objects }) = &changes.reveal {
        if let Some(owner) = project.shared.editor(editor).cloned() {
            owner.reveal(project, *view, objects);
        }
        emit_view(project, HistoryId { editor, view: *view }, ViewChange::Selection);
    }
    project.update_unsaved();
}

fn emit_view(project: &Project, view: HistoryId, change: ViewChange) {
    let HistoryId { editor, view } = view;
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor: editor.to_owned(), view, change }));
}

/// Something couldn't be put back, so nobody knows how these documents are. They count as unsaved, and what older steps
/// lead back to isn't known either.
pub(super) fn broke(project: &mut Project, broken: Vec<DocId>) {
    for doc in &broken {
        if let Some(state) = docs(project).state(*doc) {
            state.changed();
        }
    }
    match histories(project).frames.last_mut() {
        Some(frame) => frame.broken.extend(broken),
        None => announce(project, Cause::Replace, &Changes { docs: broken, ids: ChangedIds::All, reveal: None }),
    }
}

/// After a panic in an action that hasn't said yet what it touches: probably something of its editor.
fn broke_editor(project: &mut Project, editor: &str) {
    let all = project.documents().of(editor).map(|(doc, _)| doc).collect();
    broke(project, all);
}

/// Makes a step of an action that was done.
fn finish(project: &mut Project, history: HistoryId, action: Box<dyn Action>, changes: &Changes) {
    if let Some(doc) = changes.docs.iter().find(|doc| !project.documents().is_open(**doc)) {
        tracing::error!("\"{}\" changed document {}, which isn't open", action.describe().name, doc.0);
    }
    let step = Step { id: StepId(project.new_id()), action, docs: changes.docs.iter().copied().collect() };
    for doc in &step.docs {
        if let Some(state) = docs(project).state(*doc) {
            state.done(step.id);
        }
    }
    let stack = histories(project).histories.entry(history).or_default();
    stack.undo.push(step);
    stack.redo.clear();
}

/// Adds an action that was done to the running group or trial. The project's version goes up, so that nothing computed in
/// between seems current.
fn add_to_frame(project: &mut Project, action: Box<dyn Action>, changes: &Changes) {
    let version = project.next_version();
    for doc in &changes.docs {
        let Some(before) = project.documents().version(*doc) else { continue };
        docs(project).set_version(*doc, version);
        if let Some(frame) = histories(project).frames.last_mut() {
            frame.versions.entry(*doc).or_insert(before);
        }
    }
    if let Some(frame) = histories(project).frames.last_mut() {
        frame.actions.push(action);
        frame.changes.add(changes.clone());
    }
}

/// Undoes what a group or trial did. It goes on after an action that can't be undone, as `CompoundAction.cs` does.
fn roll_back(project: &mut Project, mut frame: Frame) -> Result<()> {
    let mut failed = Vec::new();
    for action in frame.actions.iter_mut().rev() {
        match run_action(project, |project| action.undo(project)) {
            Ok(changes) => frame.changes.add(changes),
            Err(Failure::Error(error)) => failed.push(error),
            Err(Failure::Panic(_)) => failed.push(AppError::internal("Something went wrong inside Smithbox")),
        }
    }
    for (doc, version) in &frame.versions {
        docs(project).set_version(*doc, *version);
    }
    if !failed.is_empty() {
        frame.broken.extend(frame.changes.docs.list);
    }
    if !frame.broken.is_empty() {
        broke(project, frame.broken);
    }
    let Some(first) = failed.first().cloned() else { return Ok(()) };
    Err(with_failures(first, &failed[1..]))
}

/// Runs something as a group or trial, which stays open when it worked.
fn in_frame<R>(project: &mut Project, run: impl FnOnce(&mut Project) -> Result<R>) -> (Result<R, Failure>, Frame) {
    let depth = histories(project).frames.len();
    histories(project).frames.push(Frame::default());
    let result = guarded(|| run(project));
    let frames = &mut histories(project).frames;
    debug_assert_eq!(frames.len(), depth + 1);
    frames.truncate(depth + 1);
    let frame = frames.pop().unwrap_or_default();
    (result, frame)
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Undo,
    Redo,
}

impl Way {
    fn cause(self, history: HistoryId) -> Cause {
        match self {
            Self::Undo => Cause::Undo { history },
            Self::Redo => Cause::Redo { history },
        }
    }

    fn stacks(self, stack: &mut History) -> (&mut Vec<Step>, &mut Vec<Step>) {
        match self {
            Self::Undo => (&mut stack.undo, &mut stack.redo),
            Self::Redo => (&mut stack.redo, &mut stack.undo),
        }
    }
}

/// Undoes or redoes one step, without telling anyone. A step that fails stays where it was, so that the user can try again.
fn move_step(
    project: &mut Project,
    history: HistoryId,
    way: Way,
    object: Option<u32>,
) -> Result<Option<Changes>, Failure> {
    let stack = histories(project).histories.entry(history).or_default();
    let from = way.stacks(stack).0;
    let index = match object {
        None => from.len().checked_sub(1),
        Some(id) => from
            .iter()
            .enumerate()
            .rev()
            .map_while(|(i, step)| Some((i, step.action.independent_object()?)))
            .find(|(_, key)| *key == id)
            .map(|(i, _)| i),
    };
    let Some(index) = index else { return Ok(None) };
    check_allowed(project, history)?;
    let stack = histories(project).histories.entry(history).or_default();
    let mut step = way.stacks(stack).0.remove(index);
    let result = run_action(project, |project| match way {
        Way::Undo => step.action.undo(project),
        Way::Redo => step.action.apply(project, true),
    });
    let result = result.map(|changes| {
        step.docs.extend(&changes.docs);
        for doc in &step.docs {
            let later = if object.is_some() {
                let stack = histories(project).histories.entry(history).or_default();
                stack.undo[index..].iter().filter(|s| s.touches(*doc)).map(|s| s.id).collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            match docs(project).state(*doc) {
                Some(state) if !later.is_empty() => state.undone_before(step.id, &later),
                Some(state) if way == Way::Undo => state.undone(step.id),
                Some(state) => state.done(step.id),
                None => {}
            }
        }
        // All of them, as the unsaved mark of each may have changed
        Changes { docs: step.docs.iter().copied().collect(), ..changes }
    });
    let touched: Vec<_> = step.docs.iter().copied().collect();
    let (from, to) = way.stacks(histories(project).histories.entry(history).or_default());
    if result.is_ok() {
        to.push(step);
    } else {
        from.insert(index, step);
    }
    if let Err(Failure::Panic(_)) = &result {
        broke(project, touched);
    }
    result.map(Some)
}

fn move_one(project: &mut Project, history: HistoryId, way: Way, object: Option<u32>) -> Result<Option<Changes>> {
    begin(project)?;
    let changes = raise(move_step(project, history, way, object))?;
    if let Some(changes) = &changes {
        if let Some(owner) = project.shared.editor(history.editor).cloned() {
            owner.show_step(project, history.view, &changes.docs);
        }
        announce(project, way.cause(history), changes);
    }
    Ok(changes)
}

fn move_to(project: &mut Project, history: HistoryId, step: StepId, way: Way) -> Result<Changes> {
    begin(project)?;
    let steps = way.stacks(histories(project).histories.entry(history).or_default()).0;
    let Some(index) = steps.iter().position(|other| other.id == step) else { return Ok(Changes::default()) };
    let count = steps.len() - index;
    let mut all = Merged::default();
    let mut moved = 0;
    let result = loop {
        if moved == count {
            break Ok(());
        }
        match move_step(project, history, way, None) {
            Ok(Some(changes)) => all.add_step(changes),
            Ok(None) => break Ok(()),
            Err(failure) => break Err(failure),
        }
        moved += 1;
    };
    let changes = all.into();
    if moved > 0 {
        announce(project, way.cause(history), &changes);
    }
    raise(result.map(|()| changes))
}

fn retain(project: &mut Project, history: HistoryId, keep: impl Fn(&Step) -> bool) -> usize {
    let Some(stack) = histories(project).histories.get_mut(&history) else { return 0 };
    let count = stack.retain(keep);
    if count > 0 {
        emit_view(project, history, ViewChange::History);
    }
    count
}

fn drop_steps(project: &mut Project, doc: DocId) -> usize {
    docs(project).note_drop(doc);
    let mut all: Vec<_> = histories(project).histories.keys().copied().collect();
    all.sort_unstable();
    all.into_iter().map(|history| retain(project, history, |step| !step.touches(doc))).sum()
}

fn text(project: &Project, key: &str) -> String {
    project.shared.get::<Localization>().get(key).to_owned()
}

impl Edit for Project {
    fn execute(&mut self, history: HistoryId, mut action: Box<dyn Action>) -> Result<Changes> {
        check_idle(self)?;
        let is_in_frame = !histories(self).frames.is_empty();
        if !is_in_frame {
            self.take_back()?;
        }
        check_allowed(self, history)?;
        let result = run_action(self, |project| action.apply(project, false));
        if let Err(Failure::Panic(_)) = &result {
            broke_editor(self, history.editor);
        }
        let changes = raise(result)?;
        if is_in_frame {
            add_to_frame(self, action, &changes);
        } else {
            finish(self, history, action, &changes);
            announce(self, Cause::Edit { history }, &changes);
        }
        Ok(changes)
    }

    fn undo(&mut self, history: HistoryId) -> Result<Option<Changes>> {
        move_one(self, history, Way::Undo, None)
    }

    fn undo_independent(&mut self, history: HistoryId, object: u32) -> Result<Option<Changes>> {
        move_one(self, history, Way::Undo, Some(object))
    }

    fn redo(&mut self, history: HistoryId) -> Result<Option<Changes>> {
        move_one(self, history, Way::Redo, None)
    }

    fn undo_to(&mut self, history: HistoryId, step: StepId) -> Result<Changes> {
        move_to(self, history, step, Way::Undo)
    }

    fn redo_to(&mut self, history: HistoryId, step: StepId) -> Result<Changes> {
        move_to(self, history, step, Way::Redo)
    }

    fn live(&mut self, history: HistoryId, mut action: Box<dyn Action>) -> Result<Changes> {
        begin(self)?;
        check_allowed(self, history)?;
        let result = run_action(self, |project| action.apply(project, false));
        if let Err(Failure::Panic(_)) = &result {
            broke_editor(self, history.editor);
        }
        let changes = raise(result)?;
        histories(self).live = Some(Live { history, action, docs: changes.docs.clone() });
        announce(self, Cause::Live { history }, &Changes { reveal: None, ..changes.clone() });
        Ok(changes)
    }

    fn take_back(&mut self) -> Result<()> {
        check_idle(self)?;
        let Some(mut live) = histories(self).live.take() else { return Ok(()) };
        match run_action(self, |project| live.action.undo(project)) {
            Ok(changes) => {
                let mut all = Merged::default();
                all.docs.extend(live.docs);
                all.add(Changes { reveal: None, ..changes });
                announce(self, Cause::Live { history: live.history }, &all.into());
                Ok(())
            }
            Err(failure) => {
                broke(self, live.docs);
                raise(Err(failure))
            }
        }
    }

    fn cancel_live(&mut self, history: HistoryId) -> Result<()> {
        match histories(self).live.as_ref().is_some_and(|live| live.history == history) {
            true => self.take_back(),
            false => Ok(()),
        }
    }

    fn trial<R>(&mut self, run: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        check_idle(self)?;
        if histories(self).frames.is_empty() {
            self.take_back()?;
        }
        let before = self.take_events();
        let (result, frame) = in_frame(self, run);
        // What was sent meanwhile is about things that are about to be gone
        self.take_events();
        before.into_iter().for_each(|event| self.emit(event));
        let rolled_back = roll_back(self, frame);
        self.update_unsaved();
        let result = raise(result)?;
        rolled_back.map(|()| result)
    }

    fn group<R>(
        &mut self,
        history: HistoryId,
        description: Description,
        run: impl FnOnce(&mut Project) -> Result<R>,
    ) -> Result<(R, Changes)> {
        check_idle(self)?;
        if histories(self).frames.is_empty() {
            self.take_back()?;
        }
        check_allowed(self, history)?;
        let (result, frame) = in_frame(self, run);
        let result = match result {
            Ok(result) => result,
            Err(Failure::Error(error)) => {
                return Err(match roll_back(self, frame) {
                    Ok(()) => error,
                    Err(second) => with_failures(error, &[second]),
                });
            }
            Err(panic) => {
                let _ = roll_back(self, frame);
                return raise(Err(panic));
            }
        };
        let changes = Changes::from(frame.changes);
        if !frame.actions.is_empty() {
            let action = Box::new(Compound::new(description, frame.actions));
            if let Some(outer) = histories(self).frames.last_mut() {
                for (doc, version) in frame.versions {
                    outer.versions.entry(doc).or_insert(version);
                }
                outer.actions.push(action);
                outer.changes.add(changes.clone());
            } else {
                finish(self, history, action, &changes);
                announce(self, Cause::Edit { history }, &changes);
            }
        }
        if !frame.broken.is_empty() {
            broke(self, frame.broken);
        }
        Ok((result, changes))
    }

    fn push_done(&mut self, history: HistoryId, action: Box<dyn Action>, changes: Changes) -> Result<()> {
        check_idle(self)?;
        if !histories(self).frames.is_empty() {
            add_to_frame(self, action, &changes);
            return Ok(());
        }
        let taken_back = self.take_back();
        finish(self, history, action, &changes);
        announce(self, Cause::Edit { history }, &changes);
        taken_back
    }

    fn replace(
        &mut self,
        docs_replaced: &[DocId],
        change: impl FnOnce(&mut Project) -> Result<Replaced>,
    ) -> Result<()> {
        begin(self)?;
        histories(self).is_running = true;
        let result = guarded(|| change(self));
        histories(self).is_running = false;
        if let Err(Failure::Panic(_)) = &result {
            broke(self, docs_replaced.to_vec());
        }
        let replaced = raise(result)?;
        for doc in docs_replaced {
            drop_steps(self, *doc);
            if let Some(state) = docs(self).state(*doc) {
                state.changed();
                if replaced == Replaced::AsSaved {
                    state.end_save(state.begin_save());
                }
            }
        }
        let changes = Changes { docs: docs_replaced.to_vec(), ids: ChangedIds::All, reveal: None };
        announce(self, Cause::Replace, &changes);
        Ok(())
    }

    fn drop_touching(&mut self, doc: DocId) -> Result<usize> {
        check_idle(self)?;
        if !histories(self).frames.is_empty() {
            return Err(AppError::internal("Steps can't be dropped in a group or a trial"));
        }
        if histories(self).live.as_ref().is_some_and(|live| live.docs.is_empty() || live.docs.contains(&doc)) {
            if let Err(error) = self.take_back() {
                tracing::error!("A live value couldn't be taken back: {error}");
            }
        }
        let count = drop_steps(self, doc);
        Ok(count)
    }

    fn count_touching(&self, doc: DocId) -> usize {
        let Ok(state) = self.parts.get::<Histories>() else { return 0 };
        state.histories.values().flat_map(History::all).filter(|step| step.touches(doc)).count()
    }

    fn keep_only(&mut self, history: HistoryId, docs: &[DocId]) -> Result<()> {
        begin(self)?;
        retain(self, history, |step| docs.iter().any(|doc| step.docs.contains(doc)));
        Ok(())
    }

    fn take(&mut self, history: HistoryId) -> Result<TakenHistory> {
        begin(self)?;
        let drops = self.documents().drops();
        let taken = histories(self).histories.remove(&history).unwrap_or_default();
        emit_view(self, history, ViewChange::History);
        Ok(TakenHistory { history: taken, drops })
    }

    fn restore(&mut self, history: HistoryId, steps: TakenHistory) -> Result<()> {
        begin(self)?;
        let TakenHistory { history: mut taken, drops } = steps;
        let documents = self.documents();
        let is_good = |step: &Step| match step.docs.is_empty() {
            true => documents.drops() == drops,
            false => step.docs.iter().all(|doc| documents.is_same_since(*doc, drops)),
        };
        taken.retain(is_good);
        histories(self).histories.insert(history, taken);
        emit_view(self, history, ViewChange::History);
        Ok(())
    }

    fn forget(&mut self, history: HistoryId) -> Result<()> {
        begin(self)?;
        histories(self).histories.remove(&history);
        emit_view(self, history, ViewChange::History);
        Ok(())
    }

    fn trim_undo(&mut self, history: HistoryId, keep: usize) -> Result<()> {
        begin(self)?;
        if let Some(stack) = histories(self).histories.get_mut(&history) {
            let excess = stack.undo.len().saturating_sub(keep);
            if excess > 0 {
                stack.undo.drain(..excess);
                emit_view(self, history, ViewChange::History);
            }
        }
        Ok(())
    }

    fn steps(&self, history: HistoryId) -> Steps {
        let stack = self.parts.get::<Histories>().ok().and_then(|h| h.histories.get(&history));
        let list = |steps: &[Step]| {
            let infos = steps.iter().rev().map(|step| {
                let Description { name, details } = step.action.describe();
                StepInfo { id: step.id, name, details }
            });
            infos.collect()
        };
        Steps {
            version: self.version(),
            refused: check_allowed(self, history).err().map(|error| error.message),
            undo: stack.map(|stack| list(&stack.undo)).unwrap_or_default(),
            redo: stack.map(|stack| list(&stack.redo)).unwrap_or_default(),
        }
    }

    fn docs_in_history(&self) -> BTreeSet<DocId> {
        let Ok(state) = self.parts.get::<Histories>() else { return BTreeSet::new() };
        state.histories.values().flat_map(History::all).flat_map(|step| step.docs.iter().copied()).collect()
    }

    fn docs_of_steps(&self, history: HistoryId) -> Vec<(StepId, Vec<DocId>)> {
        let steps = self.parts.get::<Histories>().ok().and_then(|h| h.histories.get(&history));
        let steps = steps.into_iter().flat_map(History::all);
        steps.map(|step| (step.id, step.docs.iter().copied().collect())).collect()
    }

    fn documents(&self) -> &Documents {
        static NONE: LazyLock<Documents> = LazyLock::new(Documents::default);
        self.parts.get::<Documents>().unwrap_or(&NONE)
    }

    fn open_doc(&mut self, key: DocKey, rule: UnsavedRule) -> Result<DocId> {
        if self.documents().find(&key).is_some() {
            return Err(AppError::conflict(text(self, "EDIT_Already_Open")).with_details(key.name()));
        }
        let doc = DocId(self.new_id());
        let version = self.version();
        docs(self).add(doc, key, rule, version);
        Ok(doc)
    }

    fn close_doc(&mut self, doc: DocId) -> Result<usize> {
        let count = self.drop_touching(doc)?;
        docs(self).remove(doc);
        self.update_unsaved();
        Ok(count)
    }

    fn mark_unsaved(&mut self, doc: DocId) {
        if let Some(state) = docs(self).state(doc) {
            state.changed();
        }
        self.update_unsaved();
    }

    fn check_version(&self, doc: DocId, version: u32) -> Result<()> {
        let live = self.parts.get::<Histories>().ok().and_then(|h| h.live.as_ref());
        match self.documents().version(doc) {
            None => Err(AppError::not_found(text(self, "EDIT_Document_Closed"))),
            Some(now) if now > version || live.is_some_and(|live| live.docs.contains(&doc)) => {
                Err(AppError::conflict(text(self, "EDIT_Changed_Meanwhile")))
            }
            Some(_) => Ok(()),
        }
    }

    fn update_unsaved(&mut self) {
        if !histories(self).frames.is_empty() {
            return;
        }
        let editors = self.shared.editors();
        let unsaved: Vec<_> = editors.iter().flat_map(|editor| editor.unsaved(self)).collect();
        let last = &mut histories(self).unsaved;
        if *last != unsaved {
            last.clone_from(&unsaved);
            self.emit(Event::FilesChanged(FilesChanged { project: self.id, unsaved }));
        }
    }

    fn is_saving(&self) -> bool {
        self.parts.get::<Histories>().is_ok_and(|h| h.turn.is_taken())
    }
}
