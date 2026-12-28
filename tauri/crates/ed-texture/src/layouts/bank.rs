//! The containers with layouts of a project (`ShoeboxLayoutContainer.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, DocId, Part, Project, Result};
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};

use super::document::{Attribute, Element, Lead};
use super::layout::{cells_of, sheet_of, Layout};
use crate::edit::TextureViews;

/// All layouts of the project and the game. They are read when the editor is loaded.
#[derive(Debug, Default)]
pub struct LayoutBank {
    pub(super) containers: Vec<LayoutContainer>,
    /// Cells that were removed: steps of other views can still change them before they come back.
    gone: HashMap<u32, Element>,
    /// Goes up with each change.
    version: u32,
}

impl Part for LayoutBank {}

/// The project copy includes uneditable layouts and unrelated members.
/// Keep its compressed bytes so a lost file can be restored as a whole.
#[derive(Debug, Clone, Default)]
pub(super) struct SavedBinder {
    pub member_ids: HashMap<String, i32>,
    pub project_bytes: Option<Arc<[u8]>>,
}

/// A binder of the game, or the layouts of Smithbox with those of the project over them.
#[derive(Debug, Clone)]
pub struct LayoutContainer {
    pub doc: DocId,
    /// `None` for those that aren't in a binder.
    pub entry: Option<FileEntry>,
    pub layouts: Vec<Layout>,
    /// The keys of the layouts that the file has, or the folder of the project.
    pub(super) saved: HashMap<String, Arc<[u8]>>,
    pub(super) binder: SavedBinder,
}

/// The layout of a sheet.
#[derive(Debug, Clone, Copy)]
pub struct FoundAtlas<'a> {
    pub container: &'a LayoutContainer,
    pub layout: &'a Layout,
    pub atlas: &'a Element,
}

impl LayoutContainer {
    /// The first atlas that describes a texture.
    pub fn atlas(&self, sheet: &str) -> Option<FoundAtlas<'_>> {
        let mut atlases = self.layouts.iter().flat_map(|layout| layout.atlases().map(move |atlas| (layout, atlas)));
        let (layout, atlas) = atlases.find(|(_, atlas)| same(&sheet_of(atlas), sheet))?;
        Some(FoundAtlas { container: self, layout, atlas })
    }

    /// Whether it describes the TPF: a binder is for the one with its name in its folder.
    pub fn is_for(&self, tpf: &FileEntry) -> bool {
        self.entry.as_ref().is_some_and(|entry| is_beside(entry, tpf))
    }

    /// Whether its sheets are the small copies of others.
    pub fn is_low(&self) -> bool {
        self.entry.as_ref().is_some_and(is_low)
    }

    /// A new layout has another one to look like.
    pub fn template(&self) -> Option<&Layout> {
        self.layouts.iter().find(|layout| layout.is_editable() && layout.atlases().next().is_some())
    }
}

/// Whether a file has the small copies of the sheets of another one (`IconIndex.IsLow`).
pub fn is_low(entry: &FileEntry) -> bool {
    entry.path.parent().key().ends_with("/low") || entry.name.to_lowercase().ends_with("_l")
}

/// Whether a binder with layouts is for the TPF.
pub fn is_beside(binder: &FileEntry, tpf: &FileEntry) -> bool {
    &*tpf.extension == "tpf" && binder.path.parent() == tpf.path.parent() && same(&binder.name, &tpf.name)
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The TPF that the layouts of a binder describe.
pub fn tpf_of(project: &Project, container: &LayoutContainer) -> Result<Option<FileEntry>> {
    let locator = &project.parts.get::<ProjectModel>()?.locator;
    Ok(locator.list(FileKind::Textures).iter().find(|entry| container.is_for(entry)).cloned())
}

impl LayoutBank {
    pub fn containers(&self) -> &[LayoutContainer] {
        &self.containers
    }

    pub fn container(&self, doc: DocId) -> Result<&LayoutContainer> {
        self.containers.iter().find(|container| container.doc == doc).ok_or_else(gone)
    }

    /// Goes up with each change to any layout.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The layout of a texture of this TPF: that of the binder beside it, or one that isn't in a binder.
    pub fn atlas_of(&self, tpf: &FileEntry, sheet: &str) -> Option<FoundAtlas<'_>> {
        let beside = self.beside(tpf);
        let others = self.containers.iter().filter(|container| container.entry.is_none());
        beside.into_iter().chain(others).find_map(|container| container.atlas(sheet))
    }

    /// The binder of a TPF.
    pub fn beside(&self, tpf: &FileEntry) -> Option<&LayoutContainer> {
        self.containers.iter().find(|container| container.is_for(tpf))
    }

    /// An error when it was removed.
    pub fn atlas(&self, id: u32) -> Result<FoundAtlas<'_>> {
        let mut all = self.containers.iter().flat_map(|container| {
            container
                .layouts
                .iter()
                .flat_map(move |layout| layout.atlases().map(move |atlas| FoundAtlas { container, layout, atlas }))
        });
        all.find(|found| found.atlas.id == id).ok_or_else(gone)
    }

    fn layouts_mut(&mut self) -> impl Iterator<Item = (DocId, &mut Layout)> {
        let containers = self.containers.iter_mut();
        containers.flat_map(|container| container.layouts.iter_mut().map(|layout| (container.doc, layout)))
    }

    /// The atlas with this id or with a cell that has it.
    fn atlas_with(&mut self, id: u32) -> Option<(DocId, &mut Element)> {
        let has = |atlas: &Element| atlas.id == id || atlas.elements().any(|cell| cell.id == id);
        self.layouts_mut()
            .find_map(|(doc, layout)| Some((doc, layout.document.elements_mut().find(|atlas| has(atlas))?)))
    }

    /// Gives a cell or an atlas other attributes, and the old ones back. Only [`edit`](super::edit) calls this and the next ones.
    pub(super) fn swap_attributes(&mut self, id: u32, attributes: &mut Vec<Attribute>) -> Result<Option<DocId>> {
        self.version += 1;
        if let Some((doc, atlas)) = self.atlas_with(id) {
            let found = if atlas.id == id { Some(atlas) } else { atlas.element_mut(id) };
            std::mem::swap(&mut found.ok_or_else(gone)?.attributes, attributes);
            return Ok(Some(doc));
        }
        let cell = self.gone.get_mut(&id).ok_or_else(gone)?;
        std::mem::swap(&mut cell.attributes, attributes);
        Ok(None)
    }

    /// Puts a cell in front of the one at an index. Behind the end is the end.
    pub(super) fn insert(&mut self, atlas: u32, index: usize, cell: Element, lead: Lead) -> Result<DocId> {
        let cell = self.gone.get(&cell.id).cloned().unwrap_or(cell);
        let id = cell.id;
        let (doc, atlas) = self.atlas_with(atlas).ok_or_else(gone)?;
        let before = cells_of(atlas).nth(index).map(|cell| cell.id);
        atlas.insert(cell, before, lead);
        self.gone.remove(&id);
        self.version += 1;
        Ok(doc)
    }

    /// Gives the atlas it was in, its index there, the cell, and the spaces before it.
    pub(super) fn remove(&mut self, id: u32) -> Result<(DocId, u32, usize, Element, Lead)> {
        let (doc, atlas) = self.atlas_with(id).filter(|(_, atlas)| atlas.id != id).ok_or_else(gone)?;
        let index = cells_of(atlas).position(|cell| cell.id == id).ok_or_else(gone)?;
        let of = atlas.id;
        let (cell, lead) = atlas.remove(id).ok_or_else(gone)?;
        self.gone.insert(id, cell.clone());
        self.version += 1;
        Ok((doc, of, index, cell, lead))
    }

    pub(super) fn add_layout(&mut self, doc: DocId, layout: Layout) -> Result<()> {
        let container = self.containers.iter_mut().find(|container| container.doc == doc).ok_or_else(gone)?;
        if container.layouts.iter().any(|other| other.key == layout.key) {
            return Err(AppError::refused(format!("There is a layout {} already", layout.key)));
        }
        container.layouts.push(layout);
        self.version += 1;
        Ok(())
    }

    pub(super) fn remove_layout(&mut self, doc: DocId, key: &str) -> Result<Layout> {
        let container = self.containers.iter_mut().find(|container| container.doc == doc).ok_or_else(gone)?;
        let index = container.layouts.iter().position(|layout| layout.key == key).ok_or_else(gone)?;
        self.version += 1;
        Ok(container.layouts.remove(index))
    }
}

/// A texture that a view shows, with its size.
#[derive(Debug, Clone)]
pub struct Sheet {
    pub texture: u32,
    pub name: String,
    /// The container with its TPF.
    pub entry: FileEntry,
    pub width: i32,
    pub height: i32,
}

/// `None` when the view shows no texture.
pub fn sheet_in(project: &Project, view: u32) -> Result<Option<Sheet>> {
    let texture = project.parts.get::<TextureViews>()?.get(view)?.texture();
    texture.map(|texture| sheet(project, texture)).transpose()
}

pub fn sheet(project: &Project, texture: u32) -> Result<Sheet> {
    let found = project.parts.get::<crate::bank::TextureBank>()?.texture(texture)?;
    let info = sb_texture::get_info(&found.tpf.tpf, found.texture);
    let entry = found.container.entry.clone();
    Ok(Sheet { texture, name: found.texture.name.clone(), entry, width: info.width, height: info.height })
}

/// Whether the container has edits that aren't saved.
pub(super) fn is_unsaved(project: &Project, doc: DocId) -> bool {
    project.documents().is_unsaved(doc)
}

pub(super) fn gone() -> AppError {
    AppError::not_found("The cell isn't there any more")
}
