//! Adding a triangle to a navmesh. No face and no vertex gets another number; only user edges, which come last, move up.

use std::collections::{BTreeMap, HashMap, HashSet};

use sb_havok::HavokDocument;
use sb_hkgeom::nav::{edge_flags, ClearanceCache, NavEdge, NavFace, NavMcp, NavMesh};
use sb_io::{Result, Vector3};

use super::clearance::{self, ClearanceResult};
use super::cost_graph;
use super::document::OpenMesh;
use super::user_edges::{
    block_end, blocks_match, linked_edges, original_edge_count, shift_edge_references, triangle, EdgeMoves,
};
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::{EditResult, NavMeshExt, NO_FACE};

/// The smallest triangle that can be added, in square metres seen from above.
pub const MIN_AREA: f32 = 1e-3;

/// A corner of a new face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FaceCorner {
    /// A vertex that faces have already
    Existing(usize),
    New(Vector3),
}

impl FaceCorner {
    pub fn existing(self) -> Option<usize> {
        match self {
            Self::Existing(vertex) => Some(vertex),
            Self::New(_) => None,
        }
    }
}

/// A navmesh with one more face.
#[derive(Debug, Clone)]
pub struct AddedFace {
    pub document: HavokDocument,
    pub face: usize,
    /// How many edges it shares with other faces
    pub joined: usize,
    pub new_vertices: usize,
    /// The face that its data is from; without one the data is 0
    pub data_from: Option<usize>,
    pub is_graph_rebuilt: bool,
    pub clearance: ClearanceResult,
    /// Its first edge. The next two are its others
    pub first_edge: i32,
    pub edges: EdgeMoves,
}

/// Why a face can't be added or removed.
pub(crate) mod refused {
    use crate::nav_model::EditError;

    macro_rules! texts {
        ($($name:ident = $text:literal),* $(,)?) => {
            $(pub const $name: EditError = EditError::Refused(concat!("MAP_Navigation_Face_Error_", $text));)*
        };
    }
    texts!(
        FILE = "File",
        VERTEX = "Vertex",
        DEGENERATE = "Degenerate",
        OVERLAP = "Overlap",
        EDGE_TAKEN = "Edge_Taken",
        EDGE_CONNECTED = "Edge_Connected",
        CACHE = "Cache",
        FACE = "Face",
        LAST = "Last",
        MCG = "Mcg",
    );
}

/// The vertices that faces have, which a new face can use.
pub fn face_vertices(mesh: &NavMesh) -> HashSet<i32> {
    let edges = mesh.faces.iter().flat_map(edges_of);
    edges.filter_map(|k| Some(mesh.edges.get(usize::try_from(k).ok()?)?.a)).collect()
}

/// Twice the area of a triangle seen from above. Below 0 for the way round that faces have.
pub fn winding([a, b, c]: [Vector3; 3]) -> f64 {
    let cross = |p: Vector3, q: Vector3| f64::from(p.x) * f64::from(q.z) - f64::from(q.x) * f64::from(p.z);
    cross(a, b) + cross(b, c) + cross(c, a)
}

/// Whether two corners are the same.
pub(crate) fn has_equal_corners(corners: &[FaceCorner; 3], points: &[Vector3; 3]) -> bool {
    [(0, 1), (0, 2), (1, 2)].into_iter().any(|(i, j)| {
        corners[i].existing().is_some_and(|vertex| corners[j].existing() == Some(vertex))
            || points[i].distance_squared(points[j]) < 1e-8
    })
}

/// Adds a face to a copy of a navmesh file. `is_connected` tells the open edges that a connection of the map leads over.
pub fn add(
    document: &HavokDocument,
    corners: &[FaceCorner; 3],
    is_connected: &dyn Fn(i32) -> bool,
) -> EditResult<AddedFace> {
    let mut file = OpenMesh::new(document)?.ok_or(refused::FILE)?;
    let mesh = &mut file.mesh;
    let original = original_edge_count(mesh);
    let at = usize::try_from(original).ok().filter(|&at| at <= mesh.edges.len()).ok_or(refused::FILE)?;

    let known = face_vertices(mesh);
    let mut points = [Vector3::ZERO; 3];
    for (point, corner) in points.iter_mut().zip(corners) {
        *point = match *corner {
            FaceCorner::New(point) => point,
            FaceCorner::Existing(vertex) if known.contains(&(vertex as i32)) => {
                mesh.vertex(vertex as i32).map_err(|_| refused::VERTEX)?
            }
            FaceCorner::Existing(_) => return Err(refused::VERTEX),
        };
    }
    let winding = winding(points);
    if has_equal_corners(corners, &points) || winding.abs() / 2.0 < f64::from(MIN_AREA) {
        return Err(refused::DEGENERATE);
    }
    let order = if winding < 0.0 { [0, 1, 2] } else { [0, 2, 1] };
    let sides = [0, 1, 2].map(|k| [order[k], order[(k + 1) % 3]]);

    // The open edges that it closes, which run the other way
    let mut by_ends = HashMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        for k in edges_of(face) {
            let edge = edge(mesh, k)?;
            by_ends.entry((edge.a, edge.b)).or_insert((k, f));
        }
    }
    // The last face that an edge is of, as faces can share edges in a damaged file
    let face_of_edge = faces_of_edges(mesh);
    let mut joins = [None; 3];
    for (join, side) in joins.iter_mut().zip(sides) {
        let [Some(a), Some(b)] = side.map(|k| corners[k].existing()) else { continue };
        let (a, b) = (a as i32, b as i32);
        if by_ends.contains_key(&(a, b)) {
            return Err(refused::OVERLAP);
        }
        let Some(&(k, _)) = by_ends.get(&(b, a)) else { continue };
        if edge(mesh, k)?.opposite_face != NO_FACE {
            return Err(refused::EDGE_TAKEN);
        }
        if is_connected(k) {
            return Err(refused::EDGE_CONNECTED);
        }
        *join = Some((k, face_of_edge[&k]));
    }
    let mut neighbours = Vec::new();
    for (_, face) in joins.into_iter().flatten() {
        if !neighbours.contains(&face) {
            neighbours.push(face);
        }
    }

    if !file.has_whole_caches() {
        return Err(refused::CACHE);
    }
    let OpenMesh { mesh, caches, graph, .. } = &mut file;
    for &face in &neighbours {
        if !blocks_match(mesh, caches, face)? {
            return Err(refused::CACHE);
        }
    }

    let new_face = mesh.faces.len();
    let data_from = neighbours.first().copied();
    let w = mesh.vertices.first().map_or(1.0, |vertex| vertex.w);
    let mut new_vertices = 0;
    let vertices = corners.map(|corner| match corner {
        FaceCorner::Existing(vertex) => vertex as i32,
        FaceCorner::New(point) => {
            new_vertices += 1;
            mesh.vertices.push(point.extend(w));
            caches.iter_mut().for_each(|cache| cache.vertex_clearances.push(0));
            let (min, max) = (mesh.aabb.min, mesh.aabb.max);
            mesh.aabb.min = min.xyz().min(point).extend(min.w);
            mesh.aabb.max = max.xyz().max(point).extend(max.w);
            mesh.vertices.len() as i32 - 1
        }
    });

    // Its edges come after the other faces', before the user edges
    shift_edge_references(mesh, original, 3);
    let new_edge = |[a, b]: [usize; 2]| NavEdge {
        a: vertices[a],
        b: vertices[b],
        opposite_edge: NO_FACE,
        opposite_face: NO_FACE,
        flags: edge_flags::ORIGINAL,
        ..NavEdge::default()
    };
    mesh.edges.splice(at..at, sides.map(new_edge));
    let striding = mesh.edge_data_striding.max(0) as usize;
    if mesh.edge_data.len() >= at * striding {
        mesh.edge_data.splice(at * striding..at * striding, vec![0; 3 * striding]);
    }
    for cache in caches.iter_mut() {
        cache.mcp_data.splice(at..at, vec![NavMcp { interpolant: 0, clearance: 0 }; 3]);
    }

    let like = data_from.map_or(mesh.faces.last(), |face| mesh.faces.get(face));
    let face = NavFace {
        start_edge_index: original,
        num_edges: 3,
        start_user_edge_index: -1,
        num_user_edges: 0,
        cluster_index: like.map_or(-1, |face| face.cluster_index),
        padding: like.map_or(0, |face| face.padding),
    };
    mesh.faces.push(face);
    let striding = mesh.face_data_striding.max(0) as usize;
    if striding > 0 && mesh.face_data.len() == new_face * striding {
        let data = data_from.map_or_else(|| vec![0; striding], |f| mesh.face_data[f * striding..][..striding].to_vec());
        mesh.face_data.extend(data);
    }

    let linked_before = neighbours.iter().map(|&f| linked_edges(mesh, f)).collect::<Result<Vec<_>>>()?;
    for (i, join) in joins.into_iter().enumerate() {
        let Some((theirs, face)) = join else { continue };
        let mine = original + i as i32;
        let new = &mut mesh.edges[mine as usize];
        (new.opposite_edge, new.opposite_face) = (theirs as u32, face as u32);
        let old = &mut mesh.edges[theirs as usize];
        (old.opposite_edge, old.opposite_face) = (mine as u32, new_face as u32);
    }
    let new_linked = linked_edges(mesh, new_face)?;
    for cache in caches.iter_mut() {
        for (&f, before) in neighbours.iter().zip(&linked_before) {
            reshape_block(cache, f, before, &linked_edges(mesh, f)?);
        }
        add_block(cache, triangle(new_linked.len()));
        if cache.uncalculated_faces_lower_bound == new_face as i32 {
            cache.uncalculated_faces_lower_bound += 1;
        }
    }

    // Nothing moved, but everything near the new corners has to be worked out
    let clearance = clearance::recalculate(mesh, caches, mesh, &vertices.into_iter().collect())?;
    let joined: HashSet<_> = joins.into_iter().flatten().map(|(edge, _)| edge).collect();
    for cache in caches.iter_mut() {
        write_pairs(cache, new_face, &new_linked, None);
        for &f in &neighbours {
            write_pairs(cache, f, &linked_edges(mesh, f)?, Some(&joined));
        }
    }

    // In the part of the graph that its neighbours are in, if they agree
    let mut is_graph_rebuilt = false;
    if let Some(graph) = graph {
        let clusters = neighbours.iter().map(|&f| mesh.faces[f].cluster_index).filter(|&cluster| cluster >= 0);
        let mut clusters: Vec<_> = clusters.collect();
        clusters.sort_unstable();
        clusters.dedup();
        if let [cluster] = clusters[..] {
            mesh.faces[new_face].cluster_index = cluster;
        } else {
            *graph = cost_graph::rebuild(mesh, cost_graph::CLUSTER_FACES)?;
            is_graph_rebuilt = true;
        }
    }
    Ok(AddedFace {
        document: file.finish()?,
        face: new_face,
        joined: joined.len(),
        new_vertices,
        data_from,
        is_graph_rebuilt,
        clearance,
        first_edge: original,
        edges: EdgeMoves::added((original..original + 3).collect()),
    })
}

/// The face that each edge is of, without user edges.
pub(crate) fn faces_of_edges(mesh: &NavMesh) -> BTreeMap<i32, usize> {
    mesh.faces.iter().enumerate().flat_map(|(f, face)| edges_of(face).map(move |k| (k, f))).collect()
}

/// Gives a face's block the pairs of its linked edges after a change. Pairs with a new edge are 0.
pub(crate) fn reshape_block(cache: &mut ClearanceCache, face: usize, before: &[i32], after: &[i32]) {
    let start = cache.face_offsets[face] as usize;
    let block = start..start + triangle(before.len());
    let places: Vec<_> = after.iter().map(|edge| before.iter().position(|other| other == edge)).collect();
    let old = &cache.edge_pair_clearances[block.clone()];
    let mut pairs = Vec::with_capacity(triangle(after.len()));
    for (j, &second) in places.iter().enumerate() {
        pairs.extend(places[..j].iter().map(|&first| match (first, second) {
            (Some(i), Some(j)) => old[triangle(i.max(j)) + i.min(j)],
            _ => 0,
        }));
    }
    let growth = pairs.len() as i64 - block.len() as i64;
    cache.edge_pair_clearances.splice(block, pairs);
    for offset in cache.face_offsets[face + 1..].iter_mut().filter(|offset| **offset != NO_FACE) {
        *offset = (i64::from(*offset) + growth) as u32;
    }
}

/// Adds the block of a new last face, after the block that is last in the list.
fn add_block(cache: &mut ClearanceCache, pairs: usize) {
    let last = cache.face_offsets.iter().filter(|&&offset| offset != NO_FACE).max();
    let at = last.and_then(|&last| block_end(cache, last as usize)).unwrap_or(cache.edge_pair_clearances.len());
    let block = (0..=pairs).map(|i| if i == pairs { 0xFF } else { 0 });
    cache.edge_pair_clearances.splice(at..at, block);
    cache.face_offsets.push(at as u32);
}

/// Writes the pairs of a face, or only those with some edges, from what its edges have.
fn write_pairs(cache: &mut ClearanceCache, face: usize, linked: &[i32], only: Option<&HashSet<i32>>) {
    let start = cache.face_offsets[face] as usize;
    for (j, second) in linked.iter().enumerate() {
        for (i, first) in linked[..j].iter().enumerate() {
            if only.is_none_or(|only| only.contains(first) || only.contains(second)) {
                let [a, b] = [first, second].map(|&edge| cache.mcp_data[edge as usize].clearance);
                cache.edge_pair_clearances[start + triangle(j) + i] = a.min(b);
            }
        }
    }
}
