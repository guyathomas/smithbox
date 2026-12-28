use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use sb_io::{Error, Result, Vector3};
use sb_nav::ngp::{ids, Face, Mesh};
use sb_nav::Ngp;

use super::{finite, flags, indices, rebuild, NgpMap};
use crate::nav_model::NavGenParameters;
use crate::nav_nvm::model::point_key;

pub const MAX_MESHES: usize = 128;
pub const MAX_ELEMENTS: usize = 32767;

pub fn default_parameters() -> NavGenParameters {
    NavGenParameters { simplify: true, ..crate::nav_nvm::default_parameters() }
}

/// Use the most frequent map prefix and advance the middle pair of digits first.
pub fn new_names(map: &NgpMap, taken: &[String]) -> Option<(String, String)> {
    let mut prefixes: IndexMap<&str, usize> = IndexMap::new();
    let mut models = HashSet::new();
    let mut next = 1;
    for part in map.parts.iter().take(map.ngp.meshes.len()) {
        let model = &part.model;
        models.insert(model.to_ascii_lowercase());
        let bytes = model.as_bytes();
        if bytes.len() == 8
            && matches!(bytes[0], b'n' | b'N')
            && bytes[3] == b'_'
            && bytes[1..3].iter().chain(&bytes[4..]).all(u8::is_ascii_digit)
        {
            *prefixes.entry(&model[1..3]).or_default() += 1;
            next = next.max(model[4..6].parse::<usize>().ok()? + 1);
        }
    }
    let prefix = prefixes.into_iter().rev().max_by_key(|(_, count)| *count).map_or("01", |(p, _)| p);
    for xx in next..next + 100 {
        for yy in 0..100 {
            let model = format!("n{prefix}_{:02}{yy:02}", xx % 100);
            let part = format!("{model}_0000");
            if !models.contains(&model) && !taken.contains(&part) {
                return Some((model, part));
            }
        }
    }
    None
}

/// Triangulate downwards, as in retail NGP files. Topology and gate links are filled by the rebuild.
pub fn from_polygons(polygons: &[Vec<Vector3>], runtime_slot: i32) -> Option<Mesh> {
    let mut mesh = Mesh { runtime_slot, ..Default::default() };
    let mut index = HashMap::new();
    for polygon in polygons.iter().filter(|p| p.len() >= 3) {
        let mut corners = Vec::with_capacity(polygon.len());
        for &p in polygon {
            if !finite(p) {
                return None;
            }
            let vertex = *index.entry(point_key(p)).or_insert_with(|| {
                mesh.vertices.push(p);
                mesh.vertices.len() - 1
            });
            if vertex >= MAX_ELEMENTS {
                return None;
            }
            corners.push(vertex);
        }
        let a = corners[0];
        for pair in corners[1..].windows(2) {
            let (mut b, mut c) = (pair[0], pair[1]);
            if a == b || a == c || b == c {
                continue;
            }
            let normal = (mesh.vertices[b] - mesh.vertices[a]).cross(mesh.vertices[c] - mesh.vertices[a]);
            if normal.y > 0. {
                std::mem::swap(&mut b, &mut c)
            }
            mesh.faces.push(Face { v1: a as i16, v2: b as i16, v3: c as i16, ..Default::default() });
            mesh.face_flags.push(flags::DEFAULT_LEVEL);
            if mesh.faces.len() > MAX_ELEMENTS {
                return None;
            }
        }
    }
    (!mesh.faces.is_empty() && within_limits(&mesh)).then_some(mesh)
}

pub fn moved(mesh: &Mesh, offset: Vector3) -> Mesh {
    Mesh {
        runtime_slot: mesh.runtime_slot,
        vertices: mesh.vertices.iter().map(|&p| p + offset).collect(),
        face_flags: mesh.face_flags.clone(),
        faces: mesh.faces.iter().map(|f| Face { v1: f.v1, v2: f.v2, v3: f.v3, ..Default::default() }).collect(),
        ..Default::default()
    }
}

pub fn with_mesh_added(ngp: &Ngp, mesh: Mesh) -> Result<Ngp> {
    let mut copy = ngp.clone();
    copy.meshes.push(mesh);
    rebuild::apply(copy, &[ngp.meshes.len()], false)
}

pub fn with_mesh_replaced(ngp: &Ngp, index: usize, mut mesh: Mesh) -> Result<Ngp> {
    let mut copy = ngp.clone();
    let current = copy.meshes.get_mut(index).ok_or_else(|| Error::invalid_data("Mesh outside NGP"))?;
    mesh.runtime_slot = current.runtime_slot;
    *current = mesh;
    rebuild::apply(copy, &[index], false)
}

pub fn with_mesh_removed(ngp: &Ngp, index: usize) -> Result<Ngp> {
    if index >= ngp.meshes.len() {
        return Err(Error::invalid_data("Mesh outside NGP"));
    }
    let map = ngp.map_index();
    let mut copy = ngp.clone();
    let shift = |m: u32| m - u32::from(m as usize > index);
    copy.gates.retain_mut(|gate| {
        let (a, b) = (ids::mesh_of(gate.mesh_a_id), ids::mesh_of(gate.mesh_b_id));
        if a as usize == index || b as usize == index {
            return false;
        }
        // Only the edge number is read back by the rebuild. It writes the new mesh IDs on both sides.
        gate.mesh_a_id = ids::mesh(map, shift(a));
        gate.mesh_b_id = ids::mesh(map, shift(b));
        true
    });
    copy.meshes.remove(index);
    rebuild::apply(copy, &[], false)
}

pub fn edge_count(mesh: &Mesh) -> usize {
    let mut edges = HashSet::new();
    for face in &mesh.faces {
        let [a, b, c] = indices(face);
        for (p, q) in [(a, b), (b, c), (c, a)] {
            edges.insert((p.min(q), p.max(q)));
        }
    }
    edges.len()
}

pub fn within_limits(mesh: &Mesh) -> bool {
    mesh.faces.len() <= MAX_ELEMENTS && mesh.vertices.len() <= MAX_ELEMENTS && edge_count(mesh) <= MAX_ELEMENTS
}

pub fn group_bit(groups: &[u32]) -> Option<usize> {
    groups.iter().enumerate().find_map(|(i, &w)| (w != 0).then_some(i * 32 + w.trailing_zeros() as usize))
}

pub fn group_of(bit: usize) -> [u32; 4] {
    let mut groups = [0; 4];
    if bit < 128 {
        groups[bit / 32] = 1 << (bit % 32)
    }
    groups
}

/// Returns the bit and whether it came from one of the source collisions.
pub fn new_group_bit(sources: &[[u32; 4]], navmeshes: &[[u32; 4]], collisions: &[[u32; 4]]) -> Option<(usize, bool)> {
    if let Some(bit) = sources.iter().find_map(|g| group_bit(g)) {
        return Some((bit, true));
    }
    let mut used = [0; 4];
    for g in navmeshes.iter().chain(collisions) {
        for i in 0..4 {
            used[i] |= g[i]
        }
    }
    (1..128).find(|bit| used[bit / 32] & (1 << (bit % 32)) == 0).map(|bit| (bit, false))
}
