//! The maps that are open: loading, saving and unloading them. Package `map-session` (tauri/docs/map-map.md).
//!
//! [`MapSession`] is a part of the project. Each map is an [`OpenMap`] with its objects, which have ids of the project.
//! Whoever changes a map does so in an action, with [`MapSession::edit`], and names what it touched in the `Changes` of the
//! action ([`OpenMap::changes_of`]).

mod banks;
mod commands;
mod edit;
mod editor;
mod entity;
mod kinds;
mod lights;
pub(crate) use lights::preview_lights;
mod loading;
mod navigate;
mod nested;
mod offset;
mod open_map;
mod saving;
mod selection;
mod services;
mod snapshot;
#[cfg(test)]
mod tests;
mod unloading;
mod view_data;
mod views;

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::services::open_maps::MapSnapshot;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result};
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_maps::read::{maps, MapFile, MapInfo};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

pub use banks::{MapBank, MapSource, Publish, ToolFiles, WithMsb, WriteWithMsb};
pub use commands::{map_items, views, MapItem, MapState, OpenMapInfo, ViewInfo};
pub use edit::{MapEdit, NewValue};
pub use entity::{Entity, EntityData, Node};
pub use kinds::{EntityKind, FileKind};
pub(crate) use loading::remove_dead;
pub use loading::{load_map, load_maps, LoadOptions, LoadProgress, MapLoads, MapWriteClaim};
pub use navigate::navigate;
pub use open_map::{NewEntity, OpenFile, OpenMap, Placed};
pub(crate) use saving::include_unmodified;
pub use saving::{save_maps, MissingName, SaveError};
pub use selection::select;
pub use services::{HeldMaps, TaskMaps};
pub use unloading::{close_view, unload_all, unload_maps, Unloaded, UnsavedAnswer};
pub use view_data::ViewData;
pub(crate) use views::emit;
pub use views::{history, MapView, MapViews};

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "map";

pub fn register(r: &mut Registry) {
    commands::register(r);
}

/// The maps that are open in the Map Editor.
#[derive(Debug, Default)]
pub struct MapSession {
    /// In the order they were opened.
    maps: Vec<OpenMap>,
    /// The map that each object is in.
    homes: HashMap<u32, DocId>,
    save_errors: HashMap<DocId, SaveError>,
    /// The maps that somebody read, as they were after this many changes.
    snapshots: Mutex<HashMap<DocId, (u64, Arc<MapSnapshot>)>>,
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

    /// Those that are open of these maps, each once.
    fn find_all<'a>(&self, names: impl Iterator<Item = &'a str>) -> Vec<&OpenMap> {
        let mut found: Vec<&OpenMap> = Vec::new();
        for map in names.filter_map(|name| self.find(name)) {
            if !found.iter().any(|other| other.id == map.id) {
                found.push(map);
            }
        }
        found
    }

    /// All maps in the order of the list of files.
    pub(crate) fn in_file_order(&self, project: &Project) -> Result<Vec<&OpenMap>> {
        let files = maps(project.parts.get::<ProjectModel>()?);
        Ok(self.find_all(files.iter().map(|file| file.name.as_str())))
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
        // Dark Souls II has files of several kinds in one binder, and each is saved by itself
        let name = if file.kind == FileKind::AIP && file.path.key().contains(".aipbnd") {
            // All open-world tiles share this binder but their entry documents are independent.
            format!("{} ({}.aip)", file.path, project.parts.get::<Self>()?.map(map)?.name())
        } else if file.path.has_extension(".gibhd") {
            format!("{} ({:?})", file.path, file.kind)
        } else {
            file.path.to_string()
        };
        let doc = project.open_doc(DocKey::new(EDITOR, name), UnsavedRule::default())?;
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

    /// An NVC has one physical file and one revision history across the tiles on either side.
    pub(crate) fn attach_nvc(&mut self, map: DocId, file: OpenFile) -> Result<()> {
        let target = self.maps.iter_mut().find(|m| m.id == map).ok_or_else(not_open)?;
        if file.kind != FileKind::NVC || file.node.is_some() {
            return Err(AppError::internal("Only tile connections can be shared"));
        }
        if !target.files.iter().any(|f| f.doc == file.doc) {
            target.files.push(file);
        }
        Ok(())
    }

    /// Moves a whole map to where the game shows it, such as a tile of the world of Elden Ring (`MapConnections_ER`).
    /// Its root keeps its name. The place is only shown and never saved: it is no step to undo, and the map doesn't
    /// become unsaved.
    pub fn place(&mut self, map: DocId, node: Node) -> Result<()> {
        let mut edit = self.edit(map)?;
        let (root, name) = (edit.map().root(), edit.map().name().to_owned());
        edit.replace(root, EntityData::object(Node { name, ..node })).map(drop)
    }

    /// Closes a map with all its files, whether they are saved or not. Drops the steps that touched it and gives their
    /// number.
    pub fn close(project: &mut Project, map: DocId) -> Result<usize> {
        let session = project.parts.get::<Self>()?;
        let files = session
            .map(map)?
            .files
            .iter()
            .filter_map(|file| {
                // A connection file can still be in use by its other tile.
                let shared = file.kind == FileKind::NVC
                    && session
                        .maps
                        .iter()
                        .any(|other| other.id != map && other.files.iter().any(|f| f.doc == file.doc));
                (!shared).then_some(file.doc)
            })
            .collect::<Vec<_>>();
        let mut dropped = 0;
        for doc in files.into_iter().chain([map]) {
            dropped += project.close_doc(doc)?;
        }
        let session = project.parts.get_mut::<Self>()?;
        session.maps.retain(|open| open.id != map);
        session.homes.retain(|_, home| *home != map);
        session.save_errors.remove(&map);
        session.snapshots.get_mut().remove(&map);
        crate::visibility::closed(project, map);
        Ok(dropped)
    }
}

/// The error with a message for the user. What it said becomes the details.
pub(crate) fn explained(message: String, error: AppError) -> AppError {
    let reason = error.message.clone();
    AppError { message, ..error.with_details(reason) }
}

fn not_open() -> AppError {
    AppError::not_found("The map isn't open any more")
}
