use super::{Job, Removal, ResourceWrite, Save, SavedEffect, Write};
use crate::core::binders::{
    add_fxr3_effect, add_resource, apply, remove_fxr3_effect, resource_list, BinderEdit, NewEffect, NewList,
    NewResource, RecordAdd, SfxBinder, TableRecords,
};
use crate::core::loading::failure;
use crate::core::resources::StoredResource;
use crate::core::{text, PendingResource};
use sb_containers::BinderFile;
use sb_contract::{AppError, DocId, FailedFile, InFile, Result};
use sb_edit::SaveFiles;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::VfsPath;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// What came of a binder that was written.
#[derive(Default)]
pub struct Outcome {
    /// Effects that aren't in it as they should be.
    pub not_written: HashSet<DocId>,
    /// Effects that are still in it although they are to leave it, because they got into no other binder.
    pub not_removed: HashSet<DocId>,
    pub removed_records: BTreeMap<i32, TableRecords>,
    /// A table that is damaged was left as it is.
    pub has_unread_tables: bool,
    /// With the full names they got.
    pub resources: Vec<(Arc<PendingResource>, StoredResource)>,
}

/// An effect that goes into the binder, with its bytes.
struct Ready<'a> {
    write: &'a Write,
    bytes: &'a [u8],
    resources: &'a [String],
}

impl Save {
    pub(super) fn write(&self, job: &Job, twin: Option<&VfsPath>, files: &SaveFiles) -> Result<Outcome> {
        self.progress.lock().tried.extend(job.docs_written());
        let outcome = self.write_binder(job, twin, files)?;
        self.progress.lock().written.extend(job.docs_written().difference(&outcome.not_written));
        Ok(outcome)
    }

    fn write_binder(&self, job: &Job, twin: Option<&VfsPath>, files: &SaveFiles) -> Result<Outcome> {
        let path = &job.binder.path;
        let mut outcome = Outcome::default();
        let ready = self.effects(job, &mut outcome)?;
        let (stays, removals): (Vec<_>, Vec<_>) =
            job.removals.iter().partition(|removal| self.has_to_stay(job, removal));
        outcome.not_removed = stays.into_iter().map(|removal| removal.doc).collect();

        let project = files.files();
        let twin = twin.filter(|twin| project.fs().exists(twin));
        // Cover the read as well as publication. ProjectFiles includes the implicit DES twin.
        let review = if job.resources.is_empty() {
            None
        } else {
            let paths: Vec<_> = std::iter::once(path.clone()).chain(twin.cloned()).collect();
            Some(project.review_write(&paths)?)
        };
        let data = project.fs().read(path)?;
        let (plain, compression) = sb_containers::unwrap_dcx(&data, &self.options).in_file(path.as_str())?;
        let recovering = project.writes_redirected();
        let compressed = compression != sb_containers::DcxType::None;
        // A recovery pair can be rebuilt from the compressed file without replacing either live copy.
        if review.is_some() && (!recovering || !compressed) {
            let implicit = self.is_ffx && !self.has_plain_twins && compressed;
            let des_twin = implicit.then(|| super::twin(path)).flatten();
            if let Some(other) = twin.or(des_twin.as_ref()) {
                // Only a project copy can hold independent changes. A vanilla twin is mirrored as usual.
                if project.project().try_read(other)?.is_some_and(|copy| *copy != *plain) {
                    let message = (self.text)("FX_Data_Resource_Twin_Conflict", &[other.as_str(), path.as_str()]);
                    return Err(AppError::conflict(message));
                }
            }
        }
        let mut binder = SfxBinder::read_plain(&plain, self.is_ffx, &self.options).in_file(path.as_str())?;
        drop(plain);
        drop(data);
        self.check_resources(job, binder.files(), recovering)?;
        let missing = match self.is_ffx {
            true => self.edit_ffx(job, &removals, &ready, binder.files_mut(), &mut outcome, files),
            false => edit_fxr3(&removals, &ready, binder.files_mut()),
        };
        for effect in missing {
            let message = (self.text)("FX_Data_Failed_Find_Effect", &[&effect.stem, path.as_str()]);
            self.fail(format!("{path} ({})", effect.stem), AppError::invalid(message));
            outcome.not_written.insert(effect.doc);
        }
        outcome.resources = add_resources(job, binder.files_mut());

        let plain = binder.to_bytes()?;
        drop(binder);
        let plain_twin = twin.map(|twin| (twin, plain.clone()));
        let data = compress_for_save(plain, compression, &self.text)?;
        let is_written = match (review, &plain_twin) {
            (Some(review), Some((twin, plain))) => files.write_reviewed(review, &[(path, &data), (twin, plain)]),
            (Some(review), None) => files.write_reviewed(review, &[(path, &data)]),
            (None, Some((twin, plain))) => files.write_pair((path, &data), (twin, plain)),
            (None, None) => files.write(path, &data),
        };
        // One of a pair may be written when the other fails
        if is_written.is_ok() || plain_twin.is_some() {
            ready.iter().for_each(|ready| ready.write.effect.is_uneven.store(true, Ordering::Relaxed));
        }
        is_written?;
        self.log(job, data.len(), &outcome);
        Ok(outcome)
    }

    /// An effect that got into none of its new binders stays in the old ones, unless another one takes its name there.
    fn has_to_stay(&self, job: &Job, removal: &Removal) -> bool {
        let is_replaced = |write: &Write| text::is_same(&write.name, &removal.place.name);
        self.progress.lock().is_nowhere(removal.doc) && !job.writes.iter().any(is_replaced)
    }

    /// The effects of the binder as files. One that can't be made is left out, unless there is nothing else to write: then
    /// the binder fails.
    fn effects<'a>(&self, job: &'a Job, outcome: &mut Outcome) -> Result<Vec<Ready<'a>>> {
        let mut ready = Vec::new();
        let mut failed = Vec::new();
        for write in &job.writes {
            let (file, is_new) = write.effect.file(&self.text);
            match file {
                Ok(file) => ready.push(Ready { write, bytes: &file.bytes, resources: &file.resources }),
                Err(error) => {
                    let message = (self.text)("FX_Data_Failed_Write_Effect", &[&write.effect.stem]);
                    failed.push((write.effect.stem.to_string(), failure(message, error.clone()), is_new));
                    outcome.not_written.insert(write.effect.doc);
                }
            }
        }
        let has_more = !job.removals.is_empty() || job.has_records() || !job.resources.is_empty();
        if ready.is_empty() && !has_more {
            if let Some((_, error, _)) = failed.pop() {
                return Err(error);
            }
        }
        // Once, and not for each binder
        for (stem, error, _) in failed.into_iter().filter(|(_, _, is_new)| *is_new) {
            self.fail(stem, error);
        }
        Ok(ready)
    }

    fn fail(&self, name: String, error: AppError) {
        tracing::error!("Couldn't save {name}: {error}");
        self.failed.lock().push(FailedFile { name, error });
    }

    fn edit_ffx<'a>(
        &self,
        job: &Job,
        removals: &[&Removal],
        ready: &[Ready<'a>],
        binder: &mut Vec<BinderFile>,
        outcome: &mut Outcome,
        files: &SaveFiles,
    ) -> Vec<&'a SavedEffect> {
        let (known, new): (Vec<_>, Vec<_>) = ready.iter().partition(|ready| ready.write.is_on_disk);
        let add = |ready: &Ready<'a>| NewEffect {
            name: &ready.write.name,
            bytes: ready.bytes,
            id: ready.write.effect.effect_id,
        };
        let edit = BinderEdit {
            remove: removals.iter().map(|removal| &*removal.place.name).collect(),
            add: new.into_iter().map(add).collect(),
            replace: known.iter().map(|ready| (&*ready.write.name, ready.bytes)).collect(),
            remove_records: job.remove_records.iter().map(|(_, id)| *id).collect(),
            add_records: job
                .add_records
                .iter()
                .map(|record| RecordAdd {
                    id: record.id,
                    kept: record.kept.as_ref(),
                    is_replacing: record.is_replacing,
                    copy_of: record.copy_of,
                })
                .collect(),
        };
        let report = apply(binder, &edit);
        for table in &report.unread_tables {
            let message = (self.text)("FX_Data_Failed_Table", &[table, job.binder.path.as_str()]);
            tracing::error!("{message}");
            files.warn(message);
            outcome.has_unread_tables = true;
        }
        if report.records_added + report.records_removed > 0 {
            let counts = [report.records_added.to_string(), report.records_removed.to_string()];
            tracing::info!("{}", (self.text)("FX_Data_Saved_Table", &[&job.binder.name, &counts[0], &counts[1]]));
        }
        outcome.removed_records = report.removed_records;
        let is_missing = |ready: &&&Ready<'a>| report.missing.iter().any(|name| **name == *ready.write.name);
        known.iter().filter(is_missing).map(|ready| &*ready.write.effect).collect()
    }

    /// add_resource replaces every matching basename. A merge only reviews one resource of each name,
    /// so a second match in another folder is never safe to replace, even with the same bytes.
    fn check_resources(&self, job: &Job, files: &[BinderFile], recovering: bool) -> Result<()> {
        for ResourceWrite { resource, previous } in &job.resources {
            let mut matches = files.iter().filter_map(|file| {
                let name = file.name.as_deref()?;
                text::is_same(text::file_name(name), &resource.file_name).then_some((name, &file.bytes))
            });
            let safe = match (previous, matches.next()) {
                (None, None) => true,
                (Some(known), Some((name, bytes))) => {
                    known.can_replace(name, bytes, recovering) && matches.next().is_none()
                }
                _ => false,
            };
            if !safe {
                let path = job.binder.path.as_str();
                return Err(AppError::conflict((self.text)("FX_Data_Resource_Conflict", &[&resource.file_name, path])));
            }
        }
        Ok(())
    }

    fn log(&self, job: &Job, size: usize, outcome: &Outcome) {
        let count = job.writes.len() + job.removals.len();
        let (path, count, size) = (job.binder.path.as_str(), count.to_string(), (size / 1024).to_string());
        tracing::info!("{}", (self.text)("FX_Data_Saved_Binder", &[path, &count, &size]));
        if !outcome.resources.is_empty() {
            let names: Vec<_> = outcome.resources.iter().map(|(resource, _)| resource.file_name.as_str()).collect();
            tracing::info!("{}", (self.text)("FX_Data_Saved_Resources", &[path, &names.join(", ")]));
        }
    }
}

/// Changes a binder of the newer games. Gives the effects that it should have and doesn't.
fn edit_fxr3<'a>(removals: &[&Removal], ready: &[Ready<'a>], files: &mut Vec<BinderFile>) -> Vec<&'a SavedEffect> {
    // First, so that an effect that was deleted and made again gets a new file
    for removal in removals {
        remove_fxr3_effect(files, &removal.place.name, &removal.stem);
    }
    let mut missing = Vec::new();
    for Ready { write, bytes, resources } in ready {
        let effect = &*write.effect;
        match files.iter_mut().find(|file| file.name.as_deref() == Some(&*write.name)) {
            Some(file) => file.bytes = bytes.to_vec(),
            None if !write.is_on_disk => {
                let list =
                    NewList { content: effect.resource_list.content.as_deref(), copy_of: effect.list_from.as_deref() };
                add_fxr3_effect(files, &write.name, &effect.stem, bytes.to_vec(), list);
            }
            None => {
                missing.push(effect);
                continue;
            }
        }
        if let Some(list) = resource_list(files, &effect.stem) {
            if let Some(content) = effect.resource_list.content.as_deref().filter(|_| effect.is_replacing_list) {
                files[list].bytes = content.to_vec();
            }
            complete_list(&mut files[list].bytes, resources);
        }
    }
    missing
}

/// Adds the resources that an effect refers to and its list doesn't have. The list also has some that are only in the
/// models it uses, which can't be found from the effect, so nothing is taken away.
fn complete_list(list: &mut Vec<u8>, resources: &[String]) {
    let lines: Vec<&[u8]> = split_lines(list);
    let mut known: HashSet<String> = lines.iter().map(|line| text::fold(&String::from_utf8_lossy(line))).collect();
    let missing: Vec<_> = resources.iter().filter(|name| known.insert(text::fold(name))).collect();
    if missing.is_empty() {
        return;
    }
    let lines = lines.into_iter().chain(missing.into_iter().map(|name| name.as_bytes()));
    *list = lines.flat_map(|line| [line, b"\r\n"]).flatten().copied().collect();
}

/// Without empty ones.
fn split_lines(text: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.windows(2).position(|pair| pair == b"\r\n");
        let (line, after) = end.map_or((rest, &[][..]), |end| (&rest[..end], &rest[end + 2..]));
        if !line.is_empty() {
            lines.push(line);
        }
        rest = after;
    }
    lines
}

fn add_resources(job: &Job, files: &mut Vec<BinderFile>) -> Vec<(Arc<PendingResource>, StoredResource)> {
    let add = |write: &ResourceWrite| {
        let resource = &write.resource;
        let template = resource.target(&job.binder.path).and_then(|target| target.template.as_deref());
        let new = NewResource {
            file_name: &resource.file_name,
            bytes: &resource.bytes,
            template,
            folder: resource.kind.folder(),
            is_banded: resource.is_banded,
        };
        let name = add_resource(files, &new);
        (resource.clone(), StoredResource::new(name.into(), Some(&resource.bytes)))
    };
    job.resources.iter().map(add).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_only_added_to() {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let mut list = b"S1_a.tif\r\n\r\n\xE9.sib".to_vec();
        complete_list(&mut list, &names(&["s1_A.TIF"]));
        assert_eq!(list, b"S1_a.tif\r\n\r\n\xE9.sib", "nothing is missing");
        complete_list(&mut list, &names(&["s2.sib", "s1_a.tif", "s2.sib"]));
        assert_eq!(list, b"S1_a.tif\r\n\xE9.sib\r\ns2.sib\r\n");
        let mut list = Vec::new();
        complete_list(&mut list, &names(&["s2.sib"]));
        assert_eq!(list, b"s2.sib\r\n");
    }
}
