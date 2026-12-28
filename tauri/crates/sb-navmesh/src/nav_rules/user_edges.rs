//! User edges: the links between faces that characters jump, climb or drop along.
//!
//! How the game's files hold them:
//!
//! - After all other edges. Those of a face are one range.
//! - Each with two vertices of its own after the other vertices, inside of the face.
//! - In pairs: one on face A that points at face B and one on B that points back, each naming the other as its opposite
//!   edge. The one of a link that can't be used that way is blocked.
//! - In each clearance cache with an entry for the edge and for its vertices (0xFF), and in the block of its face. A block
//!   has the clearance of every two linked edges of the face, those with an opposite face, by column: (1, 0), (2, 0),
//!   (2, 1), (3, 0) and so on, then 0xFF.

use std::collections::BTreeSet;

use sb_hkgeom::nav::{edge_flags, ClearanceCache, NavEdge, NavFace, NavMcp, NavMesh};
use sb_io::{Result, Vector3};

use crate::nav_model::mesh::{edge, edges_of, user_edges_of};
use crate::nav_model::{connections, EditError, EditResult, NavigationMap, NO_FACE};

/// The clearance of a new link.
pub const DEFAULT_CLEARANCE: u8 = 0xFE;
/// The edge data of a new link.
pub const DEFAULT_EDGE_DATA: i32 = 0x2;
/// Half the length of a new user edge, in metres.
pub const HALF_WIDTH: f32 = 0.25;

/// A link to add.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UserEdgeLink {
    pub from_face: usize,
    pub from: Vector3,
    pub to_face: usize,
    pub to: Vector3,
    /// Whether it can be used from both sides
    pub is_bidirectional: bool,
    pub edge_data: i32,
    pub clearance: u8,
}

/// Where the edges of a mesh are after an edit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EdgeMoves(Vec<EdgeStep>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum EdgeStep {
    /// The new places of added edges, sorted
    Added(Vec<i32>),
    /// The old places of removed edges, sorted
    Removed(Vec<i32>),
}

impl EdgeMoves {
    /// The new place of an old edge, or -1 for a removed one.
    pub fn map(&self, edge: i32) -> i32 {
        self.0.iter().fold(edge, |edge, step| match step {
            _ if edge < 0 => -1,
            EdgeStep::Added(added) => added.iter().fold(edge, |edge, &added| edge + i32::from(edge >= added)),
            EdgeStep::Removed(removed) if removed.contains(&edge) => -1,
            EdgeStep::Removed(removed) => edge - removed.iter().filter(|&&removed| removed < edge).count() as i32,
        })
    }

    pub(crate) fn added(places: Vec<i32>) -> Self {
        Self(vec![EdgeStep::Added(places)])
    }

    pub(crate) fn removed(places: Vec<i32>) -> Self {
        Self(vec![EdgeStep::Removed(places)])
    }

    /// These moves, and then others.
    pub(crate) fn then(mut self, next: Self) -> Self {
        self.0.extend(next.0);
        self
    }
}

/// Whether an edge is one of a face's, user edges included.
pub(crate) fn has_edge(face: &NavFace, edge: i32) -> bool {
    edges_of(face).contains(&edge) || (face.num_user_edges > 0 && user_edges_of(face).contains(&edge))
}

/// How many entries a block has for some linked edges, without the mark at its end.
pub(crate) fn triangle(linked: usize) -> usize {
    linked * linked.saturating_sub(1) / 2
}

/// Whether a connection of the map names an edge of a navmesh from a number on. Those can't be renumbered in the files
/// of a map that isn't open.
pub fn connections_name_edges_from(map: &NavigationMap, name_id: i32, first: i32) -> bool {
    connections(map).any(|view| {
        let nvc = view.nvc.map(|i| &map.nvcs[i]);
        let is_here = |id: &str| id == map.map_id;
        (nvc.is_none_or(|nvc| is_here(nvc.map_a()))
            && view.main_name_id == name_id
            && view.connection.edge_index >= first)
            || (nvc.is_none_or(|nvc| is_here(nvc.map_b()))
                && view.target_name_id == name_id
                && view.connection.opposite_edge_index >= first)
    })
}

/// How many edges are not user edges.
pub fn original_edge_count(mesh: &NavMesh) -> i32 {
    mesh.faces.iter().map(|face| i32::from(face.num_edges)).sum()
}

/// The edges of a face that lead to another face, user edges last.
pub fn linked_edges(mesh: &NavMesh, face: usize) -> Result<Vec<i32>> {
    let face = &mesh.faces[face];
    let user_edges = if face.num_user_edges > 0 { user_edges_of(face) } else { 0..0 };
    let mut linked = Vec::new();
    for k in edges_of(face).chain(user_edges) {
        if edge(mesh, k)?.opposite_face != NO_FACE {
            linked.push(k);
        }
    }
    Ok(linked)
}

/// The size of a face's block, with the mark at its end.
fn block_size(cache: &ClearanceCache, face: usize) -> Option<usize> {
    let start = *cache.face_offsets.get(face).filter(|&&start| start != NO_FACE)? as usize;
    let end = match cache.face_offsets.get(face + 1) {
        Some(&end) => end as usize,
        None => block_end(cache, start)?,
    };
    end.checked_sub(start)
}

/// Where the last block of a cache ends.
pub(crate) fn block_end(cache: &ClearanceCache, start: usize) -> Option<usize> {
    let block = cache.edge_pair_clearances.get(start..)?;
    Some(start + block.iter().position(|&clearance| clearance == 0xFF).map_or(block.len(), |mark| mark + 1))
}

/// Whether the blocks of a face have the size that its linked edges ask for.
pub(crate) fn blocks_match(mesh: &NavMesh, caches: &[ClearanceCache], face: usize) -> Result<bool> {
    let expected = triangle(linked_edges(mesh, face)?.len()) + 1;
    Ok(caches.iter().all(|cache| block_size(cache, face) == Some(expected)))
}

const SAME_FACE: EditError = EditError::Refused("MAP_Navigation_Link_Error_Same_Face");
const NO_SUCH_FACE: EditError = EditError::Refused("MAP_Navigation_Link_Error_Face");
const CACHE: EditError = EditError::Refused("MAP_Navigation_Link_Error_Cache");

fn check_faces(mesh: &NavMesh, link: &UserEdgeLink) -> EditResult<()> {
    if link.from_face == link.to_face {
        Err(SAME_FACE)
    } else if link.from_face.max(link.to_face) >= mesh.faces.len() {
        Err(NO_SUCH_FACE)
    } else {
        Ok(())
    }
}

impl UserEdgeLink {
    /// The ends of the edge at the start of the link, and of the one at its end, which runs the other way.
    fn ends(&self) -> [[Vector3; 2]; 2] {
        let mut direction = self.to - self.from;
        direction.y = 0.0;
        let across = if direction.length_squared() > 1e-6 {
            Vector3::new(-direction.z, 0.0, direction.x).normalize()
        } else {
            Vector3::UNIT_X
        } * HALF_WIDTH;
        [[self.from - across, self.from + across], [self.to + across, self.to - across]]
    }

    fn flags(&self) -> [u8; 2] {
        let user = edge_flags::ORIGINAL | edge_flags::USER;
        [user, if self.is_bidirectional { user } else { user | edge_flags::BLOCKED }]
    }

    /// Its two edges, with vertices that are added to the mesh and nothing opposite yet, each with its face.
    fn edge(&self, mesh: &mut NavMesh, caches: &mut [ClearanceCache], side: usize) -> (usize, NavEdge) {
        let [a, b] = self.ends()[side].map(|at| add_vertex(mesh, caches, at));
        let faces = [self.from_face, self.to_face];
        let opposite_face = faces[1 - side] as u32;
        let flags = self.flags()[side];
        (faces[side], NavEdge { a, b, opposite_edge: NO_FACE, opposite_face, flags, ..NavEdge::default() })
    }
}

/// Adds a link. Returns its two edges, the one at its start first, and where the others went.
pub fn add(
    mesh: &mut NavMesh,
    caches: &mut [ClearanceCache],
    link: &UserEdgeLink,
) -> EditResult<([i32; 2], EdgeMoves)> {
    check_faces(mesh, link)?;
    if !blocks_match(mesh, caches, link.from_face)? || !blocks_match(mesh, caches, link.to_face)? {
        return Err(CACHE);
    }
    let edges = [0, 1].map(|side| link.edge(mesh, caches, side));
    let mut places = [0; 2];
    for (place, (face, edge)) in places.iter_mut().zip(edges) {
        *place = insert(mesh, caches, face, edge, link)?;
    }
    if places[1] <= places[0] {
        places[0] += 1;
    }
    let [forward, back] = places;
    mesh.edges[forward as usize].opposite_edge = back as u32;
    mesh.edges[back as usize].opposite_edge = forward as u32;
    let moves = EdgeMoves::added(vec![forward.min(back), forward.max(back)]);
    Ok((places, moves))
}

/// Adds the links of a new mesh, which has no user edges and no clearance caches. Much faster than one at a time, and the
/// result is the same. Returns the two edges of each link.
pub fn add_all(mesh: &mut NavMesh, has_caches: bool, links: &[UserEdgeLink]) -> EditResult<Vec<[i32; 2]>> {
    if has_caches
        || mesh.faces.iter().any(|face| face.num_user_edges > 0)
        || original_edge_count(mesh) as usize != mesh.edges.len()
    {
        return Err(CACHE);
    }
    links.iter().try_for_each(|link| check_faces(mesh, link))?;

    let mut by_face = vec![Vec::new(); mesh.faces.len()];
    for (i, link) in links.iter().enumerate() {
        by_face[link.from_face].push((i, 0));
        by_face[link.to_face].push((i, 1));
    }
    let striding = mesh.edge_data_striding.max(0) as usize;
    let has_data = striding > 0 && mesh.edge_data.len() == mesh.edges.len() * striding;
    let mut places = vec![[0; 2]; links.len()];
    for (f, sides) in by_face.into_iter().enumerate().filter(|(_, sides)| !sides.is_empty()) {
        mesh.faces[f].start_user_edge_index = mesh.edges.len() as i32;
        mesh.faces[f].num_user_edges = sides.len() as i16;
        for (i, side) in sides {
            places[i][side] = mesh.edges.len() as i32;
            let (_, edge) = links[i].edge(mesh, &mut [], side);
            mesh.edges.push(edge);
            if has_data {
                mesh.edge_data.push(links[i].edge_data);
                mesh.edge_data.resize(mesh.edge_data.len() + striding - 1, 0);
            }
        }
    }
    for [forward, back] in &places {
        mesh.edges[*forward as usize].opposite_edge = *back as u32;
        mesh.edges[*back as usize].opposite_edge = *forward as u32;
    }
    Ok(places)
}

/// Removes a user edge with the one it is paired with, and the vertices that only they used.
pub fn remove(mesh: &mut NavMesh, caches: &mut [ClearanceCache], edge: i32) -> EditResult<EdgeMoves> {
    let owner = owner_of_user_edge(mesh, edge).ok_or(EditError::Refused("MAP_Navigation_Link_Error_Not_User_Edge"))?;
    let mut edges = vec![(edge, owner)];
    let opposite = crate::nav_model::mesh::edge(mesh, edge)?.opposite_edge;
    if let Some(other) = local(opposite).filter(|&other| other != edge) {
        if let Some(owner) = owner_of_user_edge(mesh, other) {
            // Section and all: only the low bits are compared, as the game's own files point back
            if (crate::nav_model::mesh::edge(mesh, other)?.opposite_edge & 0x3F_FFFF) as i32 == edge {
                edges.push((other, owner));
            }
        }
    }
    for &(_, face) in &edges {
        if !blocks_match(mesh, caches, face)? {
            return Err(CACHE);
        }
    }

    // The highest first, so that the other one stays where it is
    edges.sort_by_key(|&(edge, _)| std::cmp::Reverse(edge));
    let mut vertices = BTreeSet::new();
    for &(edge, face) in &edges {
        let removed = crate::nav_model::mesh::edge(mesh, edge)?;
        vertices.extend([removed.a, removed.b]);
        remove_edge(mesh, caches, face, edge as usize)?;
    }
    for edge in &mesh.edges {
        vertices.remove(&edge.a);
        vertices.remove(&edge.b);
    }
    for vertex in vertices.into_iter().rev() {
        remove_vertex(mesh, caches, vertex)?;
    }
    Ok(EdgeMoves::removed(edges.into_iter().rev().map(|(edge, _)| edge).collect()))
}

/// The face that a user edge is of.
pub fn owner_of_user_edge(mesh: &NavMesh, edge: i32) -> Option<usize> {
    mesh.faces.iter().position(|face| face.num_user_edges > 0 && user_edges_of(face).contains(&edge))
}

/// An opposite edge or face in the same navmesh.
pub(crate) fn local(packed: u32) -> Option<i32> {
    (packed >> 22 == 0).then_some(packed as i32)
}

fn add_vertex(mesh: &mut NavMesh, caches: &mut [ClearanceCache], at: Vector3) -> i32 {
    let index = mesh.vertices.len();
    mesh.vertices.push(at.extend(1.0));
    // Only grows for a point at the border
    let (min, max) = (mesh.aabb.min, mesh.aabb.max);
    mesh.aabb.min = min.xyz().min(at).extend(min.w);
    mesh.aabb.max = max.xyz().max(at).extend(max.w);
    for cache in caches.iter_mut().filter(|cache| cache.vertex_clearances.len() == index) {
        cache.vertex_clearances.push(0xFF);
    }
    index as i32
}

/// Takes out a vertex that no edge uses.
pub(crate) fn remove_vertex(mesh: &mut NavMesh, caches: &mut [ClearanceCache], vertex: i32) -> Result<()> {
    let index = usize::try_from(vertex).ok().filter(|&i| i < mesh.vertices.len());
    let index = index.ok_or_else(|| sb_io::Error::invalid_data(format!("The navmesh has no vertex {vertex}.")))?;
    mesh.vertices.remove(index);
    for cache in caches.iter_mut().filter(|cache| index < cache.vertex_clearances.len()) {
        cache.vertex_clearances.remove(index);
    }
    for end in mesh.edges.iter_mut().flat_map(|edge| [&mut edge.a, &mut edge.b]) {
        *end -= i32::from(*end > vertex);
    }
    Ok(())
}

/// Moves everything that names an edge from a number on.
pub(crate) fn shift_edge_references(mesh: &mut NavMesh, from: i32, step: i32) {
    for face in &mut mesh.faces {
        if face.start_edge_index >= from {
            face.start_edge_index += step;
        }
        if face.num_user_edges > 0 && face.start_user_edge_index >= from {
            face.start_user_edge_index += step;
        }
    }
    for edge in &mut mesh.edges {
        if let Some(opposite) = local(edge.opposite_edge).filter(|&opposite| opposite >= from) {
            edge.opposite_edge = (opposite + step) as u32;
        }
    }
}

/// Puts an edge after a face's user edges, with its data and clearances.
fn insert(
    mesh: &mut NavMesh,
    caches: &mut [ClearanceCache],
    face: usize,
    edge: NavEdge,
    link: &UserEdgeLink,
) -> Result<i32> {
    // Before anything moves
    let linked = linked_edges(mesh, face)?;
    let clearance_of =
        |cache: &ClearanceCache, edge: i32| cache.mcp_data.get(edge as usize).map_or(0, |mcp| mcp.clearance);
    let pairs: Vec<Vec<u8>> = (caches.iter())
        .map(|cache| linked.iter().map(|&k| clearance_of(cache, k).min(link.clearance)).collect())
        .collect();

    let f = &mesh.faces[face];
    let index = if f.num_user_edges > 0 { user_edges_of(f).end } else { mesh.edges.len() as i32 };
    let at = usize::try_from(index).ok().filter(|&at| at <= mesh.edges.len());
    let at = at.ok_or_else(|| sb_io::Error::invalid_data(format!("The navmesh has no edge {index}.")))?;
    shift_edge_references(mesh, index, 1);
    mesh.edges.insert(at, edge);
    let f = &mut mesh.faces[face];
    if f.num_user_edges == 0 {
        f.start_user_edge_index = index;
    }
    f.num_user_edges += 1;
    let striding = mesh.edge_data_striding.max(0) as usize;
    if striding > 0 && mesh.edge_data.len() >= at * striding {
        let data = (0..striding).map(|i| if i == 0 { link.edge_data } else { 0 });
        mesh.edge_data.splice(at * striding..at * striding, data);
    }
    for (cache, pairs) in caches.iter_mut().zip(pairs) {
        if cache.mcp_data.len() >= at {
            cache.mcp_data.insert(at, NavMcp { interpolant: 0, clearance: link.clearance });
        }
        // The edge is the last linked one of its face, so its pairs are the last column
        let end = cache.face_offsets[face] as usize + triangle(linked.len());
        let count = pairs.len() as u32;
        cache.edge_pair_clearances.splice(end..end, pairs);
        for offset in cache.face_offsets[face + 1..].iter_mut().filter(|offset| **offset != NO_FACE) {
            *offset += count;
        }
    }
    Ok(index)
}

fn remove_edge(mesh: &mut NavMesh, caches: &mut [ClearanceCache], face: usize, edge: usize) -> Result<()> {
    let linked = linked_edges(mesh, face)?;
    let position = linked.iter().position(|&k| k as usize == edge);
    for cache in caches {
        if let Some(position) = position {
            // The block without the edge's row and column
            let start = cache.face_offsets[face] as usize;
            let block = start..start + triangle(linked.len());
            let mut kept = Vec::new();
            for j in (1..linked.len()).filter(|&j| j != position) {
                let column = &cache.edge_pair_clearances[start + triangle(j)..][..j];
                kept.extend(column.iter().enumerate().filter(|&(i, _)| i != position).map(|(_, &clearance)| clearance));
            }
            let shrink = (block.len() - kept.len()) as u32;
            cache.edge_pair_clearances.splice(block, kept);
            for offset in cache.face_offsets[face + 1..].iter_mut().filter(|offset| **offset != NO_FACE) {
                *offset -= shrink;
            }
        }
        if edge < cache.mcp_data.len() {
            cache.mcp_data.remove(edge);
        }
    }
    for other in mesh.edges.iter_mut().filter(|other| other.opposite_edge == edge as u32) {
        other.opposite_edge = NO_FACE;
    }
    mesh.edges.remove(edge);
    let striding = mesh.edge_data_striding.max(0) as usize;
    if striding > 0 && mesh.edge_data.len() >= (edge + 1) * striding {
        mesh.edge_data.drain(edge * striding..(edge + 1) * striding);
    }
    mesh.faces[face].num_user_edges -= 1;
    shift_edge_references(mesh, edge as i32 + 1, -1);
    if mesh.faces[face].num_user_edges == 0 {
        mesh.faces[face].start_user_edge_index = -1;
    }
    Ok(())
}
