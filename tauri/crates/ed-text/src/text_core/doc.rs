use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use sb_contract::{AppError, DocId, Result};
use sb_edit::IdBlocks;
use sb_scripts::fmg::{Entry, Fmg};

use super::names::Naming;
use super::no_entry;

/// An FMG of a [`TextBank`](super::TextBank), with an id for each entry. Cheap to clone: a copy is what a save or a
/// comparison works with outside of any lock.
#[derive(Debug, Clone)]
pub struct FmgDoc {
    /// Those of the project are open documents (`sb_edit`). Those of the game and of other projects never are.
    pub id: DocId,
    /// Its ID in the container, -1 for a file of its own.
    pub fmg_id: i32,
    /// `WeaponName.fmg`; for a file of its own that without the extension.
    pub name: String,
    pub naming: Naming,
    fmg: Arc<Fmg>,
    /// The id of each entry, in their order.
    entries: Arc<Vec<u32>>,
    changes: u64,
    /// The entries sorted by id, with their index.
    by_uid: OnceLock<Arc<Vec<(u32, u32)>>>,
    /// The indices of the entries, sorted by the ID they have in the game. Of equal ones the first entry is first.
    by_id: OnceLock<Arc<Vec<(i32, u32)>>>,
}

/// An entry with its place in the list.
pub(super) type Placed = (usize, u32, Entry);

impl FmgDoc {
    pub(super) fn new(fmg_id: i32, name: String, naming: Naming, fmg: Arc<Fmg>) -> Self {
        Self {
            id: DocId(0),
            fmg_id,
            name,
            naming,
            fmg,
            entries: Arc::default(),
            changes: 0,
            by_uid: OnceLock::new(),
            by_id: OnceLock::new(),
        }
    }

    pub(super) fn set_ids(&mut self, id: DocId, entries: std::ops::Range<u32>) {
        self.id = id;
        self.entries = Arc::new(entries.collect());
    }

    /// What paramdefs and other metadata call it: `Title_Goods_DLC1`, and in Dark Souls II the name of the file. Empty when the
    /// program doesn't know it.
    pub fn internal_name(&self) -> &str {
        match self.naming {
            Naming::File => &self.name,
            naming => naming.internal(),
        }
    }

    /// In the order of the list. The file has them sorted by their ID, whatever that order is.
    pub fn entries(&self) -> &[Entry] {
        &self.fmg.entries
    }

    pub(super) fn fmg(&self) -> &Arc<Fmg> {
        &self.fmg
    }

    /// The ids of the entries, in their order.
    pub fn uids(&self) -> &[u32] {
        &self.entries
    }

    /// Where an entry is now. `None` when it was deleted, or is one of another FMG.
    pub fn index(&self, entry: u32) -> Option<usize> {
        let sorted = self.by_uid.get_or_init(|| {
            let mut sorted: Vec<_> = self.entries.iter().zip(0..).map(|(uid, index)| (*uid, index)).collect();
            sorted.sort_unstable();
            Arc::new(sorted)
        });
        sorted.binary_search_by_key(&entry, |(uid, _)| *uid).ok().map(|i| sorted[i].1 as usize)
    }

    /// [`index`](Self::index) while the entries change, when an index would be for one question only.
    fn index_once(&self, entry: u32) -> Result<usize> {
        let index = match self.by_uid.get() {
            Some(_) => self.index(entry),
            None => self.entries.iter().position(|uid| *uid == entry),
        };
        index.ok_or_else(no_entry)
    }

    /// The indices of the entries with an ID, which can be several, in their order.
    pub fn with_id(&self, id: i32) -> impl DoubleEndedIterator<Item = usize> + ExactSizeIterator + '_ {
        let sorted = self.by_id.get_or_init(|| {
            let mut sorted: Vec<_> = self.fmg.entries.iter().zip(0..).map(|(entry, index)| (entry.id, index)).collect();
            // Most are sorted already, which this sees at once
            sorted.sort_unstable();
            Arc::new(sorted)
        });
        let start = sorted.partition_point(|(other, _)| *other < id);
        let count = sorted[start..].iter().take_while(|(other, _)| *other == id).count();
        sorted[start..start + count].iter().map(|(_, index)| *index as usize)
    }

    /// The first entry with an ID, which is the one that the games and all lookups take.
    pub fn first_with_id(&self, id: i32) -> Option<usize> {
        self.with_id(id).next()
    }

    pub fn has_id(&self, id: i32) -> bool {
        self.first_with_id(id).is_some()
    }

    /// Goes up with every change.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    fn changed(&mut self, order: bool) {
        self.changes += 1;
        if order {
            self.by_uid = OnceLock::new();
            self.by_id = OnceLock::new();
        }
    }
}

/// Changes an FMG. For actions only: nothing here is undoable by itself, and the unsaved mark is that of the action. A call
/// that fails has changed nothing.
pub struct DocEdit<'a> {
    pub(super) doc: &'a mut FmgDoc,
    pub(super) blocks: &'a mut IdBlocks<DocId>,
}

impl DocEdit<'_> {
    pub fn doc(&self) -> &FmgDoc {
        self.doc
    }

    fn parts(&mut self) -> (&mut Vec<Entry>, &mut Vec<u32>) {
        (&mut Arc::make_mut(&mut self.doc.fmg).entries, Arc::make_mut(&mut self.doc.entries))
    }

    /// Sets a text and gives the old one.
    pub fn set_text(&mut self, entry: u32, text: Option<String>) -> Result<Option<String>> {
        let index = self.doc.index_once(entry)?;
        let old = std::mem::replace(&mut self.parts().0[index].text, text);
        self.doc.changed(false);
        Ok(old)
    }

    /// Sets the ID of an entry, which moves it before the first one with a greater ID. The answer is the old ID and place,
    /// for [`move_back`](Self::move_back).
    pub fn set_id(&mut self, entry: u32, id: i32) -> Result<(i32, usize)> {
        let index = self.doc.index_once(entry)?;
        let (entries, uids) = self.parts();
        let (mut moved, uid) = (entries.remove(index), uids.remove(index));
        let old = std::mem::replace(&mut moved.id, id);
        let place = place_for(entries, id);
        entries.insert(place, moved);
        uids.insert(place, uid);
        self.doc.changed(true);
        Ok((old, index))
    }

    /// Undoes [`set_id`](Self::set_id).
    pub fn move_back(&mut self, entry: u32, id: i32, place: usize) -> Result<()> {
        let index = self.doc.index_once(entry)?;
        let (entries, uids) = self.parts();
        let (mut moved, uid) = (entries.remove(index), uids.remove(index));
        moved.id = id;
        // Another view can have removed some since
        let place = place.min(entries.len());
        entries.insert(place, moved);
        uids.insert(place, uid);
        self.doc.changed(true);
        Ok(())
    }

    /// Puts entries in, one after another, each before the first one with a greater ID. The ids are new ones of the project,
    /// or those that the entries had before they were removed.
    pub fn insert(&mut self, new: Vec<(u32, Entry)>) -> Result<()> {
        self.check_new(new.iter().map(|(uid, _)| *uid))?;
        let own: Vec<_> = new.iter().map(|(uid, _)| *uid).collect();
        let (entries, uids) = self.parts();
        if new.len() > 1 && entries.is_sorted_by_key(|entry| entry.id) {
            merge(entries, uids, new);
        } else {
            for (uid, entry) in new {
                let place = place_for(entries, entry.id);
                entries.insert(place, entry);
                uids.insert(place, uid);
            }
        }
        self.own(own);
        self.doc.changed(true);
        Ok(())
    }

    /// Puts back what [`remove`](Self::remove) gave, at the same places.
    pub(super) fn restore(&mut self, removed: Vec<Placed>) -> Result<()> {
        self.check_new(removed.iter().map(|(_, uid, _)| *uid))?;
        let own = removed.iter().map(|(_, uid, _)| *uid).collect();
        let (entries, uids) = self.parts();
        let count = entries.len() + removed.len();
        let mut kept = std::mem::replace(entries, Vec::with_capacity(count)).into_iter();
        let mut kept_uids = std::mem::replace(uids, Vec::with_capacity(count)).into_iter();
        for (index, uid, entry) in removed {
            // Fewer than there were when another view has removed some since
            let before = index.saturating_sub(entries.len());
            entries.extend(kept.by_ref().take(before));
            uids.extend(kept_uids.by_ref().take(before));
            entries.push(entry);
            uids.push(uid);
        }
        entries.extend(kept);
        uids.extend(kept_uids);
        self.own(own);
        self.doc.changed(true);
        Ok(())
    }

    /// Takes entries out and gives them with the places they had, the first one first. Their ids stay theirs.
    pub(super) fn remove(&mut self, entries: &[u32]) -> Result<Vec<Placed>> {
        let wanted: HashSet<_> = entries.iter().copied().collect();
        if let [entry] = entries {
            let index = self.doc.index_once(*entry)?;
            let (entries, uids) = self.parts();
            let removed = vec![(index, uids.remove(index), entries.remove(index))];
            self.doc.changed(true);
            return Ok(removed);
        }
        if self.doc.entries.iter().filter(|uid| wanted.contains(uid)).count() < wanted.len() {
            return Err(no_entry());
        }
        let (entries, uids) = self.parts();
        let mut removed = Vec::with_capacity(wanted.len());
        let mut kept = Vec::with_capacity(entries.len() - wanted.len());
        for (index, entry) in std::mem::take(entries).into_iter().enumerate() {
            match wanted.contains(&uids[index]) {
                true => removed.push((index, uids[index], entry)),
                false => kept.push(entry),
            }
        }
        *entries = kept;
        uids.retain(|uid| !wanted.contains(uid));
        self.doc.changed(true);
        Ok(removed)
    }

    /// Sorts the entries by ID; those with the same one keep their order. The answer is the old order, for
    /// [`reorder`](Self::reorder).
    pub fn sort(&mut self) -> Vec<u32> {
        let old = self.doc.entries.to_vec();
        let mut order: Vec<_> = (0..old.len()).collect();
        order.sort_by_key(|index| self.doc.fmg.entries[*index].id);
        self.set_order(&order);
        old
    }

    /// Puts the entries in this order. Those that aren't in it go to the end.
    pub fn reorder(&mut self, order: &[u32]) {
        let mut order: Vec<_> = order.iter().filter_map(|uid| self.doc.index(*uid)).collect();
        let mut seen: HashSet<_> = HashSet::with_capacity(self.doc.entries.len());
        order.retain(|index| seen.insert(*index));
        order.extend((0..self.doc.entries.len()).filter(|index| !seen.contains(index)));
        self.set_order(&order);
    }

    fn set_order(&mut self, order: &[usize]) {
        let (entries, uids) = self.parts();
        let mut old: Vec<_> = std::mem::take(entries).into_iter().map(Some).collect();
        entries.extend(order.iter().filter_map(|index| old[*index].take()));
        *uids = order.iter().map(|index| uids[*index]).collect();
        self.doc.changed(true);
    }

    fn check_new(&self, uids: impl Iterator<Item = u32>) -> Result<()> {
        let mut seen = HashSet::new();
        let there: HashSet<_> = self.doc.entries.iter().collect();
        for uid in uids {
            let is_others = self.blocks.get(uid).is_some_and(|doc| *doc != self.doc.id);
            if is_others || there.contains(&uid) || !seen.insert(uid) {
                return Err(AppError::internal("An entry that is added has the id of another"));
            }
        }
        Ok(())
    }

    fn own(&mut self, uids: Vec<u32>) {
        for uid in uids {
            if self.blocks.get(uid).is_none() {
                self.blocks.insert(uid..uid + 1, self.doc.id);
            }
        }
    }
}

/// `FmgEntryUtils.InsertSorted`: before the first entry with a greater ID, else at the end.
fn place_for(entries: &[Entry], id: i32) -> usize {
    entries.iter().position(|entry| entry.id > id).unwrap_or(entries.len())
}

/// The same as inserting them one by one, into a sorted list.
fn merge(entries: &mut Vec<Entry>, uids: &mut Vec<u32>, mut new: Vec<(u32, Entry)>) {
    new.sort_by_key(|(_, entry)| entry.id);
    let count = entries.len() + new.len();
    let old = std::mem::replace(entries, Vec::with_capacity(count));
    let old_uids = std::mem::replace(uids, Vec::with_capacity(count));
    let mut new = new.into_iter().peekable();
    for (entry, uid) in old.into_iter().zip(old_uids) {
        while let Some((new_uid, new_entry)) = new.next_if(|(_, new)| new.id < entry.id) {
            entries.push(new_entry);
            uids.push(new_uid);
        }
        entries.push(entry);
        uids.push(uid);
    }
    for (new_uid, new_entry) in new {
        entries.push(new_entry);
        uids.push(new_uid);
    }
}

#[cfg(test)]
mod tests {
    use sb_scripts::fmg::FmgVersion;

    use super::*;

    fn doc(ids: &[i32]) -> FmgDoc {
        let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
        fmg.entries = ids.iter().map(|id| Entry { id: *id, text: None }).collect();
        let mut doc = FmgDoc::new(10, String::new(), Naming::None, Arc::new(fmg));
        doc.set_ids(DocId(1), 100..100 + ids.len() as u32);
        doc
    }

    fn state(doc: &FmgDoc) -> Vec<(i32, u32)> {
        doc.entries().iter().map(|entry| entry.id).zip(doc.uids().iter().copied()).collect()
    }

    /// Whatever the list is like, many at once end up where they would one by one, and an undo brings back the order.
    #[test]
    fn many_at_once_are_as_one_by_one() {
        let lists: [&[i32]; 5] = [&[], &[5], &[1, 2, 2, 2, 5, 9], &[9, 1, 5, 5, 2, 1], &[3, 3, 3]];
        for list in lists {
            for new in [&[2, 2, 0, 9, 5, 100, -4][..], &[3], &[i32::MAX, i32::MIN, i32::MAX]] {
                let new: Vec<_> = new.iter().zip(500..).map(|(id, uid)| (uid, Entry { id: *id, text: None })).collect();
                let (mut one, mut all) = (doc(list), doc(list));
                let (mut blocks, mut others) = (IdBlocks::default(), IdBlocks::default());
                for entry in new.clone() {
                    DocEdit { doc: &mut one, blocks: &mut blocks }.insert(vec![entry]).unwrap();
                }
                let mut edit = DocEdit { doc: &mut all, blocks: &mut others };
                edit.insert(new.clone()).unwrap();
                assert_eq!(state(edit.doc()), state(&one), "{list:?}");
                assert!(edit.insert(new.clone()).is_err());

                let before = state(edit.doc());
                let some: Vec<_> = edit.doc().uids().iter().copied().step_by(2).collect();
                let removed = edit.remove(&some).unwrap();
                assert_eq!(removed.len(), some.len());
                assert_eq!(edit.doc().uids().len(), before.len() - some.len());
                assert!(edit.remove(&some).is_err());
                edit.restore(removed).unwrap();
                assert_eq!(state(edit.doc()), before);

                let old = edit.sort();
                assert!(edit.doc().entries().is_sorted_by_key(|entry| entry.id));
                edit.reorder(&old);
                assert_eq!(state(edit.doc()), before);
            }
        }
    }

    #[test]
    fn an_undo_after_another_view_removed_entries_keeps_all_that_are_there() {
        let mut doc = doc(&[1, 2, 3, 4]);
        let mut blocks = IdBlocks::default();
        let mut edit = DocEdit { doc: &mut doc, blocks: &mut blocks };
        let last = edit.remove(&[103]).unwrap();
        let (old, place) = edit.set_id(102, 0).unwrap();
        edit.remove(&[100, 101]).unwrap();
        edit.move_back(102, old, place).unwrap();
        edit.restore(last).unwrap();
        assert_eq!(state(edit.doc()), [(3, 102), (4, 103)]);
        assert_eq!(edit.doc().with_id(3).collect::<Vec<_>>(), [0]);
        assert_eq!(edit.doc().index(103), Some(1));
        edit.reorder(&[103, 100, 103]);
        assert_eq!(state(edit.doc()), [(4, 103), (3, 102)]);
    }
}
