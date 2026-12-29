use std::collections::{BTreeSet, HashMap, HashSet};

use indexmap::IndexSet;
use sb_havok::HavokDocument;
use sb_hkgeom::nav::{edge_flags, DirectedGraph, NavEdge, NavFace, NavMcp, NavMesh};

use super::{
    cache, points, winding_sum, Change, Corner, BAD_CACHE, BAD_FACE, BAD_FILE, DEGENERATE, EDGE_TAKEN, LAST_FACE,
    MIN_AREA,
};
use crate::nav_model::mesh::{edge, edges_of, user_edges_of};
use crate::nav_model::{edit, tree, EditError, EditResult, NO_FACE};
use crate::nav_rules::user_edges::{self, linked_edges, MeshState};
use crate::nav_rules::{clearance, cost_graph};

/// User link endpoints are not valid corners of a new face.
pub fn face_vertices(mesh: &NavMesh) -> HashSet<usize> {
    mesh.faces
        .iter()
        .flat_map(edges_of)
        .filter_map(|k| mesh.edges.get(k as usize))
        .filter_map(|e| ((e.a as usize) < mesh.vertices.len()).then_some(e.a as usize))
        .collect()
}

fn read(document: &HavokDocument) -> EditResult<(HavokDocument, MeshState)> {
    let copy = edit::reload(document)?;
    if tree::meshes(&copy.objects).next().is_none() {
        return Err(BAD_FILE);
    }
    let state = MeshState::read(&copy)?;
    Ok((copy, state))
}

fn save(mut copy: HavokDocument, mut state: MeshState, change: Change) -> EditResult<(HavokDocument, Change)> {
    if change.graph_rebuilt {
        let id = cost_graph::graph_of(&copy).ok_or(BAD_FILE)?;
        cost_graph::rebuild(&mut state.mesh, cost_graph::CLUSTER_FACES)?.write(&mut copy.objects, id)?;
    }
    let id = state.write(&mut copy)?;
    let trees = tree::trees_of(&copy, id)?;
    if !trees.is_empty() {
        let new = tree::build(&state.mesh)?;
        for tree in trees {
            new.write(&mut copy.objects, tree)?
        }
    }
    Ok((copy, change))
}

type Joins = [Option<(usize, usize)>; 3];

/// Opposite-directed open edges can join. Same-directed edges would put the new triangle over an existing face.
fn find_joins(mesh: &NavMesh, corners: [Corner; 3], connected: impl Fn(usize) -> bool) -> EditResult<Joins> {
    let mut edges = HashMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        for i in edges_of(face) {
            let e = edge(mesh, i)?;
            edges.entry((e.a as usize, e.b as usize)).or_insert((i as usize, f));
        }
    }
    let mut joins = [None; 3];
    for i in 0..3 {
        let (Corner::Existing(a), Corner::Existing(b)) = (corners[i], corners[(i + 1) % 3]) else { continue };
        if edges.contains_key(&(a, b)) {
            return Err(EditError::Refused("MAP_Navigation_Face_Error_Overlap"));
        }
        if let Some(&(k, f)) = edges.get(&(b, a)) {
            if mesh.edges[k].opposite_face != NO_FACE {
                return Err(EDGE_TAKEN);
            }
            if connected(k) {
                return Err(EditError::Refused("MAP_Navigation_Face_Error_Edge_Connected"));
            }
            joins[i] = Some((k, f));
        }
    }
    Ok(joins)
}

fn append_vertices(state: &mut MeshState, corners: [Corner; 3], change: &mut Change) -> [i32; 3] {
    let mesh = &mut state.mesh;
    let w = mesh.vertices.first().map_or(1., |p| p.w);
    corners.map(|corner| match corner {
        Corner::Existing(v) => v as i32,
        Corner::New(p) => {
            let index = mesh.vertices.len() as i32;
            mesh.vertices.push(p.extend(w));
            change.new_vertices += 1;
            for cache in &mut state.caches {
                cache.vertex_clearances.push(0)
            }
            mesh.aabb.min = mesh.aabb.min.xyz().min(p).extend(mesh.aabb.min.w);
            mesh.aabb.max = mesh.aabb.max.xyz().max(p).extend(mesh.aabb.max.w);
            index
        }
    })
}

fn insert_face(state: &mut MeshState, first: usize, v: [i32; 3], data_from: Option<usize>) -> EditResult<()> {
    let mesh = &mut state.mesh;
    user_edges::shift_edges(mesh, first as i32, 3);
    mesh.edges.splice(
        first..first,
        (0..3).map(|k| NavEdge {
            a: v[k],
            b: v[(k + 1) % 3],
            opposite_edge: NO_FACE,
            opposite_face: NO_FACE,
            flags: edge_flags::ORIGINAL,
            ..Default::default()
        }),
    );
    let stride = mesh.edge_data_striding.max(0) as usize;
    if stride > 0 && first * stride <= mesh.edge_data.len() {
        if first == 0 && stride > mesh.edge_data.len().max(64) {
            return Err(BAD_FILE);
        }
        mesh.edge_data.splice(first * stride..first * stride, std::iter::repeat_n(0, 3 * stride));
    }
    for cache in &mut state.caches {
        cache.mcp_data.splice(first..first, std::iter::repeat_n(NavMcp::default(), 3));
    }
    let stride = mesh.face_data_striding.max(0) as usize;
    if stride > 0 && mesh.face_data.len() == mesh.faces.len() * stride {
        if mesh.faces.is_empty() && stride > 64 {
            return Err(BAD_FILE);
        }
        if let Some(f) = data_from {
            mesh.face_data.extend_from_within(f * stride..(f + 1) * stride);
        } else {
            mesh.face_data.resize(mesh.face_data.len() + stride, 0);
        }
    }
    let template = data_from.map(|i| &mesh.faces[i]).or_else(|| mesh.faces.last());
    mesh.faces.push(NavFace {
        start_edge_index: first as i32,
        num_edges: 3,
        start_user_edge_index: -1,
        num_user_edges: 0,
        cluster_index: template.map_or(-1, |f| f.cluster_index),
        padding: template.map_or(0, |f| f.padding),
    });
    Ok(())
}

/// Append a face at the end of the ordinary edges, before any user links.
pub fn add(
    document: &HavokDocument,
    corners: [Corner; 3],
    connected: impl Fn(usize) -> bool,
) -> EditResult<(HavokDocument, Change)> {
    let (copy, mut state) = read(document)?;
    let first = user_edges::original_edge_count(&state.mesh);
    if first > state.mesh.edges.len() {
        return Err(BAD_FILE);
    }
    let vertices = face_vertices(&state.mesh);
    let winding = winding_sum(points(&corners, |v| vertices.contains(&v).then(|| state.mesh.vertices[v].xyz()))?);
    if winding.abs() / 2. < f64::from(MIN_AREA) {
        return Err(DEGENERATE);
    }
    let order = if winding < 0. { [0, 1, 2] } else { [0, 2, 1] };
    let joins = find_joins(&state.mesh, order.map(|i| corners[i]), connected)?;
    let neighbours: Vec<_> = joins.iter().flatten().map(|&(_, f)| f).collect::<IndexSet<_>>().into_iter().collect();
    cache::check_dimensions(&state)?;
    let face = state.mesh.faces.len();
    let mut change =
        Change { face, first_edge: Some(first), data_from: neighbours.first().copied(), ..Default::default() };
    let vertices = append_vertices(&mut state, corners, &mut change);
    insert_face(&mut state, first, order.map(|i| vertices[i]), change.data_from)?;
    // User edges have shifted, so snapshot the linked edge lists only after inserting the ordinary edges.
    let before = cache::before(&state, &neighbours)?;
    let mesh = &mut state.mesh;
    for (k, join) in joins.iter().enumerate() {
        let Some(&(other, f)) = join.as_ref() else { continue };
        mesh.edges[first + k].opposite_edge = other as u32;
        mesh.edges[first + k].opposite_face = f as u32;
        mesh.edges[other].opposite_edge = (first + k) as u32;
        mesh.edges[other].opposite_face = face as u32;
        change.joined += 1;
    }
    if !state.caches.is_empty() {
        let pairs = user_edges::triangle(linked_edges(mesh, face)?.len());
        for c in &mut state.caches {
            cache::reshape(c, mesh, &before)?;
            cache::append(c, pairs);
            if c.uncalculated_faces_lower_bound == face as i32 {
                c.uncalculated_faces_lower_bound += 1
            }
        }
        let positions: Vec<_> = mesh.vertices.iter().map(|p| p.xyz()).collect();
        change.clearance = clearance::recalculate(mesh, &mut state.caches, &positions, &HashSet::from(vertices))?;
        let joined: HashSet<_> = joins.iter().flatten().map(|&(e, _)| e).collect();
        for c in &mut state.caches {
            cache::write_pairs(c, mesh, face, None)?;
            for &f in &neighbours {
                cache::write_pairs(c, mesh, f, Some(&joined))?
            }
        }
    }
    if cost_graph::graph_of(&copy).is_some() {
        let clusters: HashSet<_> =
            neighbours.iter().map(|&f| mesh.faces[f].cluster_index).filter(|&c| c >= 0).collect();
        if clusters.len() == 1 {
            if let Some(&cluster) = clusters.iter().next() {
                mesh.faces[face].cluster_index = cluster
            }
        } else {
            change.graph_rebuilt = true;
        }
    }
    save(copy, state, change)
}

fn user_edge_of(mesh: &NavMesh, face: usize) -> EditResult<Option<usize>> {
    let f = &mesh.faces[face];
    if f.num_user_edges > 0 {
        return Ok(Some(f.start_user_edge_index as usize));
    }
    for k in mesh.faces.iter().flat_map(user_edges_of) {
        let other = edge(mesh, k)?.opposite_face;
        if other >> 22 == 0 && other as usize == face {
            return Ok(Some(k as usize));
        }
    }
    Ok(None)
}

/// Disconnect neighbours before deleting edges, while the old indices still address their cache data.
fn open_edges(state: &mut MeshState, face: usize) -> EditResult<usize> {
    let mut joined = Vec::new();
    let mut neighbours = Vec::new();
    for (i, f) in state.mesh.faces.iter().enumerate() {
        if i == face {
            continue;
        }
        for k in edges_of(f) {
            let other = edge(&state.mesh, k)?.opposite_face;
            if other >> 22 == 0 && other as usize == face {
                joined.push(k as usize);
                if neighbours.last() != Some(&i) {
                    neighbours.push(i)
                }
            }
        }
    }
    if !state.blocks_match(face)? {
        return Err(BAD_CACHE);
    }
    let before = cache::before(state, &neighbours)?;
    for &k in &joined {
        state.mesh.edges[k].opposite_edge = NO_FACE;
        state.mesh.edges[k].opposite_face = NO_FACE;
        for c in &mut state.caches {
            c.mcp_data[k] = NavMcp::default()
        }
    }
    let size = user_edges::triangle(linked_edges(&state.mesh, face)?.len()) + 1;
    for c in &mut state.caches {
        cache::reshape(c, &state.mesh, &before)?;
        cache::remove(c, face, size)?;
    }
    Ok(joined.len())
}

fn erase(state: &mut MeshState, change: &mut Change) -> EditResult<()> {
    let mesh = &mut state.mesh;
    let old_count = mesh.faces.len();
    let face = change.face;
    let range = edges_of(&mesh.faces[face]);
    if range.start < 0 || range.end < range.start || range.end as usize > mesh.edges.len() {
        return Err(BAD_FILE);
    }
    change.removed_edges = Some(range.clone());
    let (start, end) = (range.start as usize, range.end as usize);
    let corners: BTreeSet<_> = mesh.edges.drain(start..end).map(|e| e.a).collect();
    let stride = mesh.edge_data_striding.max(0) as usize;
    if stride > 0 && mesh.edge_data.len() >= end * stride {
        mesh.edge_data.drain(start * stride..end * stride);
    }
    for c in &mut state.caches {
        c.mcp_data.drain(start..end);
    }
    user_edges::shift_edges(mesh, range.end, range.start - range.end);
    mesh.faces.remove(face);
    let stride = mesh.face_data_striding.max(0) as usize;
    if stride > 0 && mesh.face_data.len() == old_count * stride {
        mesh.face_data.drain(face * stride..(face + 1) * stride);
    }
    for e in &mut mesh.edges {
        if e.opposite_face >> 22 == 0 && e.opposite_face > face as u32 {
            e.opposite_face -= 1
        }
    }
    let used: HashSet<_> = mesh.edges.iter().flat_map(|e| [e.a, e.b]).collect();
    let dropped: Vec<_> = corners.iter().copied().filter(|v| !used.contains(v)).collect();
    for &v in dropped.iter().rev() {
        user_edges::remove_vertex(state, v as usize)?
    }
    change.vertices_removed = dropped.len();
    if !state.caches.is_empty() {
        let kept = corners
            .iter()
            .filter(|v| used.contains(v))
            .map(|&v| v - dropped.partition_point(|&d| d < v) as i32)
            .collect();
        let positions: Vec<_> = state.mesh.vertices.iter().map(|p| p.xyz()).collect();
        change.clearance = clearance::recalculate(&state.mesh, &mut state.caches, &positions, &kept)?;
        for c in &mut state.caches {
            if c.uncalculated_faces_lower_bound == old_count as i32 {
                c.uncalculated_faces_lower_bound -= 1
            }
        }
    }
    Ok(())
}

pub fn remove(document: &HavokDocument, face: usize) -> EditResult<(HavokDocument, Change)> {
    let (copy, mut state) = read(document)?;
    let mut change = Change { face, removed_face: true, ..Default::default() };
    let cluster = state.mesh.faces.get(face).ok_or(BAD_FACE)?.cluster_index;
    if state.mesh.faces.len() <= 1 {
        return Err(LAST_FACE);
    }
    cache::check_dimensions(&state)?;
    let graph = cost_graph::graph_of(&copy).map(|id| DirectedGraph::read(&copy.objects, id)).transpose()?;
    let mut node_on_face = false;
    if let Some(graph) = &graph {
        let nodes = cost_graph::node_faces(graph, &state.mesh, None)?;
        node_on_face = nodes.get(cluster as usize) == Some(&Some(face));
    }
    while let Some(k) = user_edge_of(&state.mesh, face)? {
        let removed = user_edges::remove_in_place(&mut state, k).map_err(|err| match err {
            EditError::Refused("MAP_Navigation_Link_Error_Cache") => BAD_CACHE,
            e => e,
        })?;
        change.links.push(removed);
    }
    change.opened = open_edges(&mut state, face)?;
    erase(&mut state, &mut change)?;
    if let Some(graph) = &graph {
        change.graph_rebuilt = node_on_face || cost_graph::check(graph, &state.mesh)?.is_some();
    }
    save(copy, state, change)
}
