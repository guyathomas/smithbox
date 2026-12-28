use std::mem;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, Project, Result};
use sb_edit::Edit;

use super::files::{Companion, CompanionFiles};
use crate::session::{history, MapSession};

/// One undoable edit of files of a map (`MfrEditAction`, `WallPaintAction`, `EdgeEditAction`, `NavigationNvmEditAction`,
/// `NavigationNgpEditAction`). A tool that also changes something else makes a group of steps.
pub struct CompanionStep {
    changes: Vec<(DocId, Companion)>,
    view: u32,
    description: Description,
}

/// Puts other contents in the place of files of a map, by their documents. `None` when that changes nothing.
pub fn replace_companions(
    project: &Project,
    map: DocId,
    contents: Vec<(DocId, Companion)>,
    description: Description,
) -> Result<Option<CompanionStep>> {
    let view = project.parts.get::<MapSession>()?.map(map)?.view();
    let store = project.parts.get::<CompanionFiles>()?;
    let mut changes = Vec::with_capacity(contents.len());
    for (doc, content) in contents {
        let file = store.files.get(&doc).filter(|file| file.map == map);
        let file = file.ok_or_else(|| AppError::not_found("The map has no such file"))?;
        if !file.content.is_like(&content) {
            return Err(AppError::invalid(format!("{} can't hold that", file.path)));
        }
        if file.content != content {
            changes.push((doc, content));
        }
    }
    Ok((!changes.is_empty()).then_some(CompanionStep { changes, view, description }))
}

impl CompanionStep {
    pub fn history(&self) -> HistoryId {
        history(self.view)
    }

    /// Does it as a step of its [`history`](Self::history), or as a part of the group that runs.
    pub fn run(self, project: &mut Project) -> Result<Changes> {
        project.execute(self.history(), Box::new(self))
    }

    /// Swaps what the files have with what the step keeps.
    fn swap(&mut self, project: &mut Project, is_undo: bool) -> Result<Changes> {
        let store = project.parts.get_mut::<CompanionFiles>()?;
        if self.changes.iter().any(|(doc, _)| !store.files.contains_key(doc)) {
            return Err(AppError::not_found("The map isn't open any more"));
        }
        // Two changes of one file are undone the other way round
        if is_undo {
            self.changes.reverse();
        }
        let mut docs = Vec::new();
        for (doc, content) in &mut self.changes {
            let same = store.same_file(*doc);
            if let Some(file) = store.files.get_mut(doc) {
                mem::swap(&mut file.content, content);
                let now = file.content.clone();
                for other in &same {
                    if let Some(file) = store.files.get_mut(other) {
                        file.content = now.clone();
                    }
                }
            }
            for doc in [*doc].into_iter().chain(same) {
                if !docs.contains(&doc) {
                    docs.push(doc);
                }
            }
        }
        if is_undo {
            self.changes.reverse();
        }
        Ok(Changes { docs, ids: ChangedIds::All, reveal: None })
    }
}

impl Action for CompanionStep {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
