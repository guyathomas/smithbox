use sb_contract::{Action, Changes, Description, DocId, Project, Result};
use sb_params::DetachedRow;

use crate::edit_core::Clipboard;

/// Changes copied rows, which belong to no document. When others were copied since, there is nothing to undo or redo.
pub(super) struct EditCopies {
    pub param: DocId,
    pub rows: Vec<EditedCopy>,
}

pub(super) struct EditedCopy {
    pub index: usize,
    /// How it is on the clipboard.
    pub now: DetachedRow,
    /// How it becomes with the next undo or redo.
    pub next: DetachedRow,
}

impl EditCopies {
    fn swap(&mut self, project: &mut Project) -> Changes {
        let Ok(clipboard) = project.parts.get_mut::<Clipboard>() else { return Changes::default() };
        let is_there = |copy: &EditedCopy| clipboard.rows.get(copy.index) == Some(&copy.now);
        if clipboard.param == Some(self.param) && self.rows.iter().all(is_there) {
            for copy in &mut self.rows {
                std::mem::swap(&mut copy.now, &mut copy.next);
                clipboard.rows[copy.index] = copy.now.clone();
            }
        }
        Changes::default()
    }
}

impl Action for EditCopies {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        Ok(self.swap(project))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        Ok(self.swap(project))
    }

    /// It is always a part of a script, which has a name.
    fn describe(&self) -> Description {
        Description::default()
    }
}
