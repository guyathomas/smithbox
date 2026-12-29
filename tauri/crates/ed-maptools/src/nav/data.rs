//! A map as drawn and edited by the Navigation tool. Geometry and transforms are from the
//! same revision. Keep the bank snapshot with every result for an optimistic edit check.

use ed_map::{
    companion::{legacy, navigation},
    entities::Places,
    havok_banks::nav_mesh_files,
    session::{FileKind, MapSession, MapViews, OpenMap},
};
use sb_contract::{AppError, Description, DocId, Project, ProjectType, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_navmesh::{
    nav_model::{self, NavMeshExt, NavigationMap, NavmeshSet},
    nav_ngp::{self, NgpMap},
    nav_nvm::{self, NvmMap},
};
use sb_project::project_model::ProjectModel;
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Copy, Clone, Serialize, TS, PartialEq, Eq)]
pub enum Game {
    Havok,
    Nvm,
    Ngp,
    Unsupported,
}

impl Game {
    pub fn of(game: ProjectType) -> Self {
        use ProjectType::*;
        match game {
            ER | NR | DB_NT | AC6 | DS3 | BB | SDT => Self::Havok,
            DES | DS1 | DS1R => Self::Nvm,
            DS2 | DS2S => Self::Ngp,
            _ => Self::Unsupported,
        }
    }
}

pub struct Source {
    pub id: DocId,
    pub name: String,
    pub world: Matrix4x4,
    pub entries: Vec<Entry>,
    pub body: Body,
    pub roster: Option<super::models::Roster>,
}

pub struct Entry {
    pub object: Option<u32>,
    pub world: Matrix4x4,
}

pub enum Body {
    Havok(navigation::Snapshot),
    Nvm(legacy::Snapshot, Box<NvmMap>),
    Ngp(legacy::Snapshot, Box<NgpMap>),
}

pub enum Edited {
    Havok(Box<NavigationMap>),
    Nvm(Box<NvmMap>),
    Ngp(Box<NgpMap>),
}

impl Body {
    pub fn matches(&self, project: &Project) -> bool {
        match self {
            Self::Havok(snapshot) => snapshot.matches(project),
            Self::Nvm(snapshot, _) | Self::Ngp(snapshot, _) => snapshot.matches(project),
        }
    }
    pub fn game(&self) -> Game {
        match self {
            Self::Havok(_) => Game::Havok,
            Self::Nvm(..) => Game::Nvm,
            Self::Ngp(..) => Game::Ngp,
        }
    }
    pub fn replace(&self, project: &mut Project, changed: Edited, description: Description) -> Result<()> {
        match (self, changed) {
            (Self::Havok(snapshot), Edited::Havok(next)) => {
                snapshot.replace(project, *next, description)?;
            }
            (Self::Nvm(snapshot, _), Edited::Nvm(next)) => {
                snapshot.replace(project, legacy::Data::Nvm(next), description)?;
            }
            (Self::Ngp(snapshot, _), Edited::Ngp(next)) => {
                snapshot.replace(project, legacy::Data::Ngp(next), description)?;
            }
            _ => return Err(AppError::invalid("Wrong navigation format")),
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MapItem {
    pub id: u32,
    pub name: String,
    pub active: bool,
    pub available: bool,
    pub pending: bool,
    pub files: bool,
    pub view: u32,
}

pub fn maps(project: &Project, view: u32) -> Result<(Game, Vec<MapItem>)> {
    let game = Game::of(project.parts.get::<ProjectModel>()?.descriptor.project_type);
    let active = project.parts.get::<MapViews>()?.get(view)?.map();
    let sessions = project.parts.get::<super::Sessions>().ok();
    let mut entries: Vec<_> = project
        .parts
        .get::<MapSession>()?
        .maps()
        .iter()
        .map(|m| {
            let files = m.files().iter().any(|f| f.kind == FileKind::Navmesh);
            let available = match game {
                Game::Havok => navigation::has_nva(m) && files,
                Game::Nvm | Game::Ngp => files,
                Game::Unsupported => false,
            };
            MapItem {
                id: m.id().0,
                name: m.name().to_owned(),
                active: active == Some(m.name()),
                available,
                pending: sessions.is_some_and(|s| s.staged.contains_key(&(view, m.id()))),
                files,
                view: m.view(),
            }
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((game, entries))
}

pub fn stale() -> AppError {
    AppError::conflict("The map changed. Refresh the Navigation tool.")
}

impl Source {
    pub fn read(cx: &TaskContext, map: DocId) -> Result<Self> {
        let game = cx.read(|p| Ok(Game::of(p.parts.get::<ProjectModel>()?.descriptor.project_type)))?;
        match game {
            Game::Havok => {
                let snapshot =
                    navigation::Snapshot::read(cx, map)?.ok_or_else(|| AppError::not_found("The map has no NVA"))?;
                let roster = Some(super::models::Roster::new(snapshot.data()));
                cx.read(|project| {
                    if !snapshot.matches(project) {
                        return Err(stale());
                    }
                    let open = project.parts.get::<MapSession>()?.map(map)?;
                    let (world, entries) = placements(project, open, snapshot.data())?;
                    Ok(Self {
                        id: map,
                        name: open.name().to_owned(),
                        world,
                        entries,
                        body: Body::Havok(snapshot),
                        roster,
                    })
                })
            }
            Game::Nvm | Game::Ngp => {
                let snapshot = cx
                    .read(|p| legacy::Snapshot::capture(p, map))?
                    .ok_or_else(|| AppError::not_found("No navigation mesh"))?;
                let data = snapshot.placed();
                let name = data.name().to_owned();
                let (world, entries, body) = match data {
                    legacy::Data::Nvm(v) => {
                        let entries =
                            v.rooms.iter().map(|r| Entry { object: r.part.object, world: r.part.world }).collect();
                        (Matrix4x4::IDENTITY, entries, Body::Nvm(snapshot, v))
                    }
                    legacy::Data::Ngp(v) => {
                        let entries = (0..v.ngp.meshes.len())
                            .map(|i| Entry { object: v.parts.get(i).and_then(|p| p.object), world: v.world })
                            .collect();
                        (v.world, entries, Body::Ngp(snapshot, v))
                    }
                };
                Ok(Self { id: map, name, world, entries, body, roster: None })
            }
            Game::Unsupported => Err(AppError::unsupported("The map has no supported navigation format")),
        }
    }

    pub fn entry_world(&self, i: usize) -> Matrix4x4 {
        self.entries.get(i).map_or(self.world, |e| e.world)
    }

    pub fn to_map(&self, i: usize) -> Result<Matrix4x4> {
        let object = self.entries.get(i).ok_or_else(stale)?;
        let inverse = self.world.invert().ok_or_else(|| AppError::invalid("Invalid map placement"))?;
        Ok(object.world * inverse)
    }

    pub fn matching(&self, previous: &Source, entry: usize) -> Option<usize> {
        if let Some(id) = previous.entries.get(entry)?.object {
            return self.entries.iter().position(|e| e.object == Some(id));
        }
        if let (Ok(old), Ok(current)) = (previous.modern(), self.modern()) {
            return current.find_navmesh(old.navmeshes().get(entry)?.name_id);
        }
        (entry < self.entries.len()).then_some(entry)
    }
    pub fn modern(&self) -> Result<&NavigationMap> {
        if let Body::Havok(s) = &self.body {
            Ok(s.data())
        } else {
            Err(AppError::invalid("Expected Havok navigation"))
        }
    }
    pub fn nvm(&self) -> Result<&NvmMap> {
        if let Body::Nvm(_, s) = &self.body {
            Ok(s)
        } else {
            Err(AppError::invalid("Expected NVM navigation"))
        }
    }
    pub fn ngp(&self) -> Result<&NgpMap> {
        if let Body::Ngp(_, s) = &self.body {
            Ok(s)
        } else {
            Err(AppError::invalid("Expected NGP navigation"))
        }
    }

    pub fn face_count(&self, entry: usize) -> usize {
        match &self.body {
            Body::Havok(s) => {
                s.data().navmeshes().get(entry).and_then(|e| s.data().mesh_of(e)).map_or(0, |m| m.faces.len())
            }
            Body::Nvm(_, v) => v.nvm(entry).map_or(0, |n| n.triangles.len()),
            Body::Ngp(_, v) => v.ngp.meshes.get(entry).map_or(0, |m| m.faces.len()),
        }
    }

    pub fn corners(&self, entry: usize, face: usize) -> Result<Vec<Vector3>> {
        let invalid = || AppError::invalid("No such navigation face");
        let corners = match &self.body {
            Body::Havok(s) => {
                let map = s.data();
                let mesh = map.navmeshes().get(entry).and_then(|e| map.mesh_of(e)).ok_or_else(invalid)?;
                mesh.face_corners(face)?
            }
            Body::Nvm(_, v) => nav_nvm::corners(v.nvm(entry).ok_or_else(invalid)?, face)?.to_vec(),
            Body::Ngp(_, v) => {
                nav_ngp::corners(v.ngp.meshes.get(entry).ok_or_else(invalid)?, face).ok_or_else(invalid)?.to_vec()
            }
        };
        let world = self.entry_world(entry);
        Ok(corners.into_iter().map(|v| v.transform(&world)).collect())
    }

    pub fn in_set(&self, entry: usize, set: NavmeshSet) -> bool {
        match &self.body {
            Body::Havok(v) => {
                v.data().navmeshes().get(entry).is_some_and(|mesh| nav_model::set_of(mesh, v.data().profile) == set)
            }
            _ => entry < self.entries.len(),
        }
    }
}

fn placements(project: &Project, map: &OpenMap, data: &NavigationMap) -> Result<(Matrix4x4, Vec<Entry>)> {
    let root = map.files().iter().find(|f| f.kind == FileKind::NVA).and_then(|f| f.node).ok_or_else(stale)?;
    let places = Places::of(project, map);
    let world = places.world_matrix(root)?;
    let ids = nav_mesh_files(project, map.id())?;
    let entries = data
        .navmeshes()
        .iter()
        .enumerate()
        .map(|(i, mesh)| {
            let object = ids.get(i).map(|v| v.0);
            let placed = object
                .and_then(|id| places.world_matrix(id).ok())
                .unwrap_or_else(|| nav_model::entry_to_map(mesh) * world);
            Entry { object, world: placed }
        })
        .collect();
    Ok((world, entries))
}
