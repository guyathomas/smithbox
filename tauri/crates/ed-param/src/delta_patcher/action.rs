use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_params::DetachedRow;

use super::import::ParamChange;
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::ParamViews;

/// Applies a patch to all its params in one step (`ParamDeltaImportAction.cs`).
pub struct ImportPatch {
    params: Vec<ParamPart>,
    description: Description,
}

struct ParamPart {
    doc: DocId,
    /// What to put in: the new values, or the old ones while it is applied.
    changed: Vec<(u32, Vec<u8>, Option<String>)>,
    removed: Vec<u32>,
    added: Vec<u32>,
    /// The rows that aren't in the param: the new ones, or the removed ones while it is applied.
    outside: Vec<(usize, u32, DetachedRow)>,
    /// How many rows the param has before.
    count: usize,
}

impl ParamPart {
    /// Whether the rows are those it was made for, so that nothing after this can fail.
    fn check(&self, doc: &ParamDoc, count: usize, present: &[u32]) -> Result<()> {
        let rows = self.changed.iter().map(|(row, ..)| row).chain(present);
        match doc.rows().len() == count && rows.into_iter().all(|row| doc.index(*row).is_some()) {
            true => Ok(()),
            false => {
                Err(AppError::conflict("The rows aren't those the patch was compared with").with_details(&doc.name))
            }
        }
    }
}

impl ImportPatch {
    /// `None` when nothing changes. The params have to be as they were for [`import_param`](super::import_param).
    pub fn new(project: &Project, changes: Vec<ParamChange>, description: Description) -> Result<Option<Self>> {
        let banks = project.parts.get::<ParamBanks>()?;
        let mut params = Vec::new();
        for change in changes.into_iter().filter(|change| !change.is_empty()) {
            let doc = banks.doc(change.doc).ok_or_else(|| AppError::not_found("The param isn't open any more"))?;
            let ids = project.ids(u32::try_from(change.added.len()).unwrap_or(u32::MAX));
            params.push(ParamPart {
                doc: change.doc,
                changed: change.changed,
                removed: change.removed,
                added: ids.clone().collect(),
                outside: ids.zip(change.added).map(|(uid, (index, row))| (index, uid, row)).collect(),
                count: doc.rows().len(),
            });
        }
        Ok((!params.is_empty()).then_some(Self { params, description }))
    }

    /// Swaps what is in the params with what isn't.
    fn swap(&mut self, project: &mut Project, is_undo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<ParamBanks>()?;
        for part in &self.params {
            let (count, present) = match is_undo {
                false => (part.count, &part.removed),
                true => (part.count + part.added.len() - part.removed.len(), &part.added),
            };
            part.check(banks.edit(part.doc)?.doc(), count, present)?;
        }
        for part in &mut self.params {
            let mut doc = banks.edit(part.doc)?;
            let gone = if is_undo { &part.added } else { &part.removed };
            let removed = doc.remove(gone)?;
            doc.insert(std::mem::replace(&mut part.outside, removed))?;
            for (row, data, name) in &mut part.changed {
                *data = doc.set_data(*row, data)?;
                *name = doc.set_name(*row, name.take())?;
            }
        }
        for part in &self.params {
            ParamViews::deselect(project, if is_undo { &part.added } else { &part.removed });
        }
        Ok(Changes { docs: self.params.iter().map(|part| part.doc).collect(), ids: ChangedIds::All, reveal: None })
    }
}

impl Action for ImportPatch {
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
