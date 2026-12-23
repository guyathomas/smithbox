use super::write::Outcome;
use super::{address, Job, Save};
use crate::core::binders::TableRecords;
use crate::core::entry::{sorted, BinderRef};
use crate::core::{FxBank, FxEntry};
use sb_contract::{DocId, Project};
use sb_edit::Edit;
use std::sync::Arc;

impl Save {
    /// Notes what a binder has now. The bank may have changed since the save began, so only what was written counts.
    pub(super) fn note(&self, project: &mut Project, job: &Job, outcome: Outcome) {
        let Ok(bank) = project.parts.get_mut::<FxBank>() else { return };
        for (_, id) in &job.remove_records {
            if let Some(records) = outcome.removed_records.get(id) {
                self.note_removed_records(bank, job, *id, records);
            }
        }
        for doc in job.docs_written() {
            if !outcome.not_written.contains(&doc) {
                self.note_effect(bank, job, doc);
            }
        }
        for removal in &job.removals {
            set_on_disk(bank, removal.doc, job, Vec::new());
        }
        self.note_tables(bank, job, &outcome);
        self.note_resources(bank, job, &outcome);
        bank.touch();
        // Their documents count as saved, because the file was written
        for doc in &outcome.not_written {
            project.mark_unsaved(*doc);
        }
    }

    fn note_effect(&self, bank: &mut FxBank, job: &Job, doc: DocId) {
        let writes = || job.writes.iter().filter(|write| write.effect.doc == doc);
        let places = writes().map(|write| BinderRef { binder: job.binder.clone(), name: write.name.clone() });
        set_on_disk(bank, doc, job, places.collect());
        if !count_down(self.progress.lock().effects.get_mut(&doc)) {
            return;
        }
        let Some(write) = writes().next() else { return };
        let Ok(file) = write.effect.file(&self.text).0 else { return };
        let Ok(entry) = bank.entry_mut(doc) else { return };
        entry.packed = Some(file.packed.clone());
        entry.vanilla = file.vanilla;
        entry.vanilla_packed = file.vanilla_packed.clone();
        let is_replacing = writes().any(|write| write.effect.is_replacing_list);
        entry.is_list_replaced |= is_replacing && !self.is_ffx;
    }

    /// The records of a deleted effect stay with it. If it was restored meanwhile, it needs them again.
    fn note_removed_records(&self, bank: &mut FxBank, job: &Job, id: i32, records: &TableRecords) {
        let owner = job.remove_records.iter().find(|(_, removed)| *removed == id).map(|(doc, _)| *doc);
        let Some(owner) = owner else { return };
        let is_back = bank.has(owner);
        let Ok(entry) = bank.entry_mut(owner) else { return };
        let kept = Arc::make_mut(&mut entry.record.kept);
        kept.entry(job.binder.path.key().to_owned()).or_default().extend(records.clone());
        if is_back {
            entry.request_record();
        }
    }

    fn note_tables(&self, bank: &mut FxBank, job: &Job, outcome: &Outcome) {
        if !job.has_records() {
            return;
        }
        job.add_records.iter().for_each(|record| bank.set_has_record(record.doc, true));
        let mut progress = self.progress.lock();
        progress.has_unread_tables |= outcome.has_unread_tables;
        if !count_down(Some(&mut progress.tables)) {
            return;
        }
        // A damaged table is never without a record, but nothing can be done about that
        job.remove_records.iter().for_each(|(doc, _)| bank.set_has_record(*doc, false));
        for record in job.add_records.iter().filter(|_| !progress.has_unread_tables) {
            if let Ok(entry) = bank.entry_mut(record.doc) {
                entry.record.is_needed &= entry.record_requests != record.request;
            }
        }
    }

    fn note_resources(&self, bank: &mut FxBank, job: &Job, outcome: &Outcome) {
        for (resource, name) in &outcome.resources {
            bank.resource_written(resource, &job.binder, name);
            if count_down(self.progress.lock().resources.get_mut(&address(resource))) {
                bank.pending.retain(|waiting| !Arc::ptr_eq(&waiting.resource, resource));
            }
        }
        if !outcome.resources.is_empty() {
            bank.samples.clear();
            bank.touch_resources();
        }
    }
}

/// One binder less to come. Tells whether it was the last.
fn count_down(count: Option<&mut usize>) -> bool {
    count.is_some_and(|count| {
        *count = count.saturating_sub(1);
        *count == 0
    })
}

/// Sets the files that a binder has of an effect. It may have been deleted or restored during the save.
fn set_on_disk(bank: &mut FxBank, doc: DocId, job: &Job, places: Vec<BinderRef>) {
    let Ok(entry) = bank.entry_mut(doc) else { return };
    let others = entry.on_disk.iter().filter(|place| place.path() != &job.binder.path).cloned();
    entry.on_disk = sorted(others.chain(places).collect());
    share_places(entry);
    if let Some(main) = entry.versions.first().copied() {
        bank.settle(main);
    }
}

/// An effect that is where it should be has one list for both, which is quick to see.
fn share_places(entry: &mut FxEntry) {
    if entry.on_disk == entry.binders {
        entry.on_disk = entry.binders.clone();
    }
}
