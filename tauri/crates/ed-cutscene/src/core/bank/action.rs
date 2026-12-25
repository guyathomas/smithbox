//! Changing what is in a cutscene.

use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, Project, Result};
use sb_edit::Edit;

use super::cutscenes::no_cutscene;
use super::{text, Contents, CutsceneBank, EDITOR};
use crate::core::{merge, Content, NewId};

/// The undo history of a view of the Cutscene Editor. Each has its own.
pub fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

/// A cutscene as it is now, for a change that takes too long to do in one go. The answer is for [`commit`].
pub fn snapshot(project: &mut Project, doc: DocId) -> Result<Arc<Content>> {
    project.take_back()?;
    current(project, doc)
}

fn current(project: &Project, doc: DocId) -> Result<Arc<Content>> {
    let bank = project.parts.get::<CutsceneBank>()?;
    if bank.cutscene(doc)?.is_reverting {
        return Err(AppError::refused(text(project, "CUTSCENE_File_Pending_Revert", &[])));
    }
    bank.content(doc).cloned()
}

/// Changes a cutscene and makes it a step of a view's history. `name` is the localization key of what the user calls it. The
/// answer is that of `change` and what changed, or `None` when nothing did.
///
/// Fails, and changes nothing, when `change` does.
pub fn edit<R>(
    project: &mut Project,
    view: u32,
    doc: DocId,
    name: &str,
    change: impl FnOnce(&mut Content, NewId) -> Result<R>,
) -> Result<Option<(R, Changes)>> {
    let before = snapshot(project, doc)?;
    let mut after = Content::clone(&before);
    let answer = change(&mut after, &mut || project.new_id())?;
    let changes = commit(project, view, doc, name, before, after)?;
    Ok(changes.map(|changes| (answer, changes)))
}

/// Makes what was done to a [`snapshot`] a step. What else was edited since stays. `None` when nothing was done.
pub fn commit(
    project: &mut Project,
    view: u32,
    doc: DocId,
    name: &str,
    before: Arc<Content>,
    after: Content,
) -> Result<Option<Changes>> {
    if *before == after {
        return Ok(None);
    }
    // Refused here too, because the cutscene can have been deleted since
    snapshot(project, doc)?;
    let name = text(project, name, &[]);
    let action = CutsceneAction { name, doc, before, after: Arc::new(after) };
    project.execute(history(view), Box::new(action)).map(Some)
}

/// The step of an edit, for a property grid to run. `name` is shown as it is. `None` when `change` does nothing.
pub fn prepare(
    project: &Project,
    doc: DocId,
    name: String,
    change: impl FnOnce(&mut Content) -> Result<()>,
) -> Result<Option<Box<dyn Action>>> {
    let before = current(project, doc)?;
    let mut after = Content::clone(&before);
    change(&mut after)?;
    let is_same = *before == after;
    Ok((!is_same).then(|| Box::new(CutsceneAction { name, doc, before, after: Arc::new(after) }) as Box<dyn Action>))
}

struct CutsceneAction {
    name: String,
    doc: DocId,
    before: Arc<Content>,
    after: Arc<Content>,
}

impl CutsceneAction {
    fn put(&self, project: &mut Project, from: &Arc<Content>, to: &Arc<Content>) -> Result<Changes> {
        let conflict = || AppError::conflict("The cutscene was changed in another view since. Undo that first.");
        let bank = project.parts.get_mut::<CutsceneBank>()?;
        let cutscene = bank.cutscenes.get_mut(&self.doc).ok_or_else(no_cutscene)?;
        let Contents::Read(now) = &mut cutscene.contents else { return Err(conflict()) };
        let (merged, ids) = merge(from, to, now).map_err(|_| conflict())?;
        // As a rule nothing else was changed. Then this is the step's own copy
        *now = if merged == **to { to.clone() } else { Arc::new(merged) };
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(ids), reveal: None })
    }
}

impl Action for CutsceneAction {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.put(project, &self.before, &self.after)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.put(project, &self.after, &self.before)
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}
