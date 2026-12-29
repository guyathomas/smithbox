//! The face inspector and bit painting shared by the three formats. A stroke is applied
//! once, on release. A face aliasing the same file through another part is painted only once.

use super::{
    data::{Body, Edited, Source},
    display::{xyz, Face, Hit, PaintOp},
};
use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_hkgeom::nav::{edge_flags, NavMesh};
use sb_navmesh::nav_model::{connections, FileChange, NavMeshExt, NavigationMap};
use serde::Serialize;
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Inspector {
    pub pick: Hit,
    pub data: Option<u32>,
    pub corners: Vec<[f32; 3]>,
    pub edges: Vec<Edge>,
    pub cluster: Option<i16>,
    pub obstacles: Option<i32>,
    pub neighbours: Vec<i32>,
    pub indices: Vec<i32>,
    pub entities: Vec<i32>,
    pub slope: Option<f32>,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub index: usize,
    pub user: bool,
    pub blocked: bool,
    pub flags: u8,
    pub cost: f32,
    pub data: Option<u32>,
    pub from: i32,
    pub to: i32,
    pub target: Option<usize>,
    pub opposite: u32,
    pub connection: Option<Connection>,
}

#[derive(Clone, Serialize, TS)]
pub struct Connection {
    pub id: u32,
    pub entry: Option<usize>,
    pub face: i32,
    pub map: Option<String>,
}

fn connected(map: &NavigationMap, entry: usize, edge: usize) -> Option<Connection> {
    let id = map.navmeshes().get(entry)?.name_id;
    connections(map).find_map(|c| {
        let file = c.nvc.map(|i| &map.nvcs[i]);
        let (other, face) = if c.main_name_id == id
            && c.connection.edge_index == edge as i32
            && file.is_none_or(|f| f.map_a() == map.map_id)
        {
            (c.target_name_id, c.connection.opposite_face_index)
        } else if c.target_name_id == id
            && c.connection.opposite_edge_index == edge as i32
            && file.is_none_or(|f| f.map_b() == map.map_id)
        {
            (c.main_name_id, c.connection.face_index)
        } else {
            return None;
        };
        Some(Connection {
            id: other as u32,
            entry: if file.is_none() { map.find_navmesh(other) } else { None },
            face,
            map: file.map(|f| f.opposite(&map.map_id).to_owned()),
        })
    })
}

fn invalid() -> AppError {
    AppError::invalid("No such navigation face or edge")
}
fn offset(stride: i32, i: usize) -> Option<usize> {
    i.checked_mul(usize::try_from(stride).ok().filter(|s| *s > 0)?)
}
fn slot(values: &[i32], stride: i32, i: usize) -> Option<u32> {
    Some(*values.get(offset(stride, i)?)? as u32)
}

fn mesh(source: &Source, entry: usize) -> Result<&NavMesh> {
    let map = source.modern()?;
    map.navmeshes().get(entry).and_then(|e| map.mesh_of(e)).ok_or_else(invalid)
}

pub fn inspect(source: &Source, pick: Hit) -> Result<Inspector> {
    let Face { entry, face } = pick.face;
    let corners = source.corners(entry, face)?.into_iter().map(xyz).collect();
    let mut info = Inspector {
        pick,
        corners,
        data: None,
        edges: Vec::new(),
        cluster: None,
        obstacles: None,
        neighbours: Vec::new(),
        indices: Vec::new(),
        entities: Vec::new(),
        slope: None,
    };
    match &source.body {
        Body::Havok(s) => {
            let mesh = mesh(source, entry)?;
            let f = mesh.faces.get(face).ok_or_else(invalid)?;
            info.data = slot(&mesh.face_data, mesh.face_data_striding, face);
            info.cluster = Some(f.cluster_index);
            for (user, start, count) in
                [(false, f.start_edge_index, f.num_edges), (true, f.start_user_edge_index, f.num_user_edges)]
            {
                for i in 0..i32::from(count) {
                    let index = start.checked_add(i).ok_or_else(invalid)? as usize;
                    let edge = mesh.edges.get(index).ok_or_else(invalid)?;
                    let target = mesh.opposite_face(edge.opposite_face);
                    info.edges.push(Edge {
                        index,
                        user,
                        flags: edge.flags,
                        blocked: edge.flags & edge_flags::BLOCKED != 0,
                        cost: edge.user_edge_cost,
                        data: slot(&mesh.edge_data, mesh.edge_data_striding, index),
                        from: edge.a,
                        to: edge.b,
                        target,
                        connection: if target.is_none() { connected(s.data(), entry, index) } else { None },
                        opposite: edge.opposite_face,
                    });
                }
            }
        }
        Body::Nvm(_, v) => {
            let file = v.nvm(entry).ok_or_else(invalid)?;
            let t = file.triangles.get(face).ok_or_else(invalid)?;
            info.data = Some(t.flags.into());
            info.obstacles = Some(t.obstacle_count);
            info.neighbours = sb_navmesh::nav_nvm::neighbours(t).to_vec();
            info.indices = vec![t.vertex_index1, t.vertex_index2, t.vertex_index3];
            info.entities = file
                .entities
                .iter()
                .filter(|e| e.triangle_indices.contains(&(face as i32)))
                .map(|e| e.entity_id)
                .collect();
        }
        Body::Ngp(_, v) => {
            let mesh = v.ngp.meshes.get(entry).ok_or_else(invalid)?;
            info.data = mesh.face_flags.get(face).copied();
            let f = mesh.faces.get(face).ok_or_else(invalid)?;
            info.indices = sb_navmesh::nav_ngp::indices(f).map(i32::from).to_vec();
            info.slope = Some(sb_navmesh::nav_ngp::slope(mesh, face));
            for half in sb_navmesh::nav_ngp::half_edges(f) {
                let Some(edge) = mesh.edges.get(sb_navmesh::nav_ngp::edge_of(half)) else { continue };
                let neighbour = if sb_navmesh::nav_ngp::side_of(half) == 0 { edge.face1 } else { edge.face0 };
                info.neighbours.push(i32::from(neighbour));
            }
        }
    }
    Ok(info)
}

pub fn paint(source: &Source, faces: &[Face], op: PaintOp, value: u32) -> Result<Option<Edited>> {
    op.check(source.body.game(), value)?;
    if faces.is_empty() {
        return Ok(None);
    }
    if faces.iter().any(|f| f.face >= source.face_count(f.entry)) {
        return Err(invalid());
    }
    match &source.body {
        Body::Havok(s) => {
            let map = s.data();
            let mut by_file = IndexMap::<&str, HashSet<usize>>::new();
            for hit in faces {
                let file = map.file_of(&map.navmeshes()[hit.entry]).ok_or_else(invalid)?;
                by_file.entry(&file.name).or_default().insert(hit.face);
            }
            let mut changes = Vec::new();
            for (name, faces) in by_file {
                let file = &map.files[name];
                let mut mesh = file.mesh.clone().ok_or_else(invalid)?;
                let mut changed = false;
                for face in faces {
                    let Some(place) = offset(mesh.face_data_striding, face).and_then(|i| mesh.face_data.get_mut(i))
                    else {
                        continue;
                    };
                    let after = op.apply(*place as u32, value) as i32;
                    changed |= *place != after;
                    *place = after;
                }
                if changed {
                    changes.push(write(file, &mesh)?);
                }
            }
            if changes.is_empty() {
                return Ok(None);
            }
            let mut next = map.clone();
            next.replace_files(&changes)?;
            Ok(Some(Edited::Havok(Box::new(next))))
        }
        Body::Nvm(_, v) => {
            let value = u16::try_from(value).map_err(|_| AppError::invalid("NVM flags have 16 bits"))?;
            let mut next = v.clone();
            let mut changed = false;
            for hit in faces {
                let file = v.rooms[hit.entry].file.as_deref().ok_or_else(invalid)?;
                let flags = &mut next.files.get_mut(file).ok_or_else(invalid)?.triangles[hit.face].flags;
                let after = op.apply((*flags).into(), value.into()) as u16;
                changed |= *flags != after;
                *flags = after;
            }
            Ok(changed.then_some(Edited::Nvm(next)))
        }
        Body::Ngp(_, v) => {
            let mut next = v.clone();
            let mut changed = false;
            for hit in faces {
                let flags = next.ngp.meshes[hit.entry].face_flags.get_mut(hit.face).ok_or_else(invalid)?;
                let after = op.apply(*flags, value);
                changed |= *flags != after;
                *flags = after;
            }
            Ok(changed.then_some(Edited::Ngp(next)))
        }
    }
}

fn write(file: &sb_navmesh::nav_model::NavmeshFile, mesh: &NavMesh) -> Result<FileChange> {
    let mut document = (*file.document).clone();
    mesh.write(&mut document.objects, file.mesh_id.ok_or_else(invalid)?)?;
    Ok(FileChange { name: file.name.clone(), before: Some(file.document.clone()), after: Some(Arc::new(document)) })
}

pub fn edit_edge(
    source: &Source,
    pick: Hit,
    index: usize,
    blocked: Option<bool>,
    data: Option<u32>,
) -> Result<Option<Edited>> {
    let map = source.modern()?;
    let entry = map.navmeshes().get(pick.face.entry).ok_or_else(invalid)?;
    let file = map.file_of(entry).ok_or_else(invalid)?;
    let mut mesh = file.mesh.clone().ok_or_else(invalid)?;
    let edge = inspect(source, pick)?.edges.into_iter().find(|e| e.index == index && e.user).ok_or_else(invalid)?;
    let mut changed = false;
    if let Some(block) = blocked {
        changed |= edge.blocked != block;
        let flags = &mut mesh.edges[index].flags;
        if block {
            *flags |= edge_flags::BLOCKED
        } else {
            *flags &= !edge_flags::BLOCKED
        }
    }
    if let Some(value) = data {
        let place =
            offset(mesh.edge_data_striding, index).and_then(|i| mesh.edge_data.get_mut(i)).ok_or_else(invalid)?;
        changed |= *place != value as i32;
        *place = value as i32;
    }
    if !changed {
        return Ok(None);
    }
    let mut next = map.clone();
    next.replace_files(&[write(file, &mesh)?])?;
    Ok(Some(Edited::Havok(Box::new(next))))
}
