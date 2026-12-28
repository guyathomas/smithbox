//! What actions do with the bank. Each change has a way back, and one that fails changes nothing.

use super::binders::sibling_name;
use super::entry::{sorted, BinderRef, FxEntry, LoadState, RecordState, ResourceList};
use super::{FxBank, EDITOR};
use sb_contract::{AppError, DocId, Project, Result, VanillaStatus};
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_fxmodel::fx_model::FxEffect;
use sb_project::project_model::FileEntry;
use std::collections::HashSet;
use std::sync::Arc;

/// An effect that is made in the editor.
#[derive(Debug, Clone)]
pub struct NewEntry {
    pub effect_id: i32,
    /// It gets the id.
    pub effect: FxEffect,
    /// At least one: see [`FxBank::place_in`].
    pub binders: Vec<BinderRef>,
    pub resource_list: ResourceList,
    pub record: RecordState,
    pub alias: String,
}

/// Makes an entry with its document. It isn't in the bank yet: that is what the action does, with [`FxBank::add`], so call
/// this before the action, or in it when it isn't a redo.
pub fn new_entry(project: &mut Project, new: NewEntry) -> Result<DocId> {
    let bank = project.parts.get::<FxBank>()?;
    let text = bank.text.clone();
    bank.check_indexed()?;
    if new.effect.format() != bank.format.format() {
        return Err(AppError::invalid(text("FX_Data_Other_Format", &[])));
    }
    if new.binders.is_empty() {
        return Err(AppError::invalid(text("FX_Data_No_Binder", &[])));
    }
    let stem = bank.stem_for(new.effect_id);
    let id = open_doc(project, &stem)?;
    let mut effect = new.effect;
    effect.set_effect_id(new.effect_id);
    let entry = FxEntry {
        id,
        effect_id: new.effect_id,
        stem: stem.into(),
        versions: [id].into(),
        binders: sorted(new.binders),
        on_disk: [].into(),
        state: LoadState::Open(Arc::new(effect)),
        packed: None,
        revision: 0,
        vanilla: VanillaStatus::Added,
        vanilla_packed: None,
        resource_list: new.resource_list,
        is_list_replaced: false,
        removed_lists: Default::default(),
        record: new.record,
        record_requests: 0,
        has_record: false,
        has_lost_record: false,
        replaces_record: false,
        is_uneven: Arc::default(),
        alias: new.alias,
    };
    project.parts.get_mut::<FxBank>()?.entries.insert(id, entry);
    Ok(id)
}

/// Opens a document. Its name gets a number when there is one with it already.
pub(super) fn open_doc(project: &mut Project, name: &str) -> Result<DocId> {
    let mut key = DocKey::new(EDITOR, name);
    let mut number = 1;
    while project.documents().find(&key).is_some() {
        number += 1;
        key = DocKey::new(EDITOR, format!("{name} ({number})"));
    }
    project.open_doc(key, UnsavedRule::AnyEdit)
}

/// Closes the entries that nothing leads back to: they aren't in the bank or a binder, and no undo step has them. Gives
/// their number. Does nothing during a save.
pub fn close_unused(project: &mut Project) -> Result<usize> {
    // The bank doesn't know yet which binders get one of them
    if project.is_saving() {
        return Ok(0);
    }
    let in_history = project.docs_in_history();
    let bank = project.parts.get::<FxBank>()?;
    let deleted: HashSet<DocId> = bank.deleted().flat_map(|main| main.versions.iter().copied()).collect();
    let is_unused = |entry: &&FxEntry| {
        !bank.has(entry.id)
            && !deleted.contains(&entry.id)
            && entry.versions.iter().all(|version| !in_history.contains(version))
    };
    let unused: Vec<DocId> = bank.entries.values().filter(is_unused).map(|entry| entry.id).collect();
    for doc in &unused {
        project.close_doc(*doc)?;
        project.parts.get_mut::<FxBank>()?.entries.remove(doc);
    }
    Ok(unused.len())
}

impl FxBank {
    /// Puts an effect in the bank: a new one, or one that was deleted. `main` is its main version. Undone by
    /// [`remove`](Self::remove). The action names the documents of all [`versions`](FxEntry::versions).
    pub fn add(&mut self, main: DocId) -> Result<()> {
        let entry = self.entry(main)?;
        let effect_id = entry.effect_id;
        if !entry.is_main() {
            return Err(AppError::internal("Versions of an effect are added together"));
        }
        match self.effects.get(&effect_id) {
            Some(known) if *known == main => return Ok(()),
            Some(_) => return Err(AppError::refused((self.text)("FX_Data_Id_Taken", &[&effect_id.to_string()]))),
            None => {}
        }
        // Reusing an ID without a save in between takes over the previous owner's rows.
        if entry.is_new() && self.format.is_ffx() && !self.is_id_taken(effect_id) {
            self.added_records.entry(effect_id).or_default();
        }
        self.effects.insert(effect_id, main);
        let entry = self.entry_mut(main)?;
        // A save that removed the effect removed these too
        if !entry.record.kept.is_empty() {
            entry.request_record();
        }
        self.settle(main);
        self.take_over_record(main, effect_id);
        self.touch();
        Ok(())
    }

    /// The record in the tables is that of the id, so another effect that had the id before leaves it to this one. If this
    /// one kept a record of its own when a save removed it, that is written over the one in the tables.
    fn take_over_record(&mut self, main: DocId, effect_id: i32) {
        let is_other = |entry: &&FxEntry| entry.effect_id == effect_id && entry.id != main && entry.has_record;
        let other = self.entries.values().find(is_other).map(|entry| entry.id);
        if let Ok(entry) = self.entry_mut(main) {
            entry.has_lost_record = false;
            entry.replaces_record = other.is_some() && !entry.record.kept.is_empty();
        }
        let Some(other) = other else { return };
        if let Ok(entry) = self.entry_mut(other) {
            entry.has_lost_record = true;
        }
        self.set_has_record(other, false);
        self.set_has_record(main, true);
    }

    /// Notes whether the tables may have a record for a main version.
    pub(super) fn set_has_record(&mut self, main: DocId, has_record: bool) {
        if let Ok(entry) = self.entry_mut(main) {
            entry.has_record = has_record;
            self.settle(main);
        }
    }

    /// Takes an effect out of the bank with all its versions. The next save removes its files. Undone by
    /// [`add`](Self::add).
    pub fn remove(&mut self, main: DocId) -> Result<()> {
        let effect_id = self.entry(main)?.effect_id;
        if self.effects.get(&effect_id) != Some(&main) {
            return Err(self.gone());
        }
        self.effects.remove(&effect_id);
        self.settle(main);
        self.touch();
        Ok(())
    }

    /// An effect that isn't in the bank is a deleted one for as long as a binder has a file or record of it.
    pub(super) fn settle(&mut self, main: DocId) {
        let is_there = |version: &FxEntry| !version.on_disk.is_empty() || version.has_record;
        let is_left = !self.has(main) && self.entry(main).is_ok_and(|entry| self.versions_of(entry).any(is_there));
        match self.deleted.iter().position(|deleted| *deleted == main) {
            Some(index) if !is_left => _ = self.deleted.remove(index),
            None if is_left => self.deleted.push(main),
            _ => {}
        }
    }

    /// An effect to change. Only actions call it, and it must be loaded.
    pub fn edit(&mut self, doc: DocId) -> Result<&mut FxEffect> {
        let not_loaded = AppError::not_loaded((self.text)("FX_Data_Effect_Not_Loaded", &[]));
        let entry = self.entry_mut(doc)?;
        let LoadState::Open(effect) = &mut entry.state else { return Err(not_loaded) };
        entry.revision = entry.revision.wrapping_add(1);
        // A save may be writing the effect as it was: then this is a copy
        Ok(Arc::make_mut(effect))
    }

    /// Exchanges the whole effect with another of the same format and gives the old one, to undo it with the same. It is
    /// loaded for that if it isn't yet. The id in the new one isn't touched.
    pub fn replace_effect(&mut self, doc: DocId, effect: Arc<FxEffect>) -> Result<Arc<FxEffect>> {
        if effect.format() != self.format.format() {
            return Err(AppError::invalid((self.text)("FX_Data_Other_Format", &[])));
        }
        let old = self.load(doc)?;
        self.entry_mut(doc)?.set_effect(effect);
        Ok(old)
    }

    /// Sets the binders that an effect should be in and gives the old ones. A save adds and removes the files. A binder that
    /// has another [version](FxEntry::versions) is refused: there the files would have the same name.
    pub fn set_binders(&mut self, doc: DocId, binders: Vec<BinderRef>) -> Result<Vec<BinderRef>> {
        if binders.is_empty() {
            return Err(AppError::refused((self.text)("FX_Data_No_Binder", &[])));
        }
        let entry = self.entry(doc)?;
        let is_taken = |place: &&BinderRef| {
            let mut others = self.versions_of(entry).filter(|version| version.id != doc);
            others.any(|version| version.is_in_binder(place.path()))
        };
        if let Some(place) = binders.iter().find(is_taken) {
            return Err(AppError::refused((self.text)("FX_Data_Other_Version", &[place.path().as_str()])));
        }
        let old = std::mem::replace(&mut self.entry_mut(doc)?.binders, sorted(binders));
        self.touch();
        Ok(old.to_vec())
    }

    /// Where an effect goes in a binder: the name it has there, else one like those of the binder's other effects.
    pub fn place_in(&self, binder: &FileEntry, entry: &FxEntry) -> BinderRef {
        let known = entry.binders.iter().chain(entry.on_disk.iter()).find(|place| place.path() == &binder.path);
        known.cloned().unwrap_or_else(|| self.new_place_in(binder, &entry.stem))
    }

    /// The same for an effect that has no entry yet, by its [stem](Self::stem_for).
    pub fn new_place_in(&self, binder: &FileEntry, stem: &str) -> BinderRef {
        let extension = self.format.extension();
        let name = match self.sample_name(&binder.path) {
            Some(sample) => sibling_name(sample, stem, extension),
            None => format!("sfx\\effect\\{stem}{extension}"),
        };
        BinderRef::new(binder.clone(), &name)
    }

    /// Sets the name of an effect in the lists and gives the old one. It isn't saved here: the names are the project's.
    pub fn set_alias(&mut self, doc: DocId, alias: String) -> Result<String> {
        let old = std::mem::replace(&mut self.entry_mut(doc)?.alias, alias);
        self.touch();
        Ok(old)
    }

    /// Sets what a save does with the resource lists of an effect and gives what it was.
    pub fn set_resource_list(&mut self, doc: DocId, list: ResourceList) -> Result<ResourceList> {
        Ok(std::mem::replace(&mut self.entry_mut(doc)?.resource_list, list))
    }

    /// Sets what a save does with the records of an effect and gives what it was.
    pub fn set_record(&mut self, doc: DocId, record: RecordState) -> Result<RecordState> {
        let entry = self.entry_mut(doc)?;
        entry.record_requests = entry.record_requests.wrapping_add(1);
        Ok(std::mem::replace(&mut entry.record, record))
    }
}
