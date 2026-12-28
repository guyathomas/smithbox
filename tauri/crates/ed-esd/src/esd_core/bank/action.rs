//! Changing what is in an ESD.

use std::mem::swap;
use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, Project, Result, Reveal};
use sb_edit::Edit;
use sb_fx::esd::{problems, DlseProblem};
use sb_fx::esddlse::MAX_EVENT_ARGS;

use super::containers::{no_file, ScriptChange};
use super::{text, EsdBank, EDITOR};
use crate::esd_core::{Editing, EsdModel, Step};

/// An edit of one ESD, whatever it changes.
pub struct EsdAction {
    name: String,
    doc: DocId,
    file: u32,
    /// What to put in place the first time, and what it was made from.
    made: Option<(Arc<EsdModel>, Arc<EsdModel>)>,
    step: Step,
    revision: ScriptChange,
    /// The view that it was made in. It shows what an undo or redo changes.
    view: Option<u32>,
}

/// The undo history of a view of the ESD Editor. Each has its own.
pub fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

/// Changes an ESD and makes it a step of a view's history. `name` is the localization key of what the user calls it. The
/// answer is that of `change` and what changed, or `None` when nothing did.
///
/// Fails, and changes nothing, when `change` does, and when Demon's Souls couldn't hold what the ESD would then be.
pub fn edit<R>(
    project: &mut Project,
    view: u32,
    file: u32,
    name: &str,
    change: impl FnOnce(&mut Editing) -> Result<R>,
) -> Result<Option<(R, Changes)>> {
    let name = text(project, name, &[]);
    edit_named(project, view, file, name, change)
}

/// [`edit`] with the name itself.
pub fn edit_named<R>(
    project: &mut Project,
    view: u32,
    file: u32,
    name: String,
    change: impl FnOnce(&mut Editing) -> Result<R>,
) -> Result<Option<(R, Changes)>> {
    let Some((mut action, answer)) = EsdAction::named(project, file, name, change)? else { return Ok(None) };
    action.view = Some(view);
    let changes = project.execute(history(view), Box::new(action))?;
    Ok(Some((answer, changes)))
}

impl EsdAction {
    /// The same without doing it, for a group with edits of other files and for a live value.
    pub fn new<R>(
        project: &mut Project,
        file: u32,
        name: &str,
        change: impl FnOnce(&mut Editing) -> Result<R>,
    ) -> Result<Option<(Self, R)>> {
        let name = text(project, name, &[]);
        Self::named(project, file, name, change)
    }

    fn named<R>(
        project: &mut Project,
        file: u32,
        name: String,
        change: impl FnOnce(&mut Editing) -> Result<R>,
    ) -> Result<Option<(Self, R)>> {
        project.take_back()?;
        let bank = project.parts.get::<EsdBank>()?;
        let old = bank.model(file)?.clone();
        let file = bank.file(file).ok_or_else(no_file)?;
        // On a copy, so that a change that fails or panics leaves the file as it is
        let mut model = EsdModel::clone(&old);
        let mut new_id = || project.new_id();
        let mut editing = Editing::new(&mut model, &mut new_id);
        let answer = change(&mut editing)?;
        let step = editing.finish();
        if step.is_empty() {
            return Ok(None);
        }
        if let Some(problem) = file.is_dlse.then(|| new_problem(&old, &model)).flatten() {
            let arguments: [&dyn sb_settings::localization::Argument; 2] = [&problem.detail, &MAX_EVENT_ARGS];
            let problem = text(project, problem.kind.name_key(), &arguments);
            return Err(AppError::refused(text(project, "ESD_Des_Edit_Refused", &[&problem])));
        }
        let made = Some((Arc::new(model), old));
        let revision = ScriptChange::default();
        Ok(Some((Self { name, doc: file.container, file: file.id, made, step, revision, view: None }, answer)))
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let file = project.parts.get_mut::<EsdBank>()?.files.get_mut(&self.file).ok_or_else(no_file)?;
        let model = file.content.as_mut().map_err(|error| error.clone())?;
        match self.made.take() {
            Some((_, old)) if !Arc::ptr_eq(&old, model) => {
                return Err(AppError::conflict("The ESD was changed after the edit was made"));
            }
            Some((mut new, _)) => swap(model, &mut new),
            None => self.step.swap(Arc::make_mut(model)),
        }
        self.revision.swap(file);
        let mut ids = self.step.uids();
        ids.push(self.file);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(ids), reveal: None })
    }

    fn swap_back(&mut self, project: &mut Project) -> Result<Changes> {
        let mut objects = self.step.to_show();
        objects.push(self.file);
        let reveal = self.view.map(|view| Reveal { editor: EDITOR, view, objects });
        Ok(Changes { reveal, ..self.swap(project)? })
    }
}

/// What Demon's Souls can't hold in the new version, when that has more of it than the old one: the first that the old one
/// hasn't. So a file that has problems already can still be edited.
fn new_problem(old: &EsdModel, new: &EsdModel) -> Option<DlseProblem> {
    let (before, mut after) = (problems(&old.to_esd()), problems(&new.to_esd()));
    if after.len() <= before.len() {
        return None;
    }
    let first = after.iter().position(|problem| !before.contains(problem));
    Some(after.swap_remove(first.unwrap_or(after.len() - 1)))
}

impl Action for EsdAction {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        if redo {
            self.swap_back(project)
        } else {
            self.swap(project)
        }
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap_back(project)
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}
