//! Removing a face from a navmesh, with the links on it. Later faces, edges and vertices move down.

use std::collections::{BTreeSet, HashSet};

use sb_havok::HavokDocument;
use sb_hkgeom::nav::{NavMcp, NavMesh};
use sb_io::{Error, Result};

use super::clearance::{self, ClearanceResult};
use super::cost_graph;
use super::document::OpenMesh;
use super::face_add::{faces_of_edges, refused, reshape_block};
use super::user_edges::{
    self, blocks_match, linked_edges, local, remove_vertex, shift_edge_references, triangle, EdgeMoves,
};
use crate::nav_model::mesh::{edges_of, user_edges_of};
use crate::nav_model::{EditError, EditResult, NO_FACE};

/// A navmesh with a face less.
#[derive(Debug, Clone)]
pub struct RemovedFace {
    pub document: HavokDocument,
    pub face: usize,
    /// How many links went with it
    pub links_removed: usize,
    pub vertices_removed: usize,
    /// How many edges of other faces lead nowhere now
    pub opened: usize,
    pub is_graph_rebuilt: bool,
    pub clearance: ClearanceResult,
    pub edges: EdgeMoves,
}

/// The new place of a face after one was removed, or -1 for that one.
pub fn moved_face(removed: usize, face: i32) -> i32 {
    match face.cmp(&(removed as i32)) {
        std::cmp::Ordering::Less => face,
        std::cmp::Ordering::Equal => -1,
        std::cmp::Ordering::Greater => face - 1,
    }
}

/// Removes a face from a copy of a navmesh file. What names faces and edges must follow, with [`moved_face`] and
/// [`RemovedFace::edges`].
pub fn remove(document: &HavokDocument, face: usize) -> EditResult<RemovedFace> {
    let mut file = OpenMesh::new(document)?.ok_or(refused::FILE)?;
    let old_count = file.mesh.faces.len();
    if face >= old_count {
        return Err(refused::FACE);
    }
    if old_count <= 1 {
        return Err(refused::LAST);
    }
    if !file.has_whole_caches() {
        return Err(refused::CACHE);
    }
    let OpenMesh { mesh, caches, graph, .. } = &mut file;
    let cluster = usize::try_from(mesh.faces[face].cluster_index).ok();
    let is_node_on_face = match graph {
        Some(graph) => {
            let faces = cost_graph::node_faces(graph, mesh)?;
            cluster.and_then(|cluster| *faces.get(cluster)?) == Some(face)
        }
        None => false,
    };

    // Links on the face or to it
    let mut edges = EdgeMoves::default();
    let mut links_removed = 0;
    while let Some(link) = user_edge_of(mesh, face)? {
        let moves = user_edges::remove(mesh, caches, link).map_err(|error| match error {
            EditError::Refused("MAP_Navigation_Link_Error_Cache") => refused::CACHE,
            error => error,
        })?;
        edges = edges.then(moves);
        links_removed += 1;
    }

    let face_of = faces_of_edges(mesh);
    let is_joined = |&(&k, &owner): &(&i32, &usize)| {
        let opposite =
            usize::try_from(k).ok().and_then(|k| mesh.edges.get(k)).and_then(|edge| local(edge.opposite_face));
        owner != face && opposite == Some(face as i32)
    };
    let joined: Vec<_> = face_of.iter().filter(is_joined).map(|(&k, &owner)| (k as usize, owner)).collect();
    let neighbours: BTreeSet<_> = joined.iter().map(|&(_, owner)| owner).collect();
    for &face in neighbours.iter().chain([&face]) {
        if !blocks_match(mesh, caches, face)? {
            return Err(refused::CACHE);
        }
    }

    // The edges of other faces are open now, and out of their blocks
    let linked_before = neighbours.iter().map(|&f| linked_edges(mesh, f)).collect::<Result<Vec<_>>>()?;
    for &(k, _) in &joined {
        (mesh.edges[k].opposite_edge, mesh.edges[k].opposite_face) = (NO_FACE, NO_FACE);
    }
    let block = triangle(linked_edges(mesh, face)?.len()) + 1;
    for cache in caches.iter_mut() {
        for &(k, _) in &joined {
            cache.mcp_data[k] = NavMcp { interpolant: 0, clearance: 0 };
        }
        for (&f, before) in neighbours.iter().zip(&linked_before) {
            reshape_block(cache, f, before, &linked_edges(mesh, f)?);
        }
        let at = cache.face_offsets.remove(face);
        cache.edge_pair_clearances.drain(at as usize..at as usize + block);
        for offset in cache.face_offsets.iter_mut().filter(|offset| **offset != NO_FACE && **offset > at) {
            *offset -= block as u32;
        }
    }

    let own = edges_of(&mesh.faces[face]);
    let places = usize::try_from(own.start).ok().zip(usize::try_from(own.end).ok());
    let places = places.map(|(start, end)| start..end).filter(|own| own.end <= mesh.edges.len() && !own.is_empty());
    let places =
        places.ok_or_else(|| Error::invalid_data(format!("The edges of face {face} are not in the navmesh.")))?;
    let corners: BTreeSet<_> = mesh.edges[places.clone()].iter().map(|edge| edge.a).collect();
    let striding = mesh.edge_data_striding.max(0) as usize;
    if mesh.edge_data.len() >= places.end * striding {
        mesh.edge_data.drain(places.start * striding..places.end * striding);
    }
    mesh.edges.drain(places.clone());
    for cache in caches.iter_mut() {
        cache.mcp_data.drain(places.clone());
    }
    shift_edge_references(mesh, own.end, own.start - own.end);
    edges = edges.then(EdgeMoves::removed(own.collect()));

    mesh.faces.remove(face);
    let striding = mesh.face_data_striding.max(0) as usize;
    if mesh.face_data.len() == old_count * striding {
        mesh.face_data.drain(face * striding..(face + 1) * striding);
    }
    for edge in &mut mesh.edges {
        if local(edge.opposite_face).is_some_and(|opposite| opposite > face as i32) {
            edge.opposite_face -= 1;
        }
    }

    let used: HashSet<_> = mesh.edges.iter().flat_map(|edge| [edge.a, edge.b]).collect();
    let (kept, dropped): (Vec<_>, Vec<_>) = corners.into_iter().partition(|corner| used.contains(corner));
    for &vertex in dropped.iter().rev() {
        remove_vertex(mesh, caches, vertex)?;
    }

    // Nothing moved, but everything near the corners that stay has to be worked out
    let kept = kept.into_iter().map(|v| v - dropped.iter().filter(|&&d| d < v).count() as i32).collect();
    let clearance = clearance::recalculate(mesh, caches, mesh, &kept)?;
    for cache in caches.iter_mut().filter(|cache| cache.uncalculated_faces_lower_bound == old_count as i32) {
        cache.uncalculated_faces_lower_bound -= 1;
    }

    let mut is_graph_rebuilt = false;
    if let Some(graph) = graph {
        is_graph_rebuilt = is_node_on_face || cost_graph::check(graph, mesh)?.is_some();
        if is_graph_rebuilt {
            *graph = cost_graph::rebuild(mesh, cost_graph::CLUSTER_FACES)?;
        }
    }
    Ok(RemovedFace {
        document: file.finish()?,
        face,
        links_removed,
        vertices_removed: dropped.len(),
        opened: joined.len(),
        is_graph_rebuilt,
        clearance,
        edges,
    })
}

/// A user edge on a face, or of another one that leads to it.
fn user_edge_of(mesh: &NavMesh, face: usize) -> Result<Option<i32>> {
    if mesh.faces[face].num_user_edges > 0 {
        return Ok(Some(mesh.faces[face].start_user_edge_index));
    }
    for other in mesh.faces.iter().filter(|other| other.num_user_edges > 0) {
        for k in user_edges_of(other) {
            if local(crate::nav_model::mesh::edge(mesh, k)?.opposite_face) == Some(face as i32) {
                return Ok(Some(k));
            }
        }
    }
    Ok(None)
}
