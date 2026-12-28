//! Join the open edge of a head to the neck. The FaceGen modes leave this
//! edge stationary, so do the search once against the undeformed meshes.
use std::collections::{HashMap, HashSet};

use sb_assets::flver::flver2::Mesh;
use sb_io::Vector3;
use sb_render::flver_model::ModelData;

const REACH: f32 = 0.003;
type Key = [i32; 3];
pub type Triangle = [Vector3; 3];

fn key(p: Vector3) -> Key {
    [p.x, p.y, p.z].map(|v| (v * 10000.).round_ties_even() as i32)
}

fn faces(mesh: &Mesh) -> Vec<i32> {
    mesh.face_sets
        .iter()
        .find(|f| f.flags == 0)
        .or_else(|| mesh.face_sets.first())
        .map(|faces| faces.triangulate(mesh.vertices.len() < u16::MAX as usize, false))
        .unwrap_or_default()
}

fn mask(name: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|v| v.strip_suffix('#'))
        .is_some_and(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))
}

pub fn body(data: &ModelData) -> Vec<Triangle> {
    let ModelData::Flver2(model) = data else { return vec![] };
    let mut surface = Vec::new();
    for mesh in &model.meshes {
        let Some(material) = model.materials.get(mesh.material_index as usize) else { continue };
        if !mask(&material.name) || material.mtd.to_ascii_lowercase().contains("[fg_") {
            continue;
        }
        let position = |i: i32| mesh.vertices.get(i as usize).map(|v| v.position);
        for &[a, b, c] in faces(mesh).as_chunks::<3>().0 {
            if let (Some(a), Some(b), Some(c)) = (position(a), position(b), position(c)) {
                surface.push([a, b, c])
            }
        }
    }
    surface
}

fn boundary(keys: &[Key], indices: &[i32]) -> HashSet<Key> {
    let mut edges = HashMap::<_, usize>::new();
    for &[i, j, k] in indices.as_chunks::<3>().0 {
        let [Some(a), Some(b), Some(c)] = [i, j, k].map(|index| keys.get(index as usize).copied()) else { continue };
        for (left, right) in [(a, b), (b, c), (c, a)] {
            *edges.entry((left.min(right), left.max(right))).or_default() += 1;
        }
    }
    edges.into_iter().filter(|(_, n)| *n == 1).flat_map(|((a, b), _)| [a, b]).collect()
}

pub fn snaps(mesh: &Mesh, surface: &[Triangle]) -> HashMap<usize, Vector3> {
    if surface.is_empty() {
        return HashMap::new();
    }
    let keys: Vec<_> = mesh.vertices.iter().map(|v| key(v.position)).collect();
    let open = boundary(&keys, &faces(mesh));
    let mut result = HashMap::new();
    for (index, v) in mesh.vertices.iter().enumerate() {
        if !open.contains(&keys[index]) {
            continue;
        }
        let p = v.position;
        let mut nearest = p;
        let mut best = REACH;
        for &triangle in surface {
            let q = closest(p, triangle);
            let distance = p.distance(q);
            if distance < best {
                best = distance;
                nearest = q
            }
        }
        if nearest != p {
            result.insert(index, nearest - p);
        }
    }
    result
}

// Closest point in each of the seven Voronoi regions. Same order as FaceMorpher.
fn closest(p: Vector3, [a, b, c]: Triangle) -> Vector3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1. / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_assets::flver::{flver2::FaceSet, Vertex};

    #[test]
    fn welded_edge_only_pulls_within_three_millimetres() {
        let p = Vector3::new;
        let mut mesh = Mesh::default();
        let points =
            [p(0., 0., 0.002), p(0., 1., 0.004), p(1., 0., 0.), p(1., 1., 0.), p(0.5, 0.5, 0.001), p(0., 0., 0.00201)];
        mesh.vertices = points.into_iter().map(|position| Vertex { position, ..Vertex::default() }).collect();
        mesh.face_sets.push(FaceSet { indices: vec![0, 1, 4, 1, 3, 4, 3, 2, 4, 2, 5, 4], ..Default::default() });
        let snaps = snaps(&mesh, &[[p(-1., -1., 0.), p(3., -1., 0.), p(-1., 3., 0.)]]);
        assert_eq!(snaps.len(), 2);
        for i in [0, 5] {
            assert!(snaps[&i].distance(-points[i]) < 1e-6);
        }
        assert!(mask("#17#"));
        assert!(!mask("#17#Skin"));
    }
}
