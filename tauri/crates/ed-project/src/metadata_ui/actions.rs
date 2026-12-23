use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};

use super::model::{text, Entry, EntryList, Item, Metadata, EDITOR};

fn gone() -> AppError {
    AppError::conflict("The entry isn't there any more")
}

/// The name of a step. `key` is one of our texts, and the name of the list is behind it, because a history has the steps of
/// all lists of its page.
fn step(project: &Project, key: &str, list: &EntryList) -> Description {
    Description::new(format!("{}: {}", text(project, key), list.name(project)))
}

fn reveal(list: &EntryList, objects: Vec<u32>) -> Option<Reveal> {
    let objects = if objects.is_empty() { vec![list.doc.0] } else { objects };
    Some(Reveal { editor: EDITOR, view: list.page().view(), objects })
}

/// Changes one entry (`ChangeAliasField.cs`, `ChangeAliasTag.cs`, `ChangeEnumOptionField.cs`).
pub struct SetEntry {
    doc: DocId,
    id: u32,
    /// The other one of the old and the new.
    entry: Arc<Entry>,
    description: Description,
}

impl SetEntry {
    /// `None` when it is so already.
    pub fn new(project: &Project, list: &EntryList, id: u32, entry: Entry) -> Result<Option<Self>> {
        let old = list.items.iter().find(|item| item.id == id).ok_or_else(gone)?;
        let action = || Self {
            doc: list.doc,
            id,
            entry: Arc::new(entry.clone()),
            description: step(project, "META_Step_Edit", list),
        };
        Ok((*old.entry != entry).then(action))
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let Self { doc, id, entry, .. } = self;
        Metadata::change(project, *doc, |items| {
            let item = items.iter_mut().find(|item| item.id == *id).ok_or_else(gone)?;
            mem::swap(&mut item.entry, entry);
            Ok(())
        })?;
        let reveal = reveal(Metadata::of(project)?.list(*doc)?, vec![*id]);
        Ok(Changes { docs: vec![*doc], ids: ChangedIds::These(vec![*id]), reveal })
    }
}

impl Action for SetEntry {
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

/// Puts entries into a list or takes them out (`ChangeAliasList.cs`, `ChangeEnumList.cs`): add, duplicate and delete.
pub struct Splice {
    doc: DocId,
    /// With the index that each has while they are all in the list, ascending.
    entries: Vec<(usize, Item)>,
    adds: bool,
    description: Description,
}

impl Splice {
    pub fn add(project: &Project, list: &EntryList, entry: Entry, at_top: bool) -> Self {
        let at = if at_top { 0 } else { list.items.len() };
        let item = Item { id: project.new_id(), entry: Arc::new(entry) };
        let description = step(project, "META_Step_Add", list);
        Self { doc: list.doc, entries: vec![(at, item)], adds: true, description }
    }

    /// Each copy goes behind its original.
    pub fn duplicate(project: &Project, list: &EntryList, ids: &[u32], language: &str) -> Self {
        let ids: HashSet<_> = ids.iter().collect();
        let originals = list.items.iter().enumerate().filter(|(_, item)| ids.contains(&item.id));
        let copies = originals.enumerate().map(|(copies, (at, item))| {
            let copy = Item { id: project.new_id(), entry: Arc::new(item.entry.copy(language)) };
            (at + copies + 1, copy)
        });
        let description = step(project, "META_Step_Duplicate", list);
        Self { doc: list.doc, entries: copies.collect(), adds: true, description }
    }

    pub fn delete(project: &Project, list: &EntryList, ids: &[u32]) -> Self {
        let ids: HashSet<_> = ids.iter().collect();
        let entries = list.items.iter().enumerate().filter(|(_, item)| ids.contains(&item.id));
        let entries = entries.map(|(at, item)| (at, item.clone())).collect();
        Self { doc: list.doc, entries, adds: false, description: step(project, "META_Step_Delete", list) }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn insert(&self, project: &mut Project) -> Result<Changes> {
        Metadata::change(project, self.doc, |items| {
            let len = items.len() + self.entries.len();
            if self.entries.last().is_some_and(|(at, _)| *at >= len) {
                return Err(gone());
            }
            let mut old = mem::take(items).into_iter();
            for (at, item) in &self.entries {
                items.extend(old.by_ref().take(at - items.len()));
                items.push(item.clone());
            }
            items.extend(old);
            Ok(())
        })?;
        self.changes(project, self.ids())
    }

    /// The entry behind the last of them is selected, or else the one before it.
    fn remove(&self, project: &mut Project) -> Result<Changes> {
        let next = Metadata::change(project, self.doc, |items| {
            if self.entries.iter().any(|(at, item)| items.get(*at).is_none_or(|there| there.id != item.id)) {
                return Err(gone());
            }
            let ids: HashSet<_> = self.entries.iter().map(|(_, item)| item.id).collect();
            items.retain(|item| !ids.contains(&item.id));
            let next = self.entries.last().map_or(0, |(at, _)| at + 1 - self.entries.len());
            Ok(items.get(next).or(items.last()).map(|item| item.id))
        })?;
        self.changes(project, next.into_iter().collect())
    }

    fn ids(&self) -> Vec<u32> {
        self.entries.iter().map(|(_, item)| item.id).collect()
    }

    fn changes(&self, project: &Project, objects: Vec<u32>) -> Result<Changes> {
        let reveal = reveal(Metadata::of(project)?.list(self.doc)?, objects);
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(self.ids()), reveal })
    }
}

impl Action for Splice {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        match self.adds {
            true => self.insert(project),
            false => self.remove(project),
        }
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        match self.adds {
            true => self.remove(project),
            false => self.insert(project),
        }
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Puts the entries of a list in another order: a drag, or Sort, which C# can't undo.
pub struct Reorder {
    doc: DocId,
    /// The other one of the old and the new.
    order: Vec<u32>,
    /// What was dragged. Empty for Sort.
    moved: Vec<u32>,
    description: Description,
}

impl Reorder {
    /// Moves entries, which keep their order, before or behind another one. `None` when they are there already.
    pub fn moved(project: &Project, list: &EntryList, ids: &[u32], target: u32, after: bool) -> Result<Option<Self>> {
        let at = list.items.iter().position(|item| item.id == target).ok_or_else(gone)?;
        let moved: HashSet<_> = ids.iter().copied().collect();
        let (before, behind) = list.items.split_at(at + usize::from(after));
        let of = |items: &[Item], is_moved| {
            let ids = items.iter().map(|item| item.id);
            ids.filter(|id| moved.contains(id) == is_moved).collect::<Vec<_>>()
        };
        let block = of(&list.items, true);
        let order = [of(before, false), block.clone(), of(behind, false)].concat();
        Ok(Self::to(list, order, block, step(project, "META_Step_Move", list)))
    }

    /// `None` when they are sorted.
    pub fn sorted(project: &Project, list: &EntryList) -> Option<Self> {
        let mut items = list.items.clone();
        super::sort(&mut items, |item| &item.entry);
        let order = items.into_iter().map(|item| item.id).collect();
        Self::to(list, order, Vec::new(), step(project, "META_Step_Sort", list))
    }

    fn to(list: &EntryList, order: Vec<u32>, moved: Vec<u32>, description: Description) -> Option<Self> {
        let is_same = list.items.iter().map(|item| item.id).eq(order.iter().copied());
        (!is_same).then_some(Self { doc: list.doc, order, moved, description })
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let order = &mut self.order;
        Metadata::change(project, self.doc, |items| {
            let old: Vec<_> = items.iter().map(|item| item.id).collect();
            let by_id: HashMap<_, _> = items.iter().map(|item| (item.id, item)).collect();
            let new: Option<Vec<_>> = order.iter().map(|id| by_id.get(id).map(|item| (*item).clone())).collect();
            *items = new.filter(|new| new.len() == old.len()).ok_or_else(gone)?;
            *order = old;
            Ok(())
        })?;
        let reveal = reveal(Metadata::of(project)?.list(self.doc)?, self.moved.clone());
        let ids = if self.moved.is_empty() { ChangedIds::All } else { ChangedIds::These(self.moved.clone()) };
        Ok(Changes { docs: vec![self.doc], ids, reveal })
    }
}

impl Action for Reorder {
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
