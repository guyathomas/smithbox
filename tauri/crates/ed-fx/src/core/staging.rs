//! Textures, models and animations that were imported and wait for the next save.

use super::binders::resource_key;
use super::entry::{is_in, BinderRef};
use super::{text, FxBank, ResourceKind, ResourceSample};
use sb_contract::{AppError, DocId, Result};
use sb_project::project_model::FileEntry;
use sb_project::vfs::VfsPath;
use std::sync::Arc;

/// A resource that the next save writes into its binders, in place of a file with the same name there. Until then the
/// index has it too, and what shows it reads it from here.
#[derive(Debug)]
pub struct PendingResource {
    pub kind: ResourceKind,
    /// As in the index: `s12345_a`, `s0003`.
    pub name: Arc<str>,
    /// With the extension: `s12345_a.tpf`, `s008500.flv`.
    pub file_name: String,
    /// The number in the name.
    pub id: Option<i32>,
    pub bytes: Arc<[u8]>,
    /// Whether a binder had a file with this name when it was imported.
    pub is_replacing: bool,
    pub(super) targets: Vec<Target>,
    /// See [`NewResource::is_banded`](super::binders::NewResource::is_banded).
    pub(super) is_banded: bool,
}

/// An import, with what it added to the index and what goes away when it is taken back.
#[derive(Debug)]
pub(super) struct Waiting {
    pub resource: Arc<PendingResource>,
    pub added: Vec<BinderRef>,
}

#[derive(Debug, Clone)]
pub(super) struct Target {
    pub binder: FileEntry,
    /// The name of a file of the same kind, there or in another binder.
    pub template: Option<Arc<str>>,
}

impl PendingResource {
    /// The binders it is written to.
    pub fn binders(&self) -> impl Iterator<Item = &FileEntry> {
        self.targets.iter().map(|target| &target.binder)
    }

    pub(super) fn target(&self, binder: &VfsPath) -> Option<&Target> {
        self.targets.iter().find(|target| target.binder.path == *binder)
    }

    pub(super) fn is_named(&self, kind: ResourceKind, name: &str) -> bool {
        self.kind == kind && text::is_same(&self.name, name)
    }
}

impl FxBank {
    /// In the order they were imported.
    pub fn pending_resources(&self) -> impl ExactSizeIterator<Item = &Arc<PendingResource>> {
        self.pending.iter().map(|waiting| &waiting.resource)
    }

    /// The one with this name, such as `s88610_a`.
    pub fn pending_resource(&self, kind: ResourceKind, name: &str) -> Option<&Arc<PendingResource>> {
        self.pending_resources().find(|resource| resource.is_named(kind, name))
    }

    /// Imports a file for the binders that have the resources of an effect. `sample` is that of the first of them: see
    /// [`sample_source`](Self::sample_source). An import that waits with the same name is replaced; its binders get this one.
    ///
    /// Imports can't be undone, but [taken back](Self::remove_pending). Call `update_unsaved` of the project after both.
    pub fn stage(
        &mut self,
        doc: DocId,
        id: i32,
        kind: ResourceKind,
        texture_type: Option<&str>,
        bytes: Vec<u8>,
        sample: Option<&ResourceSample>,
    ) -> Result<Arc<PendingResource>> {
        let binders = self.resource_binders(self.entry(doc)?);
        let name = self.resource_stem(kind, id, texture_type);
        let file_name = format!("{name}{}", self.resource_extension(kind));
        self.stage_file(kind, &name, &file_name, bytes, &binders, sample)
    }

    /// Imports a file as it is named in another project or mod, for these binders.
    pub fn stage_file(
        &mut self,
        kind: ResourceKind,
        name: &str,
        file_name: &str,
        bytes: Vec<u8>,
        binders: &[FileEntry],
        sample: Option<&ResourceSample>,
    ) -> Result<Arc<PendingResource>> {
        if !self.is_indexed {
            return Err(AppError::not_loaded((self.text)("FX_Data_Not_Indexed", &[])));
        }
        if binders.is_empty() {
            return Err(AppError::invalid((self.text)("FX_Data_No_Binder", &[])));
        }
        let target =
            |binder: &FileEntry| Target { binder: binder.clone(), template: self.template_name(kind, &binder.path) };
        let mut targets: Vec<Target> = binders.iter().map(target).collect();
        if let Some(earlier) = self.pending_resource(kind, name).cloned() {
            let is_new = |target: &&Target| binders.iter().all(|binder| binder.path != target.binder.path);
            targets.extend(earlier.targets.iter().filter(is_new).cloned());
            self.remove_pending(&earlier);
        }

        let places = self.resources_mut(kind).places_mut(name);
        let is_replacing = !places.is_empty();
        let mut added = Vec::new();
        for target in &targets {
            if !is_in(places, &target.binder.path) {
                added.push(BinderRef::new(target.binder.clone(), file_name));
                places.extend(added.last().cloned());
            }
        }
        let resource = Arc::new(PendingResource {
            kind,
            name: name.into(),
            file_name: file_name.to_owned(),
            id: resource_key(name).map(|key| key.id),
            bytes: bytes.into(),
            is_replacing,
            targets,
            is_banded: sample.is_some_and(ResourceSample::is_banded),
        });
        self.pending.push(Waiting { resource: resource.clone(), added });
        self.touch_resources();
        Ok(resource)
    }

    /// Takes an import back: the binders keep what they have. Tells whether it was still waiting.
    pub fn remove_pending(&mut self, resource: &Arc<PendingResource>) -> bool {
        let Some(index) = self.pending.iter().position(|known| Arc::ptr_eq(&known.resource, resource)) else {
            return false;
        };
        let Waiting { added, .. } = self.pending.remove(index);
        self.resources_mut(resource.kind).remove(&resource.name, &added);
        self.touch_resources();
        true
    }

    /// A binder has a resource now, under this name. It counts as one of the binder's own from here on.
    pub(super) fn resource_written(&mut self, resource: &PendingResource, binder: &FileEntry, name: &str) {
        for waiting in &mut self.pending {
            // Taking back an import that came during the save must not take this away
            if waiting.resource.is_named(resource.kind, &resource.name) {
                waiting.added.retain(|place| place.path() != &binder.path);
            }
        }
        let place = BinderRef::new(binder.clone(), name);
        let places = self.resources_mut(resource.kind).places_mut(&resource.name);
        match places.iter_mut().find(|known| known.path() == &binder.path) {
            Some(known) => *known = place,
            None => places.push(place),
        }
    }
}
