//! The NVM and NGP banks. File data stays separate from the MSB's live parts and map offset.
//! A worker can join the two without holding a lock, then reject a stale result before publishing.
mod disk;

use super::store::Slot;
use crate::{
    entities::{Places, Role},
    session::{EntityKind, FileKind, MapSession},
};
use sb_contract::{AppError, Changes, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::Matrix4x4;
use sb_navmesh::{
    nav_ngp::{self as ngp, NgpMap},
    nav_nvm::{self as nvm, NvmMap},
};
use std::sync::Arc;

pub use disk::vanilla;
pub(super) struct Bank;
const KIND: FileKind = FileKind::Navmesh;

#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    Nvm(Box<NvmMap>),
    Ngp(Box<NgpMap>),
}

impl Data {
    pub fn name(&self) -> &str {
        match self {
            Self::Nvm(v) => &v.map_id,
            Self::Ngp(v) => &v.map_id,
        }
    }

    fn clear_placements(&mut self) {
        match self {
            Self::Nvm(map) => map.rooms.clear(),
            Self::Ngp(map) => {
                map.world = Matrix4x4::IDENTITY;
                map.parts.clear();
            }
        }
    }

    fn check(&self, next: &Self) -> Result<()> {
        let matches = match (self, next) {
            (Self::Nvm(a), Self::Nvm(b)) => {
                let mut names = std::collections::HashSet::new();
                for name in b.files.keys() {
                    if name.is_empty()
                        || name.contains(['/', '\\', ':', '.', '\0'])
                        || !names.insert(name.to_ascii_lowercase())
                    {
                        return Err(AppError::invalid("Invalid or duplicate NVM filename"));
                    }
                }
                a.profile == b.profile && a.map_uid == b.map_uid
            }
            (Self::Ngp(a), Self::Ngp(b)) => {
                a.profile == b.profile && (b.ngp.version == b.profile || b.ngp.version == a.ngp.version)
            }
            _ => false,
        };
        if !matches || self.name() != next.name() {
            return Err(AppError::invalid("Navigation data belongs to a different map or game"));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Snapshot {
    map: DocId,
    changes: u64,
    doc: DocId,
    version: Option<u32>,
    data: Arc<Data>,
    parts: Vec<nvm::Part>,
    world: Matrix4x4,
}

impl Snapshot {
    pub fn capture(project: &Project, map: DocId) -> Result<Option<Self>> {
        let Some((doc, slot)) = Slot::<Data>::find(project, map, KIND)? else { return Ok(None) };
        let open = project.parts.get::<MapSession>()?.map(map)?;
        let places = Places::of(project, open);
        let mut parts = Vec::new();
        for (id, entity) in open.of_kind(EntityKind::Part) {
            if entity.role() != Some(Role::Navmesh) {
                continue;
            }
            let model = match open.value(id, "ModelName") {
                Ok(Value::String(name)) => name,
                _ => String::new(),
            };
            let world = if matches!(slot.current.as_ref(), Data::Nvm(_)) {
                places.world_matrix(id)?
            } else {
                Matrix4x4::IDENTITY
            };
            parts.push(nvm::Part { name: open.name_of(id).into_owned(), model, object: Some(id), world });
        }
        let world = places.world_matrix(open.offset())?;
        Ok(Some(Self {
            map,
            changes: open.changes(),
            doc,
            version: project.documents().version(doc),
            data: slot.current.clone(),
            parts,
            world,
        }))
    }

    pub fn matches(&self, project: &Project) -> bool {
        project.documents().version(self.doc) == self.version
            && Slot::<Data>::get(project, self.doc).is_some_and(|s| Arc::ptr_eq(&self.data, &s.current))
            && project
                .parts
                .get::<MapSession>()
                .and_then(|s| s.map(self.map))
                .is_ok_and(|m| m.changes() == self.changes)
    }

    /// Work on a private copy. The stored map contains no previously joined parts.
    pub fn placed(&self) -> Data {
        match self.data.as_ref() {
            Data::Nvm(data) => {
                let mut result = data.clone();
                result.rooms = self
                    .parts
                    .iter()
                    .map(|part| {
                        let file = nvm::file_for(&part.model, data.files.keys().map(String::as_str)).map(str::to_owned);
                        nvm::Room { part: part.clone(), file }
                    })
                    .collect();
                Data::Nvm(result)
            }
            Data::Ngp(data) => {
                let mut result = data.clone();
                result.world = self.world;
                result.parts = self
                    .parts
                    .iter()
                    .map(|p| ngp::Part { name: p.name.clone(), model: p.model.clone(), object: p.object })
                    .collect();
                Data::Ngp(result)
            }
        }
    }

    /// Swap file data only. Changes to MSB parts use normal map actions in the same group.
    pub fn replace(&self, project: &mut Project, mut next: Data, description: Description) -> Result<Option<Changes>> {
        if !self.matches(project) {
            return Err(AppError::conflict("Navigation data or its map changed during the edit"));
        }
        self.data.check(&next)?;
        next.clear_placements();
        if self.data.as_ref() == &next {
            return Ok(None);
        }
        Slot::replace(project, self.map, self.doc, next, description).map(Some)
    }
}
