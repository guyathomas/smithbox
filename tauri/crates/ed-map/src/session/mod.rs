//! The maps that are open: loading, saving and unloading them. Package `map-session` (tauri/docs/map-map.md).
//!
//! [`MapSession`] is a part of the project. Each map is an [`OpenMap`] with its objects, which have ids of the project.
//! Whoever changes a map does so in an action, with [`MapSession::edit`], and names what it touched in the `Changes` of the
//! action ([`OpenMap::changes_of`]).

mod edit;
mod entity;
mod kinds;
mod nested;
mod open_map;
#[cfg(test)]
mod tests;
mod views;

use std::collections::HashMap;

use sb_contract::{AppError, DocId, Part, Project, Registry, Result};
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_maps::read::{MapFile, MapInfo};
use sb_project::vfs::VfsPath;

pub use edit::{MapEdit, NewValue};
pub use entity::{Entity, EntityData, Node};
pub use kinds::{EntityKind, FileKind};
pub use open_map::{NewEntity, OpenFile, OpenMap, Placed};
pub use views::{history, MapView, MapViews};

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "map";

pub fn register(_r: &mut Registry) {}

/// The maps that are open in the Map Editor.
#[derive(Debug, Default)]
pub struct MapSession {
    /// In the order they were opened.
    maps: Vec<OpenMap>,
    /// The map that each object is in.
    homes: HashMap<u32, DocId>,
}

impl Part for MapSession {}

/// A file beside the MSB, to add to an open map.
#[derive(Debug, Clone)]
pub struct NewFile {
    pub kind: FileKind,
    pub path: VfsPath,
    /// `None` when the map gets no objects for it.
    pub node: Option<NewNode>,
}

/// The node of a file with the objects under it.
#[derive(Debug, Clone)]
pub struct NewNode {
    /// Under the root of the map instead of its offset.
    pub at_root: bool,
    /// The name of the node, or for nav meshes what the file holds.
    pub data: EntityData,
    pub kind: EntityKind,
    pub children: Vec<NewEntity>,
}

impl MapSession {
    /// In the order they were opened.
    pub fn maps(&self) -> &[OpenMap] {
        &self.maps
    }

    /// `m10_00_00_00`. `None` when it isn't open.
    pub fn find(&self, name: &str) -> Option<&OpenMap> {
        self.maps.iter().find(|map| map.name() == name)
    }

    pub fn map(&self, id: DocId) -> Result<&OpenMap> {
        self.maps.iter().find(|map| map.id == id).ok_or_else(not_open)
    }

    /// The map that an object is in now.
    pub fn map_of(&self, entity: u32) -> Result<&OpenMap> {
        let home = self.homes.get(&entity).ok_or_else(|| AppError::not_found("The object isn't in a map any more"))?;
        self.map(*home)
    }

    pub fn entity(&self, id: u32) -> Result<&Entity> {
        self.map_of(id)?.entity(id)
    }

    /// To change a map. Only actions call it.
    pub fn edit(&mut self, map: DocId) -> Result<MapEdit<'_>> {
        let map = self.maps.iter_mut().find(|other| other.id == map).ok_or_else(not_open)?;
        Ok(MapEdit { map, homes: &mut self.homes })
    }

    /// To change the map that an object is in. Only actions call it.
    pub fn edit_map_of(&mut self, entity: u32) -> Result<MapEdit<'_>> {
        let map = self.map_of(entity)?.id;
        self.edit(map)
    }

    /// Opens a map that was read, in a view, and gives its document. `offset` is where the objects of its other files are.
    pub fn open(project: &mut Project, info: MapInfo, view: u32, file: MapFile, offset: Node) -> Result<DocId> {
        project.parts.get::<Self>()?;
        let id = project.open_doc(DocKey::new(EDITOR, &info.name), UnsavedRule::default())?;
        let map = OpenMap::new(project, id, info, view, file, offset);
        let session = project.parts.get_mut::<Self>()?;
        session.homes.extend(map.entities.keys().map(|entity| (*entity, id)));
        session.maps.push(map);
        Ok(id)
    }

    /// Adds a file to an open map, and gives its document.
    pub fn open_file(project: &mut Project, map: DocId, file: NewFile) -> Result<DocId> {
        project.parts.get::<Self>()?.map(map)?;
        let doc = project.open_doc(DocKey::new(EDITOR, file.path.as_str()), UnsavedRule::default())?;
        // Taken out, because the ids for its objects come from the project
        let mut session = std::mem::take(project.parts.get_mut::<Self>()?);
        if let Some(open) = session.maps.iter_mut().find(|other| other.id == map) {
            let node = file.node.map(|node| {
                let parent = if node.at_root { open.root } else { open.offset };
                let id = open.add_file_node(project, parent, doc, node);
                session.homes.extend(open.below(id).into_iter().map(|entity| (entity, map)));
                id
            });
            open.files.push(OpenFile { doc, kind: file.kind, path: file.path, node });
        }
        *project.parts.get_mut::<Self>()? = session;
        Ok(doc)
    }

    /// Closes a map with all its files, whether they are saved or not. Drops the steps that touched it and gives their
    /// number.
    pub fn close(project: &mut Project, map: DocId) -> Result<usize> {
        let files = project.parts.get::<Self>()?.map(map)?.files.iter().map(|file| file.doc).collect::<Vec<_>>();
        let mut dropped = 0;
        for doc in files.into_iter().chain([map]) {
            dropped += project.close_doc(doc)?;
        }
        let session = project.parts.get_mut::<Self>()?;
        session.maps.retain(|open| open.id != map);
        session.homes.retain(|_, home| *home != map);
        Ok(dropped)
    }
}

fn not_open() -> AppError {
    AppError::not_found("The map isn't open any more")
}
