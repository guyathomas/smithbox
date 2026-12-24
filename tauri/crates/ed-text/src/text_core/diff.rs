//! How the texts differ from the game's (`TextDifferenceManager.cs`). Entries are compared by their ID. A missing text isn't
//! the same as an empty one.
//!
//! Of several entries with the same ID the first is compared with the first of the game, and so on. In C# all are compared with
//! the last one, so that files nobody has changed show changes. When there are more or fewer of them than in the game, the
//! FMG is modified, whatever their texts.
//!
//! Everything here is of the current state. What was compared is kept until one of the two FMGs changes, so an edit costs one
//! comparison of one FMG.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{DocId, Project, Result, TaskContext, VanillaStatus};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;

use super::{Container, FmgDoc, TextBanks};

/// The entries of an FMG that aren't as in the game's.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FmgDiff {
    /// Those with an ID that the game's doesn't have.
    pub added: HashSet<u32>,
    /// Those with another text.
    pub modified: HashSet<u32>,
    /// Entries of the game's FMG with an ID that this one doesn't have, in the order they have there. Of several with the
    /// same one the first.
    pub deleted: Vec<u32>,
    /// Whether there are more or fewer entries than in the game's with an ID that both have.
    pub is_recounted: bool,
}

impl FmgDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.modified.is_empty() && self.deleted.is_empty() && !self.is_recounted
    }

    fn of(doc: &FmgDoc, vanilla: &FmgDoc) -> Self {
        let mut diff = Self::default();
        if Arc::ptr_eq(doc.fmg(), vanilla.fmg()) {
            return diff;
        }
        for (at, (entry, uid)) in doc.entries().iter().zip(doc.uids()).enumerate() {
            match counterpart(doc, at, vanilla) {
                Some(index) if vanilla.entries()[index].text == entry.text => {}
                Some(_) => drop(diff.modified.insert(*uid)),
                None => drop(diff.added.insert(*uid)),
            }
        }
        let theirs = vanilla.entries().iter().zip(vanilla.uids()).enumerate();
        let is_deleted = |index: usize, id: i32| !doc.has_id(id) && vanilla.first_with_id(id) == Some(index);
        diff.deleted
            .extend(theirs.filter(|(index, (entry, _))| is_deleted(*index, entry.id)).map(|(_, (_, uid))| *uid));
        diff.is_recounted = has_repeats_unlike(doc, vanilla) || has_repeats_unlike(vanilla, doc);
        diff
    }
}

/// Whether one FMG has several entries with an ID, of which the other has some, but not as many.
fn has_repeats_unlike(doc: &FmgDoc, other: &FmgDoc) -> bool {
    doc.repeats().any(|(id, count)| {
        let theirs = other.with_id(id).len();
        theirs > 0 && theirs != count
    })
}

/// The entry of the game that the one at `index` is compared with. When there are more with the ID than in the game, the last
/// one for those.
fn counterpart(doc: &FmgDoc, index: usize, vanilla: &FmgDoc) -> Option<usize> {
    let id = doc.entries()[index].id;
    let mut theirs = vanilla.with_id(id);
    if theirs.len() < 2 {
        return theirs.next();
    }
    let nth = doc.with_id(id).position(|other| other == index)?;
    theirs.nth(nth.min(theirs.len() - 1))
}

/// What was compared last, by the FMG, with the state of both.
#[derive(Debug, Default)]
pub(super) struct DiffCache(Mutex<HashMap<DocId, Compared>>);

#[derive(Debug)]
struct Compared {
    with: DocId,
    changes: (u64, u64),
    diff: Arc<FmgDiff>,
}

impl DiffCache {
    fn get(&self, doc: &FmgDoc, vanilla: &FmgDoc) -> Option<Arc<FmgDiff>> {
        let cache = self.0.lock();
        let known = cache.get(&doc.id)?;
        let is_current = known.with == vanilla.id && known.changes == (doc.changes(), vanilla.changes());
        is_current.then(|| known.diff.clone())
    }

    fn put(&self, doc: &FmgDoc, vanilla: &FmgDoc, diff: Arc<FmgDiff>) {
        let compared = Compared { with: vanilla.id, changes: (doc.changes(), vanilla.changes()), diff };
        self.0.lock().insert(doc.id, compared);
    }

    pub fn retain(&self, keep: impl Fn(&DocId) -> bool) {
        self.0.lock().retain(|doc, _| keep(doc));
    }
}

/// Whether the user wants to see what differs from the game (`TextEditor_Include_Vanilla_Cache`). The functions of
/// [`TextBanks`] answer in any case.
pub(crate) fn is_compared(project: &Project) -> bool {
    project.shared.get::<Settings>().text_editor.TextEditor_Include_Vanilla_Cache
}

impl TextBanks {
    /// The game's FMG that one of the project or another project is compared with.
    pub fn vanilla_doc(&self, doc: &FmgDoc) -> Option<&FmgDoc> {
        let container = self.container_of(doc.id)?;
        let twin = self.vanilla.twin(container, container.language)?;
        // Of several with the same ID, each has its own
        let same = |other: &&FmgDoc| other.fmg_id == doc.fmg_id;
        let nth = container.fmgs().iter().filter(same).position(|other| other.id == doc.id)?;
        twin.fmgs().iter().filter(same).nth(nth)
    }

    /// What differs in an FMG. `None` when the game has none like it.
    pub fn diff(&self, doc: DocId) -> Option<Arc<FmgDiff>> {
        let doc = self.doc(doc)?;
        let vanilla = self.vanilla_doc(doc)?;
        Some(self.diffs.get(doc, vanilla).unwrap_or_else(|| {
            let diff = Arc::new(FmgDiff::of(doc, vanilla));
            self.diffs.put(doc, vanilla, diff.clone());
            diff
        }))
    }

    /// `Added` when the game has no such FMG or container, `Modified` when an entry was added, removed or has another text, also
    /// one of several with the same ID.
    pub fn fmg_status(&self, doc: DocId) -> VanillaStatus {
        let Some(container) = self.container_of(doc) else { return VanillaStatus::None };
        let twin = self.vanilla.twin(container, container.language);
        match self.diff(doc) {
            Some(diff) if diff.is_empty() => VanillaStatus::Unchanged,
            Some(_) => VanillaStatus::Modified,
            // The game has the file, but nobody knows what is in it
            None if twin.is_some_and(|twin| !twin.is_read()) => VanillaStatus::NoVanilla,
            None => VanillaStatus::Added,
        }
    }

    /// `NoVanilla` when there is no FMG of the game to compare with.
    pub fn entry_status(&self, entry: u32) -> VanillaStatus {
        let Some((doc, index)) = self.find(entry) else { return VanillaStatus::None };
        let Some(vanilla) = self.vanilla_doc(doc) else { return VanillaStatus::NoVanilla };
        match counterpart(doc, index, vanilla) {
            Some(other) if vanilla.entries()[other].text == doc.entries()[index].text => VanillaStatus::Unchanged,
            Some(_) => VanillaStatus::Modified,
            None => VanillaStatus::Added,
        }
    }

    /// The game's entry that one is compared with. `None` for one that was added.
    pub fn vanilla_entry(&self, entry: u32) -> Option<(&FmgDoc, usize)> {
        let (doc, index) = self.find(entry)?;
        let vanilla = self.vanilla_doc(doc)?;
        Some((vanilla, counterpart(doc, index, vanilla)?))
    }

    /// How the FMGs of a container compare. `None` as long as it isn't read.
    fn read_status(&self, container: &Container) -> Option<VanillaStatus> {
        if !container.is_read() {
            return None;
        }
        let Some(twin) = self.vanilla.twin(container, container.language) else { return Some(VanillaStatus::Added) };
        if !twin.is_read() {
            return Some(VanillaStatus::NoVanilla);
        }
        let is_same = container.fmgs().len() == twin.fmgs().len()
            && container.fmgs().iter().all(|fmg| self.fmg_status(fmg.id) == VanillaStatus::Unchanged);
        Some(if is_same { VanillaStatus::Unchanged } else { VanillaStatus::Modified })
    }

    /// Compares the FMGs of a container of any bank, or of all of the project's, outside of any lock, so that the first list
    /// of them has the answers ready. Nothing needs it to be right.
    pub fn refresh_diffs(cx: &TaskContext, container: Option<u32>) -> Result<()> {
        let pairs: Vec<_> = cx.read(|project| {
            let banks = project.parts.get::<Self>()?;
            let docs: Vec<_> = match container {
                _ if !is_compared(project) => Vec::new(),
                None => banks.primary.docs().collect(),
                Some(id) => {
                    let place = banks.place_of(id).and_then(|(which, index)| banks.bank(which)?.containers.get(index));
                    place.iter().flat_map(|container| container.fmgs()).collect()
                }
            };
            let pair = |doc: &FmgDoc| Some((doc.clone(), banks.vanilla_doc(doc)?.clone()));
            Ok(docs.into_iter().filter_map(pair).collect())
        })?;
        for (doc, vanilla) in pairs {
            cx.check()?;
            let diff = Arc::new(FmgDiff::of(&doc, &vanilla));
            cx.read(|project| {
                project.parts.get::<Self>()?.diffs.put(&doc, &vanilla, diff);
                Ok(())
            })?;
        }
        Ok(())
    }
}

/// How a container compares with the game's: of one that is read the texts as they are now, otherwise the file. That answer
/// is `None` until the file was compared, which happens in the background. Always `None` when the user doesn't want to see it.
pub(super) fn container_status(project: &Project, container: &Container) -> Result<VanillaStatus> {
    if !is_compared(project) {
        return Ok(VanillaStatus::None);
    }
    match project.parts.get::<TextBanks>()?.read_status(container) {
        Some(status) => Ok(status),
        None => Ok(project.parts.get::<ProjectModel>()?.files.status(&container.file.path)),
    }
}
