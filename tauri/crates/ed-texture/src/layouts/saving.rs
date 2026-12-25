//! Writing the layouts (`ShoeboxLayoutContainer.Save`). A binder is read again and only the edited layouts are put into it. Those
//! that come with Smithbox are written into the project's folder.

use std::collections::HashMap;
use std::sync::Arc;

use sb_containers::BinderFile;
use sb_contract::event::TexturesSaved;
use sb_contract::{AppError, Event, Project, Result, TaskContext, UnsavedFile};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_project::project_model::{compress_for_save, FileEntry, ProjectModel};
use sb_project::vfs::VfsPath;

use super::bank::{LayoutBank, LayoutContainer};
use super::layout::LayoutSource;
use super::loading::{self, is_layout, project_folder};
use crate::bank::{text_of, Reader, SavedWithTextures, EDITOR};
use crate::icons::Icons;

/// Loads, saves and unloads the layouts with the textures.
pub(super) struct Layouts;

impl SavedWithTextures for Layouts {
    fn load(&self, cx: &TaskContext) -> Result<()> {
        loading::load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = loading::unload(project) {
            tracing::error!("The layouts weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let file = |container: &LayoutContainer, name: String| UnsavedFile {
            editor: EDITOR.to_owned(),
            name,
            doc: Some(container.doc),
        };
        let mut files = Vec::new();
        for container in unsaved(project) {
            match &container.entry {
                Some(entry) => files.push(file(container, entry.path.as_str().to_owned())),
                None => {
                    let changes = Changed::of(container);
                    let paths = changes.paths(project).unwrap_or_default();
                    files.extend(paths.into_iter().map(|path| file(container, path.as_str().to_owned())));
                }
            }
        }
        files
    }

    fn pending_files(&self, project: &Project) -> Result<Vec<PendingFile>> {
        unsaved(project).map(|container| pending_file(project, container)).collect()
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let bank = project.parts.get::<LayoutBank>();
        let docs: Vec<_> = bank.into_iter().flat_map(LayoutBank::containers).map(|container| container.doc).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }
}

fn unsaved(project: &Project) -> impl Iterator<Item = &LayoutContainer> {
    let containers = project.parts.get::<LayoutBank>().into_iter().flat_map(LayoutBank::containers);
    containers.filter(|container| project.documents().is_unsaved(container.doc))
}

/// What a save of a container has to do.
struct Changed {
    written: Vec<(String, Arc<[u8]>)>,
    /// They were created and saved, and that was undone.
    removed: Vec<String>,
    /// How a binder has its other layouts, for a new one: the name of one of them.
    like: Option<String>,
}

impl Changed {
    fn of(container: &LayoutContainer) -> Self {
        let changed = container.layouts.iter().filter_map(|layout| {
            let bytes = layout.bytes();
            (container.saved.get(&layout.key) != Some(&bytes)).then(|| (layout.key.clone(), bytes))
        });
        let is_there = |key: &String| container.layouts.iter().any(|layout| layout.key == *key);
        Self {
            written: changed.collect(),
            removed: container.saved.keys().filter(|key| !is_there(key)).cloned().collect(),
            like: container.template().map(|layout| layout.key.clone()),
        }
    }

    /// The files of layouts that aren't in a binder.
    fn paths(&self, project: &Project) -> Result<Vec<VfsPath>> {
        let folder = project_folder(project.parts.get::<ProjectModel>()?.descriptor.project_type)?;
        let keys = self.written.iter().map(|(key, _)| key).chain(&self.removed);
        keys.map(|key| folder.join(key.strip_prefix(super::PROJECT_KEY).unwrap_or(key))).collect()
    }
}

fn pending_file(project: &Project, container: &LayoutContainer) -> Result<PendingFile> {
    let doc = container.doc;
    let reader = Reader::new(project)?;
    let mut changed = Changed::of(container);
    let saved: HashMap<_, _> = container.layouts.iter().map(|layout| (layout.key.clone(), layout.bytes())).collect();

    let pending = match container.entry.clone() {
        Some(entry) => {
            let path = entry.path.clone();
            if container.is_own && !reader.files.project().exists(&path) {
                // The game's binder is the one to start from, which has nothing of what was saved before
                changed.written = saved.iter().map(|(key, bytes)| (key.clone(), bytes.clone())).collect();
            }
            let write = move |files: &SaveFiles| write_binder(&reader, &entry, &changed, files);
            PendingFile::new(path.as_str(), vec![doc], vec![path.clone()], write)
        }
        None => {
            let paths = changed.paths(project)?;
            let folder = project_folder(project.parts.get::<ProjectModel>()?.descriptor.project_type)?;
            let all = paths.clone();
            let write = move |files: &SaveFiles| {
                let (written, removed) = all.split_at(changed.written.len());
                for (path, (_, bytes)) in written.iter().zip(&changed.written) {
                    files.write(path, bytes)?;
                }
                removed.iter().try_for_each(|path| files.files().remove(path).map(drop))
            };
            PendingFile::new(folder.as_str(), vec![doc], paths, write)
        }
    };
    let name = container.entry.as_ref().map(|entry| entry.path.as_str().to_owned());
    Ok(pending.on_saved(move |project| {
        let Ok(bank) = project.parts.get_mut::<LayoutBank>() else { return };
        if let Some(container) = bank.containers.iter_mut().find(|container| container.doc == doc) {
            container.is_own = true;
            for layout in &mut container.layouts {
                // It is the project's now
                let bytes = saved.get(&layout.key);
                if matches!(layout.source, LayoutSource::File(_)) && bytes != container.saved.get(&layout.key) {
                    layout.source = LayoutSource::Project;
                }
            }
            container.saved = saved;
        }
        Icons::written(project);
        // The icons of others can be other cells now
        let files = name.into_iter().collect();
        project.emit(Event::TexturesSaved(TexturesSaved { project: project.id, files }));
    }))
}

fn write_binder(reader: &Reader, entry: &FileEntry, changed: &Changed, files: &SaveFiles) -> Result<()> {
    let built = build(reader, entry, changed).map_err(|error| {
        let message = reader.words.format("TEXVIEW_Save_Log_Failed_Container", &[&entry.path.as_str()]);
        AppError { message, ..error.clone().with_details(error.message) }
    })?;
    files.write(&entry.path, &built)
}

fn build(reader: &Reader, entry: &FileEntry, changed: &Changed) -> Result<Vec<u8>> {
    let (mut binder, compression) = reader.binder(reader.files.fs(), &entry.path)?;
    let files = binder.files_mut();
    let has_name = |file: &BinderFile, name: &str| file.name.as_deref() == Some(name);
    files.retain(|file| !changed.removed.iter().any(|name| has_name(file, name)));
    for (name, bytes) in &changed.written {
        if let Some(file) = files.iter_mut().find(|file| has_name(file, name)) {
            file.bytes = bytes.to_vec();
            continue;
        }
        let like = files.iter().find(|file| changed.like.as_ref().is_some_and(|like| has_name(file, like)));
        let like = like.or_else(|| files.iter().find(|file| file.name.as_deref().is_some_and(is_layout)));
        let like = like.ok_or_else(|| AppError::not_found("The binder has no other layout any more"))?;
        let id = files.iter().map(|file| file.id).max().map_or(0, |id| id + 1);
        let file = BinderFile {
            compression_type: like.compression_type,
            ..BinderFile::new(like.flags, id, Some(name.clone()), bytes.to_vec())
        };
        files.push(file);
    }
    let (built, _) = binder.write()?;
    compress_for_save(built, compression, &text_of(reader.words.clone()))
}
