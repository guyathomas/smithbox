//! Loading and unloading, opening containers, and the editor as the host knows it.

use std::collections::HashSet;
use std::sync::Arc;

use rayon::prelude::*;
use sb_contract::{
    AppError, Availability, Descriptor, DocId, Editor, Project, Result, SaveReport, SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_project::project_model;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, Source, VfsPath};

use super::container::Container;
use super::reading::{data_path, Reader};
use super::saving::{joined, pending_files};
use super::vanilla::VanillaTextures;
use super::{containers, TextureBank, EDITOR};
use crate::edit::{navigate, reveal, TextureViews};
use crate::lists::FileIds;
use crate::pictures::Pictures;

/// Finds out which containers the project has. No container is read. A second call closes all that are open, also with what is
/// unsaved in them.
pub fn load(cx: &TaskContext) -> Result<()> {
    let (files, paths) = cx.read(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((files, containers(project)?.map(|entry| entry.path.clone()).collect::<Vec<_>>()))
    })?;
    let own = own_files(cx, &files, &paths)?;
    let mut own = Some(own);
    loop {
        wait_for_saves(cx)?;
        let is_loaded = cx.edit(|project| {
            if project.is_saving() {
                return Ok(false);
            }
            unload(project)?;
            project.parts.insert(TextureBank::new(project.new_id(), own.take().unwrap_or_default()));
            project.parts.insert(TextureViews::default());
            project.parts.insert(VanillaTextures::default());
            project.parts.insert(Pictures::default());
            project.parts.insert(FileIds::default());
            TextureViews::announce(project);
            Ok(true)
        })?;
        if is_loaded {
            break;
        }
    }
    for part in joined(cx.shared()) {
        part.load(cx)?;
    }
    cx.progress(1, 1)
}

fn own_files(cx: &TaskContext, files: &ProjectFiles, paths: &[VfsPath]) -> Result<HashSet<String>> {
    let is_own = |path: &VfsPath| matches!(files.fs().source(path), Some(Source::Project(_)));
    let own = paths.par_iter().map(|path| {
        cx.check()?;
        Ok(is_own(path).then(|| path.key().to_owned()))
    });
    Ok(own.collect::<Result<Vec<_>>>()?.into_iter().flatten().collect())
}

/// Opens a container, unless it is open already. It stays open until the editor is unloaded.
pub fn open(cx: &TaskContext, path: &VfsPath) -> Result<DocId> {
    loop {
        if let Some(doc) = try_open(cx, path)? {
            return Ok(doc);
        }
        cx.check()?;
    }
}

/// `None` when the editor was loaded again meanwhile: what was read can be older than what was saved since.
fn try_open(cx: &TaskContext, path: &VfsPath) -> Result<Option<DocId>> {
    let read = cx.read(|project| {
        let bank = project.parts.get::<TextureBank>()?;
        if let Some(container) = bank.find(path) {
            return Ok(Err(container.doc));
        }
        let reader = Reader::new(project)?;
        let entry = containers(project)?.find(|entry| entry.path == *path).cloned();
        let entry = entry.ok_or_else(|| {
            let error = AppError::not_found("It isn't one of the texture containers");
            reader.failed("TEXVIEW_DataSetup_Log_Failed_VFS_Find", path.as_str(), error)
        })?;
        Ok(Ok((reader, entry, bank.generation)))
    })?;
    let (reader, entry, generation) = match read {
        Ok(read) => read,
        Err(doc) => return Ok(Some(doc)),
    };
    cx.message(entry.name.clone());
    // The editor's initial scan predates opening this container. A project
    // override can appear in the meantime, including just a packed data half.
    let own_header = reader.files.project().exists(path);
    let own_data = data_path(path).is_some_and(|data| reader.files.project().exists(&data));
    let read = reader.read(cx, reader.files.fs(), &entry)?;
    cx.edit(|project| {
        let bank = project.parts.get::<TextureBank>()?;
        if let Some(container) = bank.find(path) {
            return Ok(Some(container.doc));
        }
        if bank.generation != generation {
            return Ok(None);
        }
        let is_own = own_header || bank.is_project_file(path);
        let doc = project.open_doc(DocKey::new(EDITOR, path.as_str()), UnsavedRule::Differs)?;
        let ids = |count: usize| project.ids(count as u32).collect();
        let mut container = Container::new(doc, entry, read, ids);
        container.is_own = is_own || own_data;
        let bank = project.parts.get_mut::<TextureBank>()?;
        if own_header {
            bank.own.insert(path.key().to_owned());
        }
        bank.containers.push(container);
        Ok(Some(doc))
    })
}

/// Closes all containers with what is unsaved in them, and the views. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    let bank = project.parts.get::<TextureBank>();
    let open: Vec<_> = bank.into_iter().flat_map(|bank| &bank.containers).map(|container| container.doc).collect();
    for doc in open {
        project.close_doc(doc)?;
    }
    if project.parts.contains::<TextureBank>() {
        for part in joined(&project.shared.clone()) {
            part.unload(project);
        }
    }
    project.parts.remove::<TextureBank>();
    project.parts.remove::<TextureViews>();
    project.parts.remove::<VanillaTextures>();
    project.parts.remove::<Pictures>();
    project.parts.remove::<FileIds>();
    Ok(())
}

/// The Texture Editor.
pub struct TextureEditor;

impl Editor for TextureEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = unload(project) {
            tracing::error!("The textures weren't closed: {error}");
        }
    }

    /// The files that the next save writes (`TextureBank.GetUnsavedFiles`).
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<TextureBank>() else { return Vec::new() };
        let mut unsaved = Vec::new();
        for (doc, _) in project.documents().unsaved(EDITOR) {
            let Ok(container) = bank.container(doc) else { continue };
            unsaved.extend(container.paths().into_iter().map(|path| UnsavedFile {
                editor: EDITOR.to_owned(),
                name: path.as_str().to_owned(),
                doc: Some(doc),
            }));
        }
        unsaved.extend(joined(&project.shared).iter().flat_map(|part| part.unsaved(project)));
        unsaved.sort_by(|a, b| project_model::names::culture_order(&a.name, &b.name));
        unsaved
    }

    /// Every save writes all containers with unsaved edits, and nothing else.
    fn save(&self, cx: &TaskContext, _: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, pending_files)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let bank = project.parts.get::<TextureBank>();
        let docs: Vec<_> = bank.into_iter().flat_map(|bank| &bank.containers).map(|container| container.doc).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
        joined(&project.shared.clone()).iter().for_each(|part| part.mark_unsaved(project));
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        reveal(project, view, objects);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        navigate(project, command)
    }
}

/// So that the type of a registered service is written once.
pub(super) type Joined = Vec<Arc<dyn super::SavedWithTextures>>;
