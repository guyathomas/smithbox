//! A cache stores one byte for each unordered pair of linked edges on a face, then 0xFF.
//! Adding or opening an edge changes that triangle of bytes but preserves unrelated pairs and trailing capacity.

use std::collections::HashSet;

use sb_hkgeom::nav::{ClearanceCache, NavMesh};

use super::BAD_CACHE;
use crate::nav_model::{EditResult, NO_FACE};
use crate::nav_rules::user_edges::{block_end, linked_edges, shift_blocks, triangle, MeshState};

pub(super) fn check_dimensions(state: &MeshState) -> EditResult<()> {
    let mesh = &state.mesh;
    for c in &state.caches {
        if c.mcp_data.len() != mesh.edges.len()
            || c.vertex_clearances.len() != mesh.vertices.len()
            || c.face_offsets.len() != mesh.faces.len()
        {
            return Err(BAD_CACHE);
        }
    }
    Ok(())
}

pub(super) fn before(state: &MeshState, neighbours: &[usize]) -> EditResult<Vec<(usize, Vec<usize>)>> {
    neighbours
        .iter()
        .map(|&i| {
            if !state.blocks_match(i)? {
                return Err(BAD_CACHE);
            }
            Ok((i, linked_edges(&state.mesh, i)?))
        })
        .collect()
}

pub(super) fn reshape(cache: &mut ClearanceCache, mesh: &NavMesh, before: &[(usize, Vec<usize>)]) -> EditResult<()> {
    for (f, old) in before {
        let after = linked_edges(mesh, *f)?;
        let start = cache.face_offsets[*f] as usize;
        let old_size = triangle(old.len());
        let data = cache.edge_pair_clearances.get(start..start + old_size).ok_or(BAD_CACHE)?;
        let mut values = Vec::with_capacity(triangle(after.len()));
        let order: Vec<_> = after.iter().map(|e| old.iter().position(|k| k == e)).collect();
        for (j, &b) in order.iter().enumerate() {
            for &a in &order[..j] {
                values.push(match (a, b) {
                    (Some(i), Some(j)) => data[triangle(i.max(j)) + i.min(j)],
                    _ => 0,
                });
            }
        }
        let grow = values.len() as i32 - old_size as i32;
        cache.edge_pair_clearances.splice(start..start + old_size, values);
        shift_blocks(cache, *f, grow);
    }
    Ok(())
}

pub(super) fn append(cache: &mut ClearanceCache, pairs: usize) {
    let at = cache
        .face_offsets
        .iter()
        .enumerate()
        .filter(|&(_, &offset)| offset != NO_FACE)
        .max_by_key(|&(_, &offset)| offset)
        .and_then(|(f, _)| block_end(cache, f))
        .unwrap_or(cache.edge_pair_clearances.len());
    cache.edge_pair_clearances.splice(at..at, std::iter::repeat_n(0, pairs).chain([255]));
    cache.face_offsets.push(at as u32);
}

pub(super) fn remove(cache: &mut ClearanceCache, face: usize, size: usize) -> EditResult<()> {
    let at = cache.face_offsets.remove(face);
    if at != NO_FACE {
        let end = at as usize + size;
        if end > cache.edge_pair_clearances.len() {
            return Err(BAD_CACHE);
        }
        cache.edge_pair_clearances.drain(at as usize..end);
        for offset in &mut cache.face_offsets {
            if *offset != NO_FACE && *offset > at {
                *offset = offset.checked_sub(size as u32).ok_or(BAD_CACHE)?;
            }
        }
    }
    Ok(())
}

pub(super) fn write_pairs(
    cache: &mut ClearanceCache,
    mesh: &NavMesh,
    face: usize,
    only: Option<&HashSet<usize>>,
) -> EditResult<()> {
    let linked = linked_edges(mesh, face)?;
    let mut index = cache.face_offsets[face] as usize;
    for (j, &b) in linked.iter().enumerate() {
        for &a in &linked[..j] {
            if only.is_none_or(|s| s.contains(&a) || s.contains(&b)) {
                *cache.edge_pair_clearances.get_mut(index).ok_or(BAD_CACHE)? =
                    cache.mcp_data[a].clearance.min(cache.mcp_data[b].clearance);
            }
            index += 1;
        }
    }
    Ok(())
}
