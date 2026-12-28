//! A binder that comes to the project when the effects of the others are found already, for example when mods are merged.

use super::{aliases, announce, open_versions, Gate, InBinder, NewVersion, Source, MEMORY};
use crate::core::binders::read_order;
use crate::core::entry::{sorted, BinderRef};
use crate::core::{text, FxBank, Packed, ResourceKind};
use sb_contract::{AppError, DocId, Project, Result, TaskContext, VanillaStatus};
use sb_edit::{wait_for_saves, Edit};
use sb_project::project_model::FileEntry;
use std::sync::Arc;

/// Adds a binder that came to the project after the index was made, without touching what is unsaved. An effect that the
/// bank has with the same content is in this binder too from now on. The answer is what was left out: the effects of which
/// the bank has another content, by their names, or the binder itself when there is no such file.
///
/// Waits for a save that is running, and reads the binder again when another one began meanwhile: with what a binder had
/// before a save, effects that are deleted by now would come back.
pub fn index_binder(cx: &TaskContext, binder: &FileEntry) -> Result<Vec<String>> {
    loop {
        wait_for_saves(cx)?;
        let begin = |project: &Project| {
            // The next one was faster. The bank doesn't know yet what it writes
            let is_saving = project.is_saving();
            let bank = project.parts.get::<FxBank>()?;
            Ok(if is_saving { None } else { Some((Source::of(project)?, bank.saves(), bank.check_indexed())) })
        };
        let Some((source, saves, is_indexed)) = cx.read(begin)? else { continue };
        let files = &source.model.files;
        if !files.fs().exists(&binder.path) {
            return Ok(vec![binder.path.to_string()]);
        }
        is_indexed?;
        let is_in_game = files.vanilla().exists(&binder.path);
        let read = source.read(binder, &Gate::new(MEMORY));
        let mut found = Some(read.map_err(|error| source.failed(&binder.path, error))?);
        let left_out = cx.edit(|project| {
            let bank = project.parts.get::<FxBank>()?;
            bank.check_indexed()?;
            if bank.saves() != saves || !Arc::ptr_eq(&bank.format, &source.format) {
                return Ok(None);
            }
            let found = found.take().ok_or_else(|| AppError::internal("Effects were found twice"))?;
            add_binder(project, found, is_in_game).map(Some)
        })?;
        if let Some(left_out) = left_out {
            return Ok(left_out);
        }
    }
}

fn add_binder(project: &mut Project, found: InBinder, is_in_game: bool) -> Result<Vec<String>> {
    let version = project.next_version();
    let aliases = aliases(project)?;
    let InBinder { binder, effects, resources, mut resource_files, lists, has_table, .. } = found;
    let (mut left_out, mut known, mut new) = (Vec::new(), Vec::new(), Vec::new());
    for effect in effects {
        let place = BinderRef { binder: binder.clone(), name: effect.name.clone() };
        let bank = project.parts.get::<FxBank>()?;
        if bank.is_id_taken(effect.id) {
            // The file of a deleted effect goes with the next save, whatever another one with the id has in it
            let same = match bank.is_of_deleted(&place) {
                true => None,
                false => bank.version_with(project, effect.id, &effect.content)?,
            };
            match same {
                Some(doc) => {
                    project.parts.get_mut::<FxBank>()?.found_in(doc, place)?;
                    known.push(doc);
                }
                None => left_out.push(format!("f{}", effect.id)),
            }
            continue;
        }
        let id = effect.id;
        let mut version = NewVersion::new(effect, place, &bank.format.clone());
        version.resource_list = lists.get(&text::fold(text::file_stem(&version.binders[0].name))).cloned();
        version.vanilla = if is_in_game { VanillaStatus::Unchanged } else { VanillaStatus::Added };
        version.vanilla_packed = None;
        for entry in open_versions(project, id, vec![version], aliases.get(&id))? {
            new.push(entry.id());
            project.parts.get_mut::<FxBank>()?.insert(entry);
        }
    }
    let bank = project.parts.get_mut::<FxBank>()?;
    // Adding a binder doesn't authorize an earlier import to overwrite a file that just arrived.
    for pending in bank.pending_resources().filter(|resource| resource.target(&binder.path).is_some()) {
        resource_files.remove(&text::fold(&pending.file_name));
    }
    bank.resource_files.entry(binder.path.key().to_owned()).or_insert(resource_files);
    for (kind, key, name) in resources {
        bank.found_resource(kind, &key, BinderRef { binder: binder.clone(), name });
    }
    if has_table && bank.table_binders.iter().all(|known| known.path != binder.path) {
        bank.table_binders.push(binder.clone());
        bank.expect_records();
    } else if !bank.table_binders.is_empty() {
        // The tables that were there may have records for them
        new.iter().for_each(|main| bank.set_has_record(*main, true));
    }
    if bank.binders.iter().all(|known| known.path != binder.path) {
        bank.binders.push(binder);
        bank.binders = read_order(&bank.binders, bank.format.is_ffx());
    }
    bank.touch();
    bank.touch_resources();
    known.extend(new);
    known.sort_unstable();
    known.dedup();
    announce(project, version, known);
    Ok(left_out)
}

impl FxBank {
    /// Whether a file in a binder is still that of a deleted effect.
    fn is_of_deleted(&self, place: &BinderRef) -> bool {
        self.deleted().flat_map(|main| self.versions_of(main)).any(|entry| entry.on_disk.contains(place))
    }

    /// The version of an effect that has this content now, unsaved edits included.
    fn version_with(&self, project: &Project, effect_id: i32, content: &Packed) -> Result<Option<DocId>> {
        let Some(main) = self.get(effect_id) else { return Ok(None) };
        for version in self.versions_of(main) {
            let is_edited = version.effect().is_some() && project.documents().is_unsaved(version.id);
            let is_same = match (&version.packed, is_edited) {
                (Some(packed), false) => packed == content,
                _ => content.is_same(&self.source(version.id)?.to_bytes()?)?,
            };
            if is_same {
                return Ok(Some(version.id));
            }
        }
        Ok(None)
    }

    /// An effect was found in one more binder. If the bank knew that, the user may want it to leave that binder.
    fn found_in(&mut self, doc: DocId, place: BinderRef) -> Result<()> {
        let entry = self.entry_mut(doc)?;
        if entry.on_disk.contains(&place) {
            return Ok(());
        }
        if !entry.is_in_binder(place.path()) {
            entry.binders = sorted(entry.binders.iter().cloned().chain([place.clone()]).collect());
        }
        entry.on_disk = sorted(entry.on_disk.iter().cloned().chain([place]).collect());
        Ok(())
    }

    /// A binder has this file. One that waits to be written there doesn't take it away when it is taken back.
    fn found_resource(&mut self, kind: ResourceKind, name: &str, place: BinderRef) {
        let mut waiting_here = Vec::new();
        for waiting in self.pending.iter_mut().filter(|waiting| waiting.resource.is_named(kind, name)) {
            waiting_here.extend(waiting.added.iter().filter(|added| added.path() == place.path()).cloned());
            waiting.added.retain(|added| added.path() != place.path());
        }
        let places = self.resources_mut(kind).places_mut(name);
        places.retain(|known| !waiting_here.contains(known));
        if !places.contains(&place) {
            places.push(place);
        }
    }
}
