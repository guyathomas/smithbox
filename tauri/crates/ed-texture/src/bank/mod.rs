//! The containers with textures of the project and the game: opening, saving, copying, finding.
//!
//! [`TextureBank`] is a part of the project. A container is a document from when it is opened, found by its path, and stays open
//! until the editor is unloaded. Each file in it and each texture has an id of the project, which it keeps when it is renamed,
//! and gets back when its deletion is undone. Whoever changes a texture does so with an action of `edit`.

mod commands;
mod container;
mod copying;
mod loading;
mod reading;
mod refresh;
mod saving;
mod source;
mod vanilla;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_assets::tpf::Texture;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result};
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use commands::*;
pub use container::{Container, ContainerFile, ContainerKind, Content, TpfContent};
pub use copying::{copy_as, copy_as_path, copy_as_problem, copy_to_project};
pub use loading::{load, open, unload, TextureEditor};
pub use reading::{is_tpf_name, paths_of};
pub(crate) use reading::{Opened, Reader};
pub use saving::{pending_file, SavedWithTextures};
pub use source::{CopiedTpf, StoredTpfs};
pub use vanilla::{compare, TpfComparison, VanillaTextures};

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "texture";

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(TextureEditor));
    commands::register(r);
}

/// The open containers of a project, there as long as the editor is loaded.
#[derive(Debug)]
pub struct TextureBank {
    /// Another one each time the editor is loaded.
    generation: u32,
    /// In the order they were opened.
    containers: Vec<Container>,
    /// Files that were removed, with their container: steps of other views can still change them before they come back.
    gone_files: HashMap<u32, (DocId, ContainerFile)>,
    /// The same for textures, with the file they were in.
    gone_textures: HashMap<u32, (u32, Texture)>,
    /// The keys of the containers that the project's folder has.
    own: HashSet<String>,
    /// Goes up with each change to a texture or file.
    version: u32,
    /// What "Copy" took, for all views.
    clipboard: Arc<Vec<Texture>>,
}

impl Part for TextureBank {}

/// A texture and where it is.
#[derive(Debug, Clone, Copy)]
pub struct Found<'a> {
    pub container: &'a Container,
    pub file: &'a ContainerFile,
    pub tpf: &'a TpfContent,
    pub index: usize,
    pub texture: &'a Texture,
}

/// The containers of the project and the game, open or not: those of the lists, and then the packed ones.
pub fn containers(project: &Project) -> Result<impl Iterator<Item = &FileEntry> + Clone> {
    let locator = &project.parts.get::<ProjectModel>()?.locator;
    Ok(locator.list(FileKind::Textures).iter().chain(locator.list(FileKind::PackedTextures)))
}

/// The container that a link means by the name of its file. The same name can be in several folders, and then the first one
/// counts, as in C#.
pub fn container_named<'a>(project: &'a Project, name: &str) -> Result<Option<&'a FileEntry>> {
    let mut all = containers(project)?;
    Ok(all.clone().find(|entry| entry.name == name).or_else(|| all.find(|entry| entry.name.eq_ignore_ascii_case(name))))
}

impl TextureBank {
    /// A companion editor saved a set of texture pixels directly. Mirror
    /// them without changing IDs or discarding the texture selection. The
    /// caller holds the project lock and has rejected unsaved documents.
    pub fn refresh_saved_textures(&mut self, path: &VfsPath, replacements: &HashMap<String, Texture>) {
        self.generation = self.generation.wrapping_add(1);
        self.version = self.version.wrapping_add(1);
        self.own.insert(path.key().to_owned());
        let Some(container) = self.containers.iter_mut().find(|c| c.entry.path == *path) else { return };
        for file in container.files_mut() {
            let Some((textures, _)) = file.parts_mut() else { continue };
            for texture in textures {
                if let Some(next) = replacements.get(&texture.name.to_ascii_lowercase()) {
                    *texture = next.clone();
                }
            }
        }
        container.is_own = true;
        let written = container.clone();
        container.saved(&written, std::iter::empty());
    }

    fn new(generation: u32, own: HashSet<String>) -> Self {
        Self {
            generation,
            containers: Vec::new(),
            gone_files: HashMap::new(),
            gone_textures: HashMap::new(),
            own,
            version: 0,
            clipboard: Arc::default(),
        }
    }

    /// The open ones.
    pub fn containers(&self) -> &[Container] {
        &self.containers
    }

    pub fn container(&self, doc: DocId) -> Result<&Container> {
        self.containers.iter().find(|container| container.doc == doc).ok_or_else(gone)
    }

    /// `None` when it isn't open.
    pub fn find(&self, path: &VfsPath) -> Option<&Container> {
        self.containers.iter().find(|container| container.entry.path == *path)
    }

    /// Whether the project's folder has the container, so that the game loads that one (`TextureBank.IsProjectFile`).
    pub fn is_project_file(&self, path: &VfsPath) -> bool {
        self.own.contains(path.key())
    }

    /// A file that is a TPF, with the container it is in. An error when it was removed.
    pub fn tpf(&self, file: u32) -> Result<(&Container, &ContainerFile, &TpfContent)> {
        let find = |container: &'_ Container| container.files().iter().position(|other| other.id == file);
        let found = self.containers.iter().find_map(|container| Some((container, find(container)?)));
        let (container, index) = found.ok_or_else(gone)?;
        let file = &container.files()[index];
        Ok((container, file, file.tpf().ok_or_else(gone)?))
    }

    /// An error when the texture was removed.
    pub fn texture(&self, texture: u32) -> Result<Found<'_>> {
        for container in &self.containers {
            for (file, tpf) in container.tpfs() {
                if let Some(index) = tpf.index_of(texture) {
                    return Ok(Found { container, file, tpf, index, texture: &tpf.tpf.textures[index] });
                }
            }
        }
        Err(gone())
    }

    /// Goes up with each change to a texture or file, and with each container that is opened.
    pub fn version(&self) -> u32 {
        self.version.wrapping_add(self.containers.len() as u32)
    }

    pub fn clipboard(&self) -> &Arc<Vec<Texture>> {
        &self.clipboard
    }

    pub(crate) fn set_clipboard(&mut self, textures: Vec<Texture>) {
        self.clipboard = Arc::new(textures);
    }

    /// Changes a file and what is noted of it, also one that waits to come back.
    fn change_file<R>(
        &mut self,
        file: u32,
        change: impl FnOnce(&mut ContainerFile) -> Result<R>,
    ) -> Result<(DocId, R)> {
        self.version += 1;
        let place = self.containers.iter_mut().find_map(|container| {
            let (doc, saves) = (container.doc, container.saves());
            Some((doc, saves, container.files_mut().iter_mut().find(|other| other.id == file)?))
        });
        let (doc, saves, found) = match place {
            Some(place) => place,
            None => {
                let (doc, found) = self.gone_files.get_mut(&file).ok_or_else(gone)?;
                let saves = self.containers.iter().find(|container| container.doc == *doc).map_or(0, Container::saves);
                (*doc, saves, found)
            }
        };
        let result = change(found)?;
        found.update(saves);
        Ok((doc, result))
    }

    /// The file a texture is in, also when that was removed.
    fn file_with(&self, texture: u32) -> Option<u32> {
        let files = self.containers.iter().flat_map(Container::files);
        let mut files = files.chain(self.gone_files.values().map(|(_, file)| file));
        files.find(|file| file.tpf().is_some_and(|tpf| tpf.index_of(texture).is_some())).map(|file| file.id)
    }

    /// Changes a texture wherever it is. Gives the document and the file it is or was in. Only actions call this and the next
    /// ones; one that fails has changed nothing.
    pub(crate) fn change_texture(&mut self, id: u32, change: impl FnOnce(&mut Texture)) -> Result<(DocId, u32)> {
        if let Some(file) = self.file_with(id) {
            let (doc, ()) = self.change_file(file, |file| {
                let (textures, ids) = file.parts_mut().ok_or_else(gone)?;
                let index = ids.iter().position(|other| *other == id).ok_or_else(gone)?;
                change(&mut textures[index]);
                Ok(())
            })?;
            return Ok((doc, file));
        }
        let (file, texture) = self.gone_textures.get_mut(&id).ok_or_else(gone)?;
        change(texture);
        let file = *file;
        Ok((self.change_file(file, |_| Ok(()))?.0, file))
    }

    /// Behind the end is the end: steps of other views can have removed textures since the index was taken.
    pub(crate) fn insert_texture(&mut self, file: u32, index: usize, id: u32, texture: Texture) -> Result<DocId> {
        let known = self.gone_textures.get(&id).map(|(_, texture)| texture.clone());
        let (doc, ()) = self.change_file(file, |file| {
            let (textures, ids) = file.parts_mut().ok_or_else(gone)?;
            let index = index.min(textures.len());
            textures.insert(index, known.unwrap_or(texture));
            ids.insert(index, id);
            Ok(())
        })?;
        self.gone_textures.remove(&id);
        Ok(doc)
    }

    /// Gives the file it was in, its index there and the texture.
    pub(crate) fn remove_texture(&mut self, id: u32) -> Result<(DocId, u32, usize, Texture)> {
        let file = self.file_with(id).ok_or_else(gone)?;
        let (doc, (index, texture)) = self.change_file(file, |file| {
            let (textures, ids) = file.parts_mut().ok_or_else(gone)?;
            let index = ids.iter().position(|other| *other == id).ok_or_else(gone)?;
            ids.remove(index);
            Ok((index, textures.remove(index)))
        })?;
        self.gone_textures.insert(id, (file, texture.clone()));
        Ok((doc, file, index, texture))
    }

    /// Gives the old name.
    pub(crate) fn rename_file(&mut self, file: u32, name: Arc<str>) -> Result<(DocId, Arc<str>)> {
        self.change_file(file, |file| Ok(std::mem::replace(&mut file.name, name)))
    }

    /// Behind the end is the end.
    pub(crate) fn insert_file(&mut self, doc: DocId, index: usize, file: ContainerFile) -> Result<()> {
        self.version += 1;
        let container = self.containers.iter_mut().find(|container| container.doc == doc).ok_or_else(gone)?;
        let mut file = self.gone_files.remove(&file.id).map_or(file, |(_, file)| file);
        // The container can have been saved without it
        file.update(container.saves());
        let files = container.files_mut();
        files.insert(index.min(files.len()), file);
        Ok(())
    }

    pub(crate) fn remove_file(&mut self, file: u32) -> Result<(DocId, usize, ContainerFile)> {
        self.version += 1;
        for container in &mut self.containers {
            if let Some(index) = container.files().iter().position(|other| other.id == file) {
                let removed = container.files_mut().remove(index);
                self.gone_files.insert(file, (container.doc, removed.clone()));
                return Ok((container.doc, index, removed));
            }
        }
        Err(gone())
    }
}

pub(crate) fn gone() -> AppError {
    AppError::not_found("The texture isn't there any more")
}

/// The texts in the user's language, for what runs outside of a lock.
pub(crate) fn text_of(localization: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}
