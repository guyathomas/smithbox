use std::collections::HashSet;

use sb_contract::{Action, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_params::DetachedRow;

use super::text;
use super::views::ParamViews;
use crate::bank::{ParamBanks, ParamDoc};

/// Takes rows out of a param (`DeleteParamsAction.cs`). An undo brings them back with the same ids.
pub struct DeleteRows {
    doc: DocId,
    rows: Vec<u32>,
    view: Option<u32>,
    active: Option<u32>,
    removed: Vec<(usize, u32, DetachedRow)>,
    description: Description,
}

impl DeleteRows {
    /// In `view`, if it shows the param, the row that takes their place is selected; after an undo they are.
    pub fn new(project: &Project, doc: DocId, rows: Vec<u32>, view: Option<u32>) -> Self {
        let mut seen = HashSet::new();
        let rows = rows.into_iter().filter(|row| seen.insert(*row)).collect();
        let description = Description::new(text(project, "PARAM_Action_Name_Delete_Rows"));
        Self { doc, rows, view, active: None, removed: Vec::new(), description }
    }
}

/// The row behind the last of these, or else the one before the first.
fn next_row(doc: &ParamDoc, removed: &[(usize, u32, DetachedRow)]) -> Option<u32> {
    // The param has them no more
    let last = removed.last()?.0 + 1 - removed.len();
    let first = removed.first()?.0;
    doc.rows().get(last).or_else(|| doc.rows().get(first.checked_sub(1)?)).copied()
}

impl Action for DeleteRows {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let shown = ParamViews::showing(project, self.view, self.doc).map(|(view, shown)| (view, shown.active_row()));
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        self.removed = doc.remove(&self.rows)?;
        let next = next_row(doc.doc(), &self.removed);
        ParamViews::deselect(project, &self.removed);
        self.active = shown.and_then(|(_, active)| active);
        let reveal = shown.zip(next).map(|((view, _), next)| Reveal { editor: "param", view, objects: vec![next] });
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(self.rows.clone()), reveal })
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        doc.insert(self.removed.clone())?;
        self.removed.clear();
        let reveal = ParamViews::showing(project, self.view, self.doc).map(|(view, _)| {
            let active = self.active.filter(|row| self.rows.contains(row));
            let others = self.rows.iter().copied().filter(|row| Some(*row) != active);
            Reveal { editor: "param", view, objects: active.into_iter().chain(others).collect() }
        });
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(self.rows.clone()), reveal })
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
