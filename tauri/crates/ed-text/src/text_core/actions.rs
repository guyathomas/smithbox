//! The edits of texts (`Actions/*.cs`). Each is one step in the history of the view that made it, for any number of entries
//! in any FMGs of the project.
//!
//! Every view has a history of its own, so an undo or redo can find an entry changed or removed by another view. As in C#, it
//! never fails for that, or nobody could get to the steps before it: it sets the text and ID that it has to set, also of an
//! entry that is removed, and leaves out what is there or gone already.

use std::collections::{HashMap, HashSet};

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_edit::Edit;
use sb_scripts::fmg::Entry;
use sb_settings::Settings;

use super::doc::Placed;
use super::loading::EDITOR;
use super::{no_entry, words, TextBanks};

/// What all actions have: how the history calls them, and what an undo selects.
struct Step {
    description: Description,
    docs: Vec<DocId>,
    /// The view that shows the entry after an undo or redo.
    view: Option<u32>,
}

impl Step {
    /// `id` is that of the first entry, the one that the user pointed at, and `docs` begins with its FMG.
    fn new(project: &Project, kind: &str, docs: Vec<DocId>, count: usize, id: Option<i32>) -> Self {
        let words = words(project);
        let kind = words.get(kind).to_owned();
        let name = if count > 1 { words.format("TEXT_History_Group_Same", &[&kind, &count]) } else { kind };
        let banks = project.parts.get::<TextBanks>().ok();
        let place = docs.first().zip(banks).and_then(|(doc, banks)| {
            let mut place = format!("{} › {}", banks.container_of(*doc)?.file.name, banks.doc(*doc)?.name);
            if let Some(id) = id {
                place.push_str(&format!(" › {id}"));
            }
            Some(place)
        });
        Self { description: Description { name, details: place }, docs, view: None }
    }

    /// An undo or redo (`is_again`) shows the first entry, or its FMG when it isn't there. The edit itself doesn't: a change in
    /// one field of a group would take the user away from the others.
    fn changes(&self, entries: Vec<u32>, is_again: bool) -> Changes {
        let shown = entries.first().copied().filter(|_| is_again);
        let reveal = self.view.zip(shown).map(|(view, entry)| Reveal { editor: EDITOR, view, objects: vec![entry] });
        Changes { docs: self.docs.clone(), ids: ChangedIds::These(entries), reveal }
    }
}

macro_rules! step {
    ($($action:ident)*) => {$(
        impl $action {
            /// How the history calls it, instead of `Edit text x3`.
            #[must_use]
            pub fn described(mut self, description: Description) -> Self {
                self.step.description = description;
                self
            }

            /// The view that an undo or redo shows the first of its entries in. Without it nothing is selected.
            #[must_use]
            pub fn shown_in(mut self, view: u32) -> Self {
                self.step.view = Some(view);
                self
            }
        }
    )*};
}

step! { SetTexts SetIds AddEntries DeleteEntries SortEntries }

/// The FMG of an entry, which has to be one of the project, and its index there.
fn find(project: &Project, entry: u32) -> Result<(DocId, usize)> {
    let (doc, index) = project.parts.get::<TextBanks>()?.find(entry).ok_or_else(no_entry)?;
    match project.documents().is_open(doc.id) {
        true => Ok((doc.id, index)),
        false => Err(AppError::invalid("Only texts of the project can be edited")),
    }
}

/// Checks that everything is there before an action is done, so that nothing fails halfway. An undo or redo needs none.
fn check(project: &Project, redo: bool, mut entries: impl Iterator<Item = u32>) -> Result<()> {
    if redo {
        return Ok(());
    }
    entries.try_for_each(|entry| find(project, entry).map(drop))
}

/// The last change of each entry, as if they were made one after another.
fn last_of_each<T>(changes: Vec<(u32, T)>) -> Vec<(u32, T)> {
    let mut seen = HashSet::with_capacity(changes.len());
    let mut last: Vec<_> = changes.into_iter().rev().filter(|(entry, _)| seen.insert(*entry)).collect();
    last.reverse();
    last
}

fn unique<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut unique = Vec::new();
    for item in items {
        if !unique.contains(&item) {
            unique.push(item);
        }
    }
    unique
}

/// Sets texts (`ChangeFmgEntryText.cs`). `None` is an entry without a text, which isn't the same as an empty one.
pub struct SetTexts {
    step: Step,
    texts: Vec<SetText>,
}

struct SetText {
    doc: DocId,
    entry: u32,
    new: Option<String>,
    old: Option<String>,
}

impl SetTexts {
    /// Of several texts for one entry the last one counts. Those that are as they were are left out; `None` when none is left,
    /// so that there is no step to undo. An error, such as for an entry that is gone, means that nothing can be done.
    pub fn new(project: &Project, texts: Vec<(u32, Option<String>)>) -> Result<Option<Self>> {
        let banks = project.parts.get::<TextBanks>()?;
        let mut changed = Vec::with_capacity(texts.len());
        let mut id = None;
        for (entry, new) in last_of_each(texts) {
            let (doc, index) = find(project, entry)?;
            let old = banks.doc(doc).and_then(|doc| doc.entries().get(index)).ok_or_else(no_entry)?;
            if old.text != new {
                id.get_or_insert(old.id);
                changed.push(SetText { doc, entry, new, old: old.text.clone() });
            }
        }
        if changed.is_empty() {
            return Ok(None);
        }
        let docs = unique(changed.iter().map(|one| one.doc));
        let step = Step::new(project, "TEXT_History_Kind_Edit_Text", docs, changed.len(), id);
        Ok(Some(Self { step, texts: changed }))
    }

    /// A text that was taken over from another language, with the mark that it has to be translated
    /// (`TextEditor_Language_Sync_Apply_Prefix`).
    pub fn to_translate(project: &Project, text: Option<String>) -> Option<String> {
        let settings = &project.shared.get::<Settings>().text_editor;
        match settings.TextEditor_Language_Sync_Apply_Prefix {
            true => Some(format!("{}{}", settings.TextEditor_Language_Sync_Prefix, text.unwrap_or_default())),
            false => text,
        }
    }

    fn set(&self, project: &mut Project, text: fn(&SetText) -> &Option<String>, is_again: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TextBanks>()?;
        for one in &self.texts {
            banks.edit(one.doc)?.set_text(one.entry, text(one).clone())?;
        }
        Ok(self.step.changes(self.texts.iter().map(|one| one.entry).collect(), is_again))
    }
}

impl Action for SetTexts {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        check(project, redo, self.texts.iter().map(|one| one.entry))?;
        self.set(project, |one| &one.new, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.set(project, |one| &one.old, true)
    }

    fn describe(&self) -> Description {
        self.step.description.clone()
    }
}

/// Sets IDs, which moves the entries to where they belong (`ChangeFmgEntryID.cs`). Whether an ID is free is not checked: see
/// [`check_id`](super::check_id).
pub struct SetIds {
    step: Step,
    moves: Vec<Move>,
}

struct Move {
    doc: DocId,
    entry: u32,
    new: i32,
    old: i32,
    /// Where it was. `None` when it was removed.
    place: Option<usize>,
}

impl SetIds {
    /// As [`SetTexts::new`].
    pub fn new(project: &Project, ids: Vec<(u32, i32)>) -> Result<Option<Self>> {
        let banks = project.parts.get::<TextBanks>()?;
        let mut moves = Vec::with_capacity(ids.len());
        for (entry, new) in last_of_each(ids) {
            let (doc, index) = find(project, entry)?;
            let old = banks.doc(doc).and_then(|doc| doc.entries().get(index)).ok_or_else(no_entry)?.id;
            if old != new {
                moves.push(Move { doc, entry, new, old, place: None });
            }
        }
        let Some(first) = moves.first() else { return Ok(None) };
        let docs = unique(moves.iter().map(|one| one.doc));
        let step = Step::new(project, "TEXT_History_Kind_Change_ID", docs, moves.len(), Some(first.new));
        Ok(Some(Self { step, moves }))
    }

    fn changes(&self, is_again: bool) -> Changes {
        self.step.changes(self.moves.iter().map(|one| one.entry).collect(), is_again)
    }
}

impl Action for SetIds {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        check(project, redo, self.moves.iter().map(|one| one.entry))?;
        let banks = project.parts.get_mut::<TextBanks>()?;
        for one in &mut self.moves {
            one.place = banks.edit(one.doc)?.set_id(one.entry, one.new)?;
        }
        Ok(self.changes(redo))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TextBanks>()?;
        for one in self.moves.iter().rev() {
            banks.edit(one.doc)?.move_back(one.entry, one.old, one.place)?;
        }
        Ok(self.changes(true))
    }

    fn describe(&self) -> Description {
        self.step.description.clone()
    }
}

/// An entry to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    pub fmg: DocId,
    pub id: i32,
    pub text: Option<String>,
}

/// Puts new entries in, each behind those with a smaller or the same ID (`AddFmgEntry.cs`, `AddAssociatedEntry.cs`,
/// `DuplicateFmgEntry.cs`).
pub struct AddEntries {
    step: Step,
    /// Until they are put in for the first time. Then the texts have them, also when they are removed.
    new: Vec<Entry>,
    /// Their ids, in the order they were given.
    entries: Vec<(DocId, u32)>,
    /// The last one is put in first.
    is_reversed: bool,
}

impl AddEntries {
    /// Entries with the same ID in the same FMG end up in this order. `None` when there are none. As for [`SetIds`], whether an
    /// ID is free is up to the caller.
    pub fn new(project: &Project, new: Vec<NewEntry>) -> Result<Option<Self>> {
        Self::of(project, "TEXT_History_Kind_Add", new)
    }

    /// Copies of entries with other IDs, which [`duplicates`](super::duplicates) gives. With a duplicate ID allowed, those with
    /// the same one end up in reverse order, as in C#.
    pub fn copies(project: &Project, copies: &[(u32, i32)]) -> Result<Option<Self>> {
        let banks = project.parts.get::<TextBanks>()?;
        let copy = |(entry, id): &(u32, i32)| {
            let (doc, index) = banks.find(*entry).ok_or_else(no_entry)?;
            Ok(NewEntry { fmg: doc.id, id: *id, text: doc.entries()[index].text.clone() })
        };
        let copies = copies.iter().map(copy).collect::<Result<_>>()?;
        let mut action = Self::of(project, "TEXT_History_Kind_Duplicate", copies)?;
        if let Some(action) = &mut action {
            action.is_reversed = true;
        }
        Ok(action)
    }

    fn of(project: &Project, kind: &str, new: Vec<NewEntry>) -> Result<Option<Self>> {
        let banks = project.parts.get::<TextBanks>()?;
        if let Some(wrong) =
            new.iter().find(|new| !project.documents().is_open(new.fmg) || banks.doc(new.fmg).is_none())
        {
            return Err(match banks.doc(wrong.fmg) {
                Some(_) => AppError::invalid("Only texts of the project can be edited"),
                None => super::gone(),
            });
        }
        let Some(first) = new.first() else { return Ok(None) };
        let docs = unique(new.iter().map(|new| new.fmg));
        let step = Step::new(project, kind, docs, new.len(), Some(first.id));
        let count = u32::try_from(new.len()).map_err(|error| AppError::invalid(error.to_string()))?;
        let entries = new.iter().map(|new| new.fmg).zip(project.ids(count)).collect();
        let new = new.into_iter().map(|NewEntry { id, text, .. }| Entry { id, text }).collect();
        Ok(Some(Self { step, new, entries, is_reversed: false }))
    }

    /// The ids that the new entries have, in the order they were given.
    pub fn entries(&self) -> Vec<u32> {
        self.entries.iter().map(|(_, entry)| *entry).collect()
    }

    /// Those of an FMG, in the order they are put in.
    fn in_fmg(&self, doc: DocId) -> Vec<u32> {
        let mut own: Vec<_> = self.entries.iter().filter(|(of, _)| *of == doc).map(|(_, entry)| *entry).collect();
        if self.is_reversed {
            own.reverse();
        }
        own
    }
}

impl Action for AddEntries {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TextBanks>()?;
        for doc in &self.step.docs {
            banks.edit(*doc)?;
        }
        let mut new: HashMap<_, _> = self.entries().into_iter().zip(std::mem::take(&mut self.new)).collect();
        for doc in &self.step.docs {
            let own = self.in_fmg(*doc);
            let first: Vec<_> = own.iter().filter_map(|uid| Some((*uid, new.remove(uid)?))).collect();
            match first.is_empty() {
                true => banks.edit(*doc)?.insert_again(own)?,
                false => banks.edit(*doc)?.insert(first)?,
            }
        }
        Ok(self.step.changes(self.entries(), redo))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TextBanks>()?;
        for doc in &self.step.docs {
            banks.edit(*doc)?.remove(&self.in_fmg(*doc));
        }
        Ok(self.step.changes(self.entries(), true))
    }

    fn describe(&self) -> Description {
        self.step.description.clone()
    }
}

/// Takes entries out (`DeleteFmgEntry.cs`). An undo brings them back to their places, with the same ids.
pub struct DeleteEntries {
    step: Step,
    entries: Vec<u32>,
    /// Without those that another view had removed.
    removed: Vec<(DocId, Vec<Placed>)>,
}

impl DeleteEntries {
    /// `None` when there are none. One that is given twice counts once.
    pub fn new(project: &Project, entries: Vec<u32>) -> Result<Option<Self>> {
        let banks = project.parts.get::<TextBanks>()?;
        let mut seen = HashSet::new();
        let entries: Vec<_> = entries.into_iter().filter(|entry| seen.insert(*entry)).collect();
        let places = entries.iter().map(|entry| find(project, *entry)).collect::<Result<Vec<_>>>()?;
        let Some((doc, index)) = places.first() else { return Ok(None) };
        let id = banks.doc(*doc).and_then(|doc| doc.entries().get(*index)).map(|entry| entry.id);
        let docs = unique(places.iter().map(|(doc, _)| *doc));
        let step = Step::new(project, "TEXT_History_Kind_Delete", docs, entries.len(), id);
        Ok(Some(Self { step, entries, removed: Vec::new() }))
    }
}

impl Action for DeleteEntries {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        check(project, redo, self.entries.iter().copied())?;
        let banks = project.parts.get_mut::<TextBanks>()?;
        let mut by_doc: HashMap<DocId, Vec<u32>> = HashMap::new();
        for entry in &self.entries {
            by_doc.entry(banks.doc_of(*entry).ok_or_else(no_entry)?).or_default().push(*entry);
        }
        self.removed.clear();
        for doc in &self.step.docs {
            let own = by_doc.remove(doc).unwrap_or_default();
            self.removed.push((*doc, banks.edit(*doc)?.remove(&own)));
        }
        Ok(self.step.changes(self.entries.clone(), redo))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TextBanks>()?;
        for (doc, _) in &self.removed {
            banks.edit(*doc)?;
        }
        for (doc, removed) in self.removed.drain(..) {
            banks.edit(doc)?.restore(removed);
        }
        Ok(self.step.changes(self.entries.clone(), true))
    }

    fn describe(&self) -> Description {
        self.step.description.clone()
    }
}

/// Sorts the entries of an FMG by ID, as they are in its file; those with the same one keep their order (`SortFmgList.cs`).
///
/// In C# an undo of it alone takes the unsaved mark back. No command there does it alone, though: it comes with the entries
/// that a sync adds, whose undo sets the mark. So here it is as for every other edit.
pub struct SortEntries {
    step: Step,
    doc: DocId,
    order: Vec<u32>,
}

impl SortEntries {
    /// `None` when they are sorted.
    pub fn new(project: &Project, doc: DocId) -> Result<Option<Self>> {
        let fmg = project.parts.get::<TextBanks>()?.doc(doc).ok_or_else(super::gone)?;
        if fmg.entries().is_sorted_by_key(|entry| entry.id) {
            return Ok(None);
        }
        let step = Step::new(project, "TEXT_History_Kind_Sort", vec![doc], 1, None);
        Ok(Some(Self { step, doc, order: Vec::new() }))
    }

    fn all(&self) -> Changes {
        Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None }
    }
}

impl Action for SortEntries {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.order = project.parts.get_mut::<TextBanks>()?.edit(self.doc)?.sort();
        Ok(self.all())
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        project.parts.get_mut::<TextBanks>()?.edit(self.doc)?.reorder(&self.order);
        Ok(self.all())
    }

    fn describe(&self) -> Description {
        self.step.description.clone()
    }
}
