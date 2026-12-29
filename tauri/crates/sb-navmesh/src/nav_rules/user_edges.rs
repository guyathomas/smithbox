//! Jumps, ladders and drops. Each link has two directed edges, even if only its forward edge is passable.
//! Edges are packed by face after the ordinary edges. The clearance pairs of a face form a triangular matrix.

use std::collections::{BTreeSet, HashSet};

use sb_havok::{HavokDocument, ObjectId};
use sb_hkgeom::nav::{self, edge_flags, ClearanceCache, NavEdge, NavMcp, NavMesh};
use sb_io::{Error, Result, Vector3};

use crate::nav_model::mesh::{edge, edges_of, user_edges_of};
use crate::nav_model::{connections, tree, EditError, EditResult, NavigationMap, NO_FACE};

pub const DEFAULT_CLEARANCE: u8 = 0xfe;
pub const DEFAULT_EDGE_DATA: i32 = 2;
pub const HALF_WIDTH: f32 = 0.25;

const BAD_CACHE: EditError = EditError::Refused("MAP_Navigation_Link_Error_Cache");
const BAD_FACE: EditError = EditError::Refused("MAP_Navigation_Link_Error_Face");
const SAME_FACE: EditError = EditError::Refused("MAP_Navigation_Link_Error_Same_Face");
const NOT_USER: EditError = EditError::Refused("MAP_Navigation_Link_Error_Not_User_Edge");

/// All the mesh data that a link edit can change. A copy is an undo snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshState {
    pub mesh: NavMesh,
    pub caches: Vec<ClearanceCache>,
}

impl MeshState {
    pub fn read(document: &HavokDocument) -> Result<Self> {
        let objects = &document.objects;
        let id = tree::first_mesh(objects)?;
        let mesh = NavMesh::read(objects, id)?;
        let caches = nav::clearance_caches(objects, id)?
            .into_iter()
            .map(|id| ClearanceCache::read(objects, id))
            .collect::<Result<_>>()?;
        Ok(Self { mesh, caches })
    }

    pub fn write(&self, document: &mut HavokDocument) -> Result<ObjectId> {
        let objects = &mut document.objects;
        let id = tree::first_mesh(objects)?;
        let caches = nav::clearance_caches(objects, id)?;
        if self.caches.len() != caches.len() {
            return Err(Error::invalid_data("Changed number of clearance caches"));
        }
        self.mesh.write(objects, id)?;
        for (cache, index) in self.caches.iter().zip(caches) {
            cache.write(objects, index)?
        }
        Ok(id)
    }

    pub fn mismatched_blocks(&self) -> Result<usize> {
        let mut count = 0;
        for f in 0..self.mesh.faces.len() {
            if !self.blocks_match(f)? {
                count += 1
            }
        }
        Ok(count)
    }

    pub(crate) fn blocks_match(&self, f: usize) -> Result<bool> {
        let size = triangle(linked_edges(&self.mesh, f)?.len()) + 1;
        Ok(self.caches.iter().all(|c| block_size(c, f) == Some(size)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UserLink {
    pub from_face: usize,
    pub from_point: Vector3,
    pub to_face: usize,
    pub to_point: Vector3,
    pub bidirectional: bool,
    pub edge_data: i32,
    pub clearance: u8,
}

impl UserLink {
    fn validate(&self, mesh: &NavMesh) -> EditResult<()> {
        if self.from_face == self.to_face {
            return Err(SAME_FACE);
        }
        if self.from_face >= mesh.faces.len() || self.to_face >= mesh.faces.len() {
            return Err(BAD_FACE);
        }
        Ok(())
    }

    fn endpoints(&self, forward: bool) -> [Vector3; 2] {
        let mut d = self.to_point - self.from_point;
        d.y = 0.0;
        let across = if d.length_squared() > 1e-6 {
            Vector3::new(-d.z, 0.0, d.x).normalize()
        } else {
            Vector3::new(1.0, 0.0, 0.0)
        } * HALF_WIDTH;
        if forward {
            [self.from_point - across, self.from_point + across]
        } else {
            [self.to_point + across, self.to_point - across]
        }
    }

    fn edge(&self, mesh: &mut NavMesh, caches: &mut [ClearanceCache], forward: bool) -> NavEdge {
        let [a, b] = self.endpoints(forward).map(|p| add_vertex(mesh, caches, p));
        let mut flags = edge_flags::ORIGINAL | edge_flags::USER;
        if !forward && !self.bidirectional {
            flags |= edge_flags::BLOCKED
        }
        NavEdge {
            a,
            b,
            flags,
            opposite_edge: NO_FACE,
            opposite_face: if forward { self.to_face } else { self.from_face } as u32,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EdgeEdit {
    /// Added edges in their final positions.
    pub edges: Vec<usize>,
    removed: Vec<usize>,
}

impl EdgeEdit {
    /// For remapping connectors. Negative and otherwise out-of-range references may be present in original files.
    pub fn edge_map(&self, old: i32) -> i32 {
        if old < 0 {
            return old;
        }
        let index = old as usize;
        if self.removed.contains(&index) {
            return -1;
        }
        if self.edges.len() == 2 {
            let (a, b) = (self.edges[0].min(self.edges[1]), self.edges[0].max(self.edges[1]));
            return if index < a {
                old
            } else if index + 1 < b {
                old.wrapping_add(1)
            } else {
                old.wrapping_add(2)
            };
        }
        old - self.removed.iter().filter(|&&i| i < index).count() as i32
    }
}

pub fn connections_name_edges_from(map: &NavigationMap, name: i32, first: i32) -> bool {
    connections(map).any(|c| {
        let file = c.nvc.map(|i| &map.nvcs[i]);
        (file.is_none_or(|f| f.map_a() == map.map_id) && c.main_name_id == name && c.connection.edge_index >= first)
            || (file.is_none_or(|f| f.map_b() == map.map_id)
                && c.target_name_id == name
                && c.connection.opposite_edge_index >= first)
    })
}

pub fn original_edge_count(mesh: &NavMesh) -> usize {
    mesh.faces.iter().map(|f| f.num_edges.max(0) as usize).sum()
}

pub fn owner(mesh: &NavMesh, index: usize) -> Option<usize> {
    mesh.faces.iter().position(|f| user_edges_of(f).contains(&(index as i32)))
}

pub fn linked_edges(mesh: &NavMesh, f: usize) -> Result<Vec<usize>> {
    let face = mesh.faces.get(f).ok_or_else(|| Error::invalid_data("Missing navigation face"))?;
    let mut result = Vec::new();
    for i in edges_of(face).chain(user_edges_of(face)) {
        if edge(mesh, i)?.opposite_face != NO_FACE {
            result.push(i as usize)
        }
    }
    Ok(result)
}

pub(crate) fn triangle(k: usize) -> usize {
    k * k.saturating_sub(1) / 2
}

pub(crate) fn block_end(cache: &ClearanceCache, f: usize) -> Option<usize> {
    let start = *cache.face_offsets.get(f)? as usize;
    let rest = cache.edge_pair_clearances.get(start..)?;
    Some(rest.iter().position(|&v| v == 255).map_or(cache.edge_pair_clearances.len(), |n| start + n + 1))
}

fn block_size(cache: &ClearanceCache, f: usize) -> Option<usize> {
    let start = *cache.face_offsets.get(f)?;
    if start == NO_FACE {
        return None;
    }
    let end = match cache.face_offsets.get(f + 1) {
        Some(&n) => n as usize,
        None => block_end(cache, f)?,
    };
    if end > cache.edge_pair_clearances.len() {
        return None;
    }
    end.checked_sub(start as usize)
}

fn add_vertex(mesh: &mut NavMesh, caches: &mut [ClearanceCache], at: Vector3) -> i32 {
    let v = mesh.vertices.len();
    mesh.vertices.push(at.extend(1.0));
    let box_ = &mut mesh.aabb;
    box_.min = box_.min.xyz().min(at).extend(box_.min.w);
    box_.max = box_.max.xyz().max(at).extend(box_.max.w);
    for cache in caches {
        if cache.vertex_clearances.len() == v {
            cache.vertex_clearances.push(255)
        }
    }
    v as i32
}

pub(crate) fn remove_vertex(state: &mut MeshState, v: usize) -> EditResult<()> {
    let mesh = &mut state.mesh;
    if v >= mesh.vertices.len() {
        return Err(BAD_FACE);
    }
    mesh.vertices.remove(v);
    for cache in &mut state.caches {
        if v < cache.vertex_clearances.len() {
            cache.vertex_clearances.remove(v);
        }
    }
    for edge in &mut mesh.edges {
        if edge.a > v as i32 {
            edge.a -= 1
        }
        if edge.b > v as i32 {
            edge.b -= 1
        }
    }
    Ok(())
}

pub(crate) fn shift_edges(mesh: &mut NavMesh, from: i32, step: i32) {
    for face in &mut mesh.faces {
        if face.start_edge_index >= from {
            face.start_edge_index = face.start_edge_index.wrapping_add(step)
        }
        if face.num_user_edges > 0 && face.start_user_edge_index >= from {
            face.start_user_edge_index = face.start_user_edge_index.wrapping_add(step)
        }
    }
    for edge in &mut mesh.edges {
        if edge.opposite_edge >> 22 == 0 && edge.opposite_edge >= from as u32 {
            edge.opposite_edge = edge.opposite_edge.wrapping_add_signed(step)
        }
    }
}

pub(crate) fn shift_blocks(cache: &mut ClearanceCache, face: usize, step: i32) {
    for offset in cache.face_offsets.iter_mut().skip(face + 1) {
        if *offset != NO_FACE {
            *offset = offset.wrapping_add_signed(step)
        }
    }
}

fn insert(state: &mut MeshState, face: usize, new: NavEdge, link: &UserLink) -> EditResult<usize> {
    let mesh = &mut state.mesh;
    let linked = linked_edges(mesh, face)?;
    let f = &mesh.faces[face];
    let index = if f.num_user_edges > 0 { user_edges_of(f).end as usize } else { mesh.edges.len() };
    if index > mesh.edges.len() || f.num_user_edges == i16::MAX {
        return Err(BAD_FACE);
    }
    shift_edges(mesh, index as i32, 1);
    mesh.edges.insert(index, new);
    let f = &mut mesh.faces[face];
    if f.num_user_edges == 0 {
        f.start_user_edge_index = index as i32
    }
    f.num_user_edges += 1;
    let stride = mesh.edge_data_striding.max(0) as usize;
    if stride > 0 && index * stride <= mesh.edge_data.len() {
        if stride > 65536 {
            return Err(BAD_FACE);
        }
        let at = index * stride;
        mesh.edge_data.splice(at..at, std::iter::once(link.edge_data).chain(std::iter::repeat_n(0, stride - 1)));
    }
    for cache in &mut state.caches {
        let values: Vec<_> =
            linked.iter().map(|&e| cache.mcp_data.get(e).map_or(0, |m| m.clearance.min(link.clearance))).collect();
        if cache.mcp_data.len() >= index {
            cache.mcp_data.insert(index, NavMcp { interpolant: 0, clearance: link.clearance });
        }
        let at = cache.face_offsets[face] as usize + triangle(linked.len());
        if at > cache.edge_pair_clearances.len() {
            return Err(BAD_CACHE);
        }
        cache.edge_pair_clearances.splice(at..at, values);
        shift_blocks(cache, face, linked.len() as i32);
    }
    Ok(index)
}

/// Add one manual link. The two insertions may move each other, so report the final pair in forward/back order.
pub fn add(state: &mut MeshState, link: &UserLink) -> EditResult<EdgeEdit> {
    link.validate(&state.mesh)?;
    if !state.blocks_match(link.from_face)? || !state.blocks_match(link.to_face)? {
        return Err(BAD_CACHE);
    }
    let mut next = state.clone();
    let a = link.edge(&mut next.mesh, &mut next.caches, true);
    let b = link.edge(&mut next.mesh, &mut next.caches, false);
    let mut first = insert(&mut next, link.from_face, a, link)?;
    let second = insert(&mut next, link.to_face, b, link)?;
    if second <= first {
        first += 1
    }
    next.mesh.edges[first].opposite_edge = second as u32;
    next.mesh.edges[second].opposite_edge = first as u32;
    *state = next;
    Ok(EdgeEdit { edges: vec![first, second], removed: vec![] })
}

/// Pack all the links of a generated mesh in one pass. The original edges are never renumbered.
pub fn add_all(state: &mut MeshState, links: &[UserLink]) -> EditResult<Vec<usize>> {
    let mesh = &mut state.mesh;
    if mesh.faces.iter().any(|f| f.num_user_edges > 0)
        || !state.caches.is_empty()
        || original_edge_count(mesh) != mesh.edges.len()
    {
        return Err(BAD_CACHE);
    }
    let mut by_face = vec![Vec::new(); mesh.faces.len()];
    for (i, link) in links.iter().enumerate() {
        link.validate(mesh)?;
        by_face[link.from_face].push((i, true));
        by_face[link.to_face].push((i, false));
    }
    let stride = mesh.edge_data_striding.max(0) as usize;
    let striding = stride > 0 && mesh.edge_data.len() == mesh.edges.len() * stride;
    if (striding && stride > 65536) || by_face.iter().any(|edges| edges.len() > i16::MAX as usize) {
        return Err(BAD_FACE);
    }
    let mut result = Vec::new();
    let mut indices = vec![[0usize; 2]; links.len()];
    for (f, items) in by_face.into_iter().enumerate() {
        if items.is_empty() {
            continue;
        }
        mesh.faces[f].start_user_edge_index = mesh.edges.len() as i32;
        mesh.faces[f].num_user_edges = items.len() as i16;
        for (i, forward) in items {
            let link = &links[i];
            let k = mesh.edges.len();
            indices[i][usize::from(!forward)] = k;
            let edge = link.edge(mesh, &mut [], forward);
            mesh.edges.push(edge);
            if striding {
                mesh.edge_data.push(link.edge_data);
                mesh.edge_data.extend(std::iter::repeat_n(0, stride - 1));
            }
            result.push(k);
        }
    }
    for [a, b] in indices {
        mesh.edges[a].opposite_edge = b as u32;
        mesh.edges[b].opposite_edge = a as u32;
    }
    Ok(result)
}

fn remove_edge(state: &mut MeshState, f: usize, k: usize) -> EditResult<()> {
    let mesh = &mut state.mesh;
    let linked = linked_edges(mesh, f)?;
    let position = linked.iter().position(|&e| e == k);
    for cache in &mut state.caches {
        if let Some(p) = position {
            let start = cache.face_offsets[f] as usize;
            let size = triangle(linked.len());
            let block = cache.edge_pair_clearances.get(start..start + size).ok_or(BAD_CACHE)?;
            let mut kept = Vec::new();
            for j in 1..linked.len() {
                for i in 0..j {
                    if i != p && j != p {
                        kept.push(block[triangle(j) + i])
                    }
                }
            }
            let shrink = size - kept.len();
            cache.edge_pair_clearances.splice(start..start + size, kept);
            shift_blocks(cache, f, -(shrink as i32));
        }
        if k < cache.mcp_data.len() {
            cache.mcp_data.remove(k);
        }
    }
    for e in &mut mesh.edges {
        if e.opposite_edge >> 22 == 0 && e.opposite_edge == k as u32 {
            e.opposite_edge = NO_FACE
        }
    }
    mesh.edges.remove(k);
    let stride = mesh.edge_data_striding.max(0) as usize;
    if stride > 0 && mesh.edge_data.len() >= (k + 1) * stride {
        mesh.edge_data.drain(k * stride..(k + 1) * stride);
    }
    mesh.faces[f].num_user_edges -= 1;
    shift_edges(mesh, (k + 1) as i32, -1);
    if mesh.faces[f].num_user_edges == 0 {
        mesh.faces[f].start_user_edge_index = -1
    }
    Ok(())
}

pub fn remove(state: &mut MeshState, index: usize) -> EditResult<EdgeEdit> {
    let mut next = state.clone();
    let result = remove_in_place(&mut next, index)?;
    *state = next;
    Ok(result)
}

pub(crate) fn remove_in_place(state: &mut MeshState, index: usize) -> EditResult<EdgeEdit> {
    let f = owner(&state.mesh, index).ok_or(NOT_USER)?;
    let opposite = state.mesh.edges.get(index).ok_or(NOT_USER)?.opposite_edge;
    let mut edges = vec![(index, f)];
    if opposite >> 22 == 0 && opposite as usize != index {
        let other = opposite as usize;
        if let Some(g) = owner(&state.mesh, other) {
            if state.mesh.edges.get(other).is_some_and(|e| (e.opposite_edge & 0x3f_ffff) as usize == index) {
                edges.push((other, g))
            }
        }
    }
    for &(_, f) in &edges {
        if !state.blocks_match(f)? {
            return Err(BAD_CACHE);
        }
    }
    edges.sort_unstable();
    let removed = edges.iter().map(|&(k, _)| k).collect();
    let mut vertices = BTreeSet::new();
    for (k, f) in edges.into_iter().rev() {
        let edge = &state.mesh.edges[k];
        vertices.extend([edge.a, edge.b]);
        remove_edge(state, f, k)?;
    }
    let used: HashSet<_> = state.mesh.edges.iter().flat_map(|e| [e.a, e.b]).collect();
    for v in vertices.into_iter().rev().filter(|v| !used.contains(v)) {
        remove_vertex(state, v as usize)?;
    }
    Ok(EdgeEdit { edges: vec![], removed })
}

/// The first broken user-edge invariant, for validation and diagnostics after editing.
pub fn check(state: &MeshState) -> Option<String> {
    let mesh = &state.mesh;
    let original = original_edge_count(mesh);
    let user: usize = mesh.faces.iter().map(|f| f.num_user_edges.max(0) as usize).sum();
    let n = mesh.edges.len();
    if original + user != n {
        return Some(format!("edges {n} != {original} original + {user} user"));
    }
    let mut owners = vec![None; n];
    for (f, face) in mesh.faces.iter().enumerate() {
        if face.num_user_edges == 0 && face.start_user_edge_index != -1 {
            return Some(format!("face {f} has no user edges but starts them at {}", face.start_user_edge_index));
        }
        for k in user_edges_of(face) {
            if (k as usize) < original || k as usize >= n {
                return Some(format!("face {f} user edge {k} out of the user range"));
            }
            if let Some(other) = owners[k as usize].replace(f) {
                return Some(format!("user edge {k} in faces {other} and {f}"));
            }
        }
    }
    for (k, edge) in mesh.edges.iter().enumerate().skip(original) {
        if owners[k].is_none() {
            return Some(format!("user edge {k} in no face"));
        }
        if edge.a as usize >= mesh.vertices.len() || edge.b as usize >= mesh.vertices.len() {
            return Some(format!("user edge {k} vertex out of range"));
        }
        if edge.opposite_edge >> 22 != 0 {
            continue;
        }
        let other = edge.opposite_edge as usize;
        if !(original..n).contains(&other) {
            return Some(format!("user edge {k} pairs with {other}, not a user edge"));
        }
        if mesh.edges[other].opposite_edge != k as u32 {
            return Some(format!("user edge {k} pairs with {other}, which doesn't point back"));
        }
        let face = (edge.opposite_face & 0x3f_ffff) as usize;
        if owners[other] != Some(face) {
            let owner = owners[other].map_or(-1, |x| x as i32);
            return Some(format!("user edge {k} targets face {face} but its pair is on face {owner}"));
        }
    }
    if mesh.edge_data_striding > 0 && mesh.edge_data.len() != n * mesh.edge_data_striding as usize {
        return Some(format!("edgeData {} for {n} edges", mesh.edge_data.len()));
    }
    for cache in &state.caches {
        if cache.mcp_data.len() != n {
            return Some(format!("mcpData {} for {n} edges", cache.mcp_data.len()));
        }
        if cache.vertex_clearances.len() != mesh.vertices.len() {
            return Some(format!(
                "vertexClearances {} for {} vertices",
                cache.vertex_clearances.len(),
                mesh.vertices.len()
            ));
        }
        if cache.face_offsets.len() != mesh.faces.len() {
            return Some(format!("faceOffsets {} for {} faces", cache.face_offsets.len(), mesh.faces.len()));
        }
    }
    None
}
