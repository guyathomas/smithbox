//! Models built from Recast polygons or collision triangles.

use super::{boxes, edges, NvmMap};
use crate::nav_model::{packed_map_id, NavGenParameters};
use sb_io::{Result, Vector3};
use sb_nav::{nvm::Triangle, Nvm};
use std::collections::{HashMap, HashSet};

pub fn default_parameters() -> NavGenParameters {
    NavGenParameters { face_size: 4., links: false, max_edge_length: 12., ..NavGenParameters::default_n() }
}

pub(crate) fn point_key(p: Vector3) -> [u32; 3] {
    [p.x, p.y, p.z].map(|v| {
        if v == 0. {
            0
        } else if v.is_nan() {
            f32::NAN.to_bits()
        } else {
            v.to_bits()
        }
    })
}

/// Weld coincident corners, fan each polygon into upward-facing triangles, and rebuild adjacency and the box tree.
pub fn from_polygons(polygons: &[Vec<Vector3>], big_endian: bool, padding: f32) -> Result<Nvm> {
    let mut result = Nvm { big_endian, ..Default::default() };
    let mut index = HashMap::new();
    for polygon in polygons.iter().filter(|p| p.len() >= 3) {
        let corners: Vec<_> = polygon
            .iter()
            .map(|&p| {
                *index.entry(point_key(p)).or_insert_with(|| {
                    let at = result.vertices.len();
                    result.vertices.push(p);
                    at
                })
            })
            .collect();
        let corners: Vec<_> = corners
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| (c != corners[(i + 1) % corners.len()]).then_some(c))
            .collect();
        if corners.len() < 3 {
            continue;
        }
        let a = corners[0];
        for pair in corners[1..].windows(2) {
            let (mut b, mut c) = (pair[0], pair[1]);
            let normal = (result.vertices[b] - result.vertices[a]).cross(result.vertices[c] - result.vertices[a]);
            if normal.length_squared() < 1e-12 {
                continue;
            }
            if normal.y < 0. {
                std::mem::swap(&mut b, &mut c)
            }
            result.triangles.push(Triangle {
                vertex_index1: a as i32,
                vertex_index2: b as i32,
                vertex_index3: c as i32,
                ..Default::default()
            });
        }
    }
    link_neighbours(&mut result);
    boxes::rebuild_boxes(&mut result, padding)?;
    Ok(result)
}

/// Flip the whole list when most of the floor area is wound downwards, as in the older hkp games.
pub fn facing_up(mut triangles: Vec<Vector3>) -> Vec<Vector3> {
    let (mut up, mut down) = (0., 0.);
    for t in triangles.as_chunks::<3>().0 {
        let y = (t[1] - t[0]).cross(t[2] - t[0]).y;
        if y > 0. {
            up += y
        } else {
            down -= y
        }
    }
    if down > up {
        triangles.truncate(triangles.len() / 3 * 3);
        for t in triangles.as_chunks_mut::<3>().0 {
            t.swap(1, 2)
        }
    }
    triangles
}

pub(crate) fn set_neighbour(t: &mut Triangle, slot: usize, other: i32) {
    match slot {
        0 => t.edge_index1 = other,
        1 => t.edge_index2 = other,
        _ => t.edge_index3 = other,
    }
}

/// A non-manifold edge shared by three or more triangles stays open.
pub fn link_neighbours(nvm: &mut Nvm) {
    let mut by_edge = HashMap::<_, Vec<_>>::new();
    for (i, t) in nvm.triangles.iter_mut().enumerate() {
        for (slot, (a, b)) in edges(t).into_iter().enumerate() {
            by_edge.entry((a.min(b), a.max(b))).or_default().push((i, slot));
            set_neighbour(t, slot, -1);
        }
    }
    for list in by_edge.values() {
        if let &[(a, m), (b, n)] = list.as_slice() {
            set_neighbour(&mut nvm.triangles[a], m, b as i32);
            set_neighbour(&mut nvm.triangles[b], n, a as i32);
        }
    }
}

pub fn new_names(map: &NvmMap, additional: &[String]) -> Option<(String, String)> {
    let [area, block, _, _] = packed_map_id(&map.map_id)?.to_be_bytes();
    let taken: HashSet<_> = map
        .rooms
        .iter()
        .map(|r| &r.part.model)
        .chain(additional)
        .chain(map.files.keys())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let highest = taken.iter().filter_map(|s| s.strip_prefix('n')?.get(..4)?.parse::<usize>().ok()).max();
    let first = highest.map_or(0, |i| i + 1);
    for n in (first..10000).chain(0..first) {
        let model = format!("n{n:04}B{block}");
        let file = if map.profile.big_endian() { model.clone() } else { format!("{model}A{area:02}") };
        if !taken.contains(&model.to_ascii_lowercase()) && !map.files.keys().any(|k| k.eq_ignore_ascii_case(&file)) {
            return Some((model, file));
        }
    }
    None
}
