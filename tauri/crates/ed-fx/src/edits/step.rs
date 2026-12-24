use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, Project, Result};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{FxEffect, ItemId, Snapshot};
use std::sync::Arc;

use crate::core::{open_effect, BinderRef, FxBank, ResourceList, EDITOR};

/// The history of a view of the editor.
pub fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}

type ValueEdit = Box<dyn FnOnce(&mut FxEffect) -> Result<()> + Send + Sync>;

/// Something that changes and can be put back: doing it leaves its opposite in its place.
pub enum FxChange {
    /// An effect goes into the bank, by its main version.
    Add(DocId),
    /// An effect is taken out of the bank, and the next save removes its files.
    Remove(DocId),
    /// An effect gets other contents, of the same format. A clone of it that was changed keeps the ids of its items.
    Effect(DocId, Arc<FxEffect>),
    Binders(DocId, Vec<BinderRef>),
    Alias(DocId, String),
    ResourceList(DocId, ResourceList),
    /// The values of an action or exit.
    Values(DocId, ItemId, ItemValues),
}

/// Values as they were, or what changes them the first time.
pub enum ItemValues {
    Stored(Snapshot),
    Edit(ValueEdit),
    /// While it is worked on.
    Taken,
}

impl FxChange {
    /// Changes the values of an action or exit. Nothing else may change, and an error leaves them as they were.
    pub fn values(
        doc: DocId,
        item: ItemId,
        edit: impl FnOnce(&mut FxEffect) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self::Values(doc, item, ItemValues::Edit(Box::new(edit)))
    }

    fn run(&mut self, project: &mut Project, docs: &mut Vec<DocId>) -> Result<()> {
        let bank = project.parts.get_mut::<FxBank>()?;
        match self {
            Self::Add(main) => {
                let main = *main;
                bank.add(main)?;
                docs.extend(bank.entry(main)?.versions());
                *self = Self::Remove(main);
                return Ok(());
            }
            Self::Remove(main) => {
                let main = *main;
                bank.remove(main)?;
                docs.extend(bank.entry(main)?.versions());
                *self = Self::Add(main);
                return Ok(());
            }
            Self::Effect(doc, effect) => *effect = bank.replace_effect(*doc, effect.clone())?,
            Self::Binders(doc, binders) => *binders = bank.set_binders(*doc, binders.clone())?,
            Self::Alias(doc, alias) => *alias = bank.set_alias(*doc, alias.clone())?,
            Self::ResourceList(doc, list) => *list = bank.set_resource_list(*doc, list.clone())?,
            Self::Values(doc, item, values) => {
                let effect = bank.edit(*doc)?;
                let gone = || AppError::not_found("This part of the effect isn't there any more");
                let before = effect.snapshot(*item).ok_or_else(gone)?;
                match std::mem::replace(values, ItemValues::Taken) {
                    ItemValues::Stored(stored) => {
                        if let Err(error) = effect.restore(&stored) {
                            *values = ItemValues::Stored(stored);
                            return Err(error.into());
                        }
                    }
                    ItemValues::Edit(edit) => {
                        if let Err(error) = edit(effect) {
                            effect.restore(&before)?;
                            return Err(error);
                        }
                    }
                    ItemValues::Taken => return Err(AppError::internal("An edit of values is in use")),
                }
                *values = ItemValues::Stored(before);
            }
        }
        docs.push(self.doc());
        Ok(())
    }

    fn doc(&self) -> DocId {
        match self {
            Self::Add(doc)
            | Self::Remove(doc)
            | Self::Effect(doc, _)
            | Self::Binders(doc, _)
            | Self::Alias(doc, _)
            | Self::ResourceList(doc, _)
            | Self::Values(doc, ..) => *doc,
        }
    }
}

/// One undoable edit of effects.
pub struct FxStep {
    /// To do it, or once it is done, to undo it.
    changes: Vec<FxChange>,
    description: Description,
}

impl FxStep {
    pub fn new(name: impl Into<String>, changes: Vec<FxChange>) -> Self {
        Self { changes, description: Description::new(name) }
    }

    /// Does the step in the history of a view.
    pub fn run(self, project: &mut Project, view: u32) -> Result<Changes> {
        project.execute(history(view), Box::new(self))
    }

    fn exchange(&mut self, project: &mut Project) -> Result<Changes> {
        let mut docs = Vec::new();
        for index in 0..self.changes.len() {
            let Err(error) = self.changes[index].run(project, &mut docs) else { continue };
            for done in self.changes[..index].iter_mut().rev() {
                done.run(project, &mut Vec::new())?;
            }
            return Err(error);
        }
        self.changes.reverse();
        docs.sort_unstable();
        docs.dedup();
        Ok(Changes { docs, ids: ChangedIds::All, reveal: None })
    }
}

impl Action for FxStep {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.exchange(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.exchange(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Changes what an effect consists of. The change is made to a copy, so an error leaves the effect as it was; what isn't
/// touched keeps its id. The caller has taken back a live value before.
pub fn restructure<R>(
    project: &mut Project,
    doc: DocId,
    change: impl FnOnce(&mut FxEffect) -> Result<R>,
) -> Result<(R, FxChange)> {
    let mut effect = open_effect(project, doc)?;
    let result = change(Arc::make_mut(&mut effect))?;
    Ok((result, FxChange::Effect(doc, effect)))
}
