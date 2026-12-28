//! Add a new triangle or remove a face. Apply the surface edit, graph changes, references
//! and bounds as one history step. Every entry that aliases an edited file is updated.
use super::{
    data::{stale, Body, Edited, Source},
    display::{point, xyz, Face},
    operation,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Vector3;
use sb_navmesh::{
    nav_faces::{self, Change, Corner},
    nav_model::{connections, edit, remap_navmesh, FileChange, NavigationMap},
    nav_nvm::{self, NvmMap},
    nav_rules::user_edges,
};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

#[derive(Clone, Copy, Serialize, Deserialize, TS)]
pub struct FaceCorner {
    pub vertex: Option<usize>,
    pub position: [f32; 3],
}

#[derive(Clone, Serialize, TS)]
pub struct Triangle {
    pub entry: usize,
    pub corners: Vec<FaceCorner>,
}

#[derive(Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum Topology {
    Place { entry: usize, corner: FaceCorner },
    Back,
    Clear,
    Remove { face: Face },
}

impl Triangle {
    pub fn push(
        draft: &mut Option<Self>,
        source: &Source,
        entry: usize,
        mut corner: FaceCorner,
    ) -> Result<Option<[Corner; 3]>> {
        if source.face_count(entry) == 0 {
            return Err(stale());
        }
        if let Some(vertex) = corner.vertex {
            let local = match &source.body {
                Body::Havok(s) => {
                    let map = s.data();
                    let mesh = map.navmeshes().get(entry).and_then(|e| map.mesh_of(e)).ok_or_else(stale)?;
                    if !nav_faces::face_vertices(mesh).contains(&vertex) {
                        return Err(stale());
                    }
                    mesh.vertices.get(vertex).ok_or_else(stale)?.xyz()
                }
                Body::Nvm(_, m) => *m.nvm(entry).and_then(|nvm| nvm.vertices.get(vertex)).ok_or_else(stale)?,
                Body::Ngp(..) => return Err(stale()),
            };
            corner.position = xyz(local.transform(&source.entry_world(entry)));
        }
        point(corner.position)?;
        let draft = draft.get_or_insert_with(|| Self { entry, corners: Vec::new() });
        if draft.entry != entry || draft.corners.len() >= 3 {
            return Err(stale());
        }
        draft.corners.push(corner);
        if draft.corners.len() < 3 {
            return Ok(None);
        }
        let inverse = source.entry_world(entry).invert().ok_or_else(|| AppError::invalid("Invalid mesh placement"))?;
        let mut corners = [Corner::New(Vector3::ZERO); 3];
        for (dest, c) in corners.iter_mut().zip(&draft.corners) {
            *dest = match c.vertex {
                Some(v) => Corner::Existing(v),
                None => Corner::New(point(xyz(point(c.position)?.transform(&inverse)))?),
            };
        }
        Ok(Some(corners))
    }
}

pub enum Edit {
    Add([Corner; 3]),
    Remove(usize),
}

fn related(map: &NavigationMap, entry: usize) -> Result<Vec<(usize, i32)>> {
    let name = map.file_name_of(map.navmeshes().get(entry).ok_or_else(stale)?);
    Ok(map
        .navmeshes()
        .iter()
        .enumerate()
        .filter_map(|(i, e)| map.file_name_of(e).eq_ignore_ascii_case(&name).then_some((i, e.name_id)))
        .collect())
}

fn connected_edges(map: &NavigationMap, aliases: &[(usize, i32)]) -> HashSet<usize> {
    let names: HashSet<_> = aliases.iter().map(|(_, name)| *name).collect();
    let mut edges = HashSet::new();
    for view in connections(map) {
        let file = view.nvc.map(|i| &map.nvcs[i]);
        if names.contains(&view.main_name_id) && file.is_none_or(|f| f.map_a() == map.map_id) {
            edges.insert(view.connection.edge_index as usize);
        }
        if names.contains(&view.target_name_id) && file.is_none_or(|f| f.map_b() == map.map_id) {
            edges.insert(view.connection.opposite_edge_index as usize);
        }
    }
    edges
}

fn havok(
    cx: &TaskContext,
    map: &NavigationMap,
    entry: usize,
    action: &Edit,
) -> Result<(Edited, String, Change, usize)> {
    let aliases = related(map, entry)?;
    let file = map.file_of(&map.navmeshes()[entry]).ok_or_else(stale)?;
    let (document, change) = match action {
        Edit::Add(corners) => {
            let connected = connected_edges(map, &aliases);
            operation(cx, nav_faces::add(&file.document, *corners, |i| connected.contains(&i)))?
        }
        Edit::Remove(face) => operation(cx, nav_faces::remove(&file.document, *face))?,
    };
    let mut next = map.clone();
    let name = file.name.clone();
    next.replace_files(&[FileChange {
        name: name.clone(),
        before: Some(file.document.clone()),
        after: Some(Arc::new(document)),
    }])?;
    let faces = i32::try_from(next.files[&name].face_count()).map_err(|_| AppError::invalid("Too many faces"))?;
    let mut dropped = 0;
    let mut visited = HashSet::new();
    for (i, id) in aliases {
        next.nva.navmeshes.as_mut().ok_or_else(stale)?.entries[i].face_count = faces;
        let shift =
            change.first_edge.is_none_or(|start| user_edges::connections_name_edges_from(map, id, start as i32));
        if shift && visited.insert(id) {
            let changed = remap_navmesh(&mut next, id, &|face| change.face_map(face), &|edge| change.edge_map(edge));
            dropped += changed.dropped;
        }
    }
    edit::recompute_face_data_index(&mut next.nva, next.profile);
    Ok((Edited::Havok(Box::new(next)), name, change, dropped))
}

fn nvm(cx: &TaskContext, map: &NvmMap, entry: usize, action: &Edit) -> Result<(Edited, String, Change, usize)> {
    let name = map.rooms.get(entry).and_then(|r| r.file.as_ref()).ok_or_else(stale)?;
    let before = map.nvm(entry).ok_or_else(stale)?;
    let mut next = map.clone();
    let (after, change) = match action {
        Edit::Add(corners) => operation(cx, nav_faces::add_nvm(before, *corners))?,
        Edit::Remove(face) => {
            let (after, mcg, change) = operation(cx, nav_faces::remove_nvm(map, entry, *face))?;
            next.mcg = mcg;
            (after, change)
        }
    };
    if let Some(mcp) = &map.mcp {
        let rooms = map.rooms.iter().enumerate().filter(|(_, room)| room.file.as_ref() == Some(name));
        next.mcp = Some(nav_nvm::with_room_boxes(map, mcp, rooms.map(|(i, _)| (i, before, &after))));
    }
    next.files.insert(name.clone(), after);
    Ok((Edited::Nvm(Box::new(next)), name.clone(), change, 0))
}

pub fn apply(cx: &TaskContext, source: &Source, entry: usize, action: Edit) -> Result<(Edited, String)> {
    if source.face_count(entry) == 0 {
        return Err(stale());
    }
    let (edited, name, change, dropped) = match &source.body {
        Body::Havok(s) => havok(cx, s.data(), entry, &action)?,
        Body::Nvm(_, v) => nvm(cx, v, entry, &action)?,
        Body::Ngp(..) => return Err(stale()),
    };
    let text = cx.shared().get::<Localization>();
    let message = match action {
        Edit::Add(_) => text.format(
            if change.graph_rebuilt { "MAP_Navigation_Face_Added_Graph" } else { "MAP_Navigation_Face_Added" },
            &[&name, &change.face, &change.joined, &change.new_vertices],
        ),
        Edit::Remove(face) => text.format(
            if change.graph_rebuilt { "MAP_Navigation_Face_Removed_Graph" } else { "MAP_Navigation_Face_Removed" },
            &[&name, &face, &change.links_removed(), &change.opened, &change.vertices_removed, &dropped],
        ),
    };
    Ok((edited, message))
}
