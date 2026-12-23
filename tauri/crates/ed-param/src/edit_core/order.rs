use std::collections::HashSet;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};

use super::text;
use crate::bank::{ParamBanks, ParamDoc};

/// Puts the rows of a param in another order (`ReorderRowAction.cs`).
pub struct ReorderRows {
    doc: DocId,
    /// Only the rows between the first and the last that move, from this index on.
    start: usize,
    rows: Vec<u32>,
    description: Description,
}

impl ReorderRows {
    /// Moves rows, which keep their order, before the row that has this index now. `None` when they are there already.
    pub fn moved(project: &Project, doc: &ParamDoc, rows: &[u32], before: usize) -> Option<Self> {
        let moved: HashSet<_> = rows.iter().copied().collect();
        let (head, tail) = doc.rows().split_at(before.min(doc.rows().len()));
        let stay = |row: &&u32| !moved.contains(row);
        let block = doc.rows().iter().filter(|row| moved.contains(row));
        let order = head.iter().filter(stay).chain(block).chain(tail.iter().filter(stay)).copied().collect();
        Self::to(project, doc, order)
    }

    /// By ID. Those with the same one stay in their order.
    pub fn sorted(project: &Project, doc: &ParamDoc) -> Option<Self> {
        let mut rows: Vec<_> = doc.param().rows().iter().map(|row| row.id).zip(doc.rows().iter().copied()).collect();
        rows.sort_by_key(|(id, _)| *id);
        Self::to(project, doc, rows.into_iter().map(|(_, row)| row).collect())
    }

    /// All rows of the param in the order they shall have. `None` when they have it.
    pub fn to(project: &Project, doc: &ParamDoc, mut order: Vec<u32>) -> Option<Self> {
        let differs = |(old, new): (&u32, &u32)| old != new;
        let start = doc.rows().iter().zip(&order).position(differs)?;
        let same = doc.rows().iter().rev().zip(order.iter().rev()).position(differs)?;
        order.truncate(order.len() - same);
        order.drain(..start);
        let description = Description::new(text(project, "PARAM_Action_Name_Reorder_Rows"));
        Some(Self { doc: doc.id, start, rows: order, description })
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        let mut order = doc.doc().rows().to_vec();
        let end = self.start + self.rows.len();
        let part =
            order.get_mut(self.start..end).ok_or_else(|| AppError::conflict("The rows aren't there any more"))?;
        part.copy_from_slice(&self.rows);
        // Fails when that isn't the same rows
        let old = doc.reorder(&order)?;
        let moved = self.rows.clone();
        self.rows = old[self.start..end].to_vec();
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(moved), reveal: None })
    }
}

impl Action for ReorderRows {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
