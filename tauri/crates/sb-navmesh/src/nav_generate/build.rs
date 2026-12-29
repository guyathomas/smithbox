//! Turn walkable polygons into Havok faces. Join T-junctions before merging short edges, then re-triangulate
//! any polygons that became concave. Point order, including unused points, is part of the file format parity.

use super::{
    check_count,
    geometry::{convex, ear_clip, turn},
    triangles::xz,
    Polygon,
};
use crate::nav_model::{compare_floats, NO_FACE};
use crate::nav_nvm::model::point_key;
use crate::nav_rules::bounds;
use sb_hkgeom::nav::{edge_flags, Aabb, NavEdge, NavFace, NavMesh};
use sb_io::{Error, Result, Vector3};
use std::collections::{HashMap, HashSet};

type Face = Vec<usize>;
const WELD: f32 = 0.001;

#[derive(Default)]
struct Weld {
    points: Vec<Vector3>,
    cells: HashMap<(i64, i64, i64), Vec<usize>>,
}

impl Weld {
    fn insert(&mut self, q: Vector3) -> Result<usize> {
        if ![q.x, q.y, q.z].into_iter().all(|x| x.abs() < 1e15) {
            return Err(Error::invalid_data("Invalid navigation mesh coordinate"));
        }
        let [cx, cy, cz] = [q.x, q.y, q.z].map(|x| (x / WELD).floor() as i64);
        for x in cx - 1..=cx + 1 {
            for y in cy - 1..=cy + 1 {
                for z in cz - 1..=cz + 1 {
                    if let Some(near) = self.cells.get(&(x, y, z)) {
                        for &i in near {
                            if self.points[i].distance_squared(q) <= WELD * WELD {
                                return Ok(i);
                            }
                        }
                    }
                }
            }
        }
        let i = self.points.len();
        self.points.push(q);
        self.cells.entry((cx, cy, cz)).or_default().push(i);
        Ok(i)
    }
}

fn fix_junctions(points: &[Vector3], faces: &mut [Face]) {
    let cell = |v: f32| (v / 2.).floor() as i32;
    let mut grid: HashMap<_, Vec<_>> = HashMap::new();
    for (i, &v) in points.iter().enumerate() {
        grid.entry((cell(v.x), cell(v.z))).or_default().push(i);
    }
    for face in faces {
        let mut k = 0;
        while k < face.len() {
            let (ia, ib) = (face[k], face[(k + 1) % face.len()]);
            k += 1;
            let (a, b) = (points[ia], points[ib]);
            let ab = b - a;
            let length = ab.length_squared();
            if length < 1e-8 {
                continue;
            }
            let mut between = Vec::new();
            let (lo, hi) = (a.min(b), a.max(b));
            let (x0, x1, z0, z1) = (cell(lo.x), cell(hi.x), cell(lo.z), cell(hi.z));
            let mut test = |v: usize| {
                if v == ia || v == ib {
                    return;
                }
                let t = (points[v] - a).dot(ab) / length;
                if t > 1e-4 && t < 1. - 1e-4 && (a + ab * t).distance_squared(points[v]) < 4e-6 {
                    between.push((t, v))
                }
            };
            if (u64::from(x1.abs_diff(x0)) + 1).saturating_mul(u64::from(z1.abs_diff(z0)) + 1) > 16384 {
                // Avoid walking an enormous, mostly empty X/Z rectangle on a long diagonal.
                for v in 0..points.len() {
                    test(v)
                }
            } else {
                for x in x0..=x1 {
                    for z in z0..=z1 {
                        if let Some(near) = grid.get(&(x, z)) {
                            for &v in near {
                                test(v)
                            }
                        }
                    }
                }
            }
            between.sort_by(|a, b| compare_floats(a.0, b.0));
            let count = between.len();
            face.splice(k..k, between.into_iter().map(|(_, v)| v));
            k += count;
        }
    }
}

fn merge_short_edges(points: &[Vector3], faces: &mut Vec<Face>) {
    let mut parent: Vec<_> = (0..points.len()).collect();
    fn find(parent: &mut [usize], mut v: usize) -> usize {
        while parent[v] != v {
            parent[v] = parent[parent[v]];
            v = parent[v];
        }
        v
    }
    for face in faces.iter() {
        for k in 0..face.len() {
            let a = find(&mut parent, face[k]);
            let b = find(&mut parent, face[(k + 1) % face.len()]);
            if a != b && points[a].distance_squared(points[b]) < 8.1e-5 {
                parent[a.max(b)] = a.min(b);
            }
        }
    }

    for face in faces.iter_mut() {
        for v in face.iter_mut() {
            *v = find(&mut parent, *v)
        }
        loop {
            let mut changed = false;
            let mut k = 0;
            while k < face.len() && face.len() >= 3 {
                let (next, after) = ((k + 1) % face.len(), (k + 2) % face.len());
                if face[k] == face[next] {
                    face.remove(next);
                    changed = true;
                } else if face[k] == face[after] {
                    face.remove(next.max(after));
                    face.remove(next.min(after));
                    changed = true;
                }
                k += 1;
            }
            if !changed {
                break;
            }
        }
    }
    faces.retain(|f| f.len() >= 3);
}

/// Fold the third point of a flat or backwards triangle into its neighbour's boundary.
fn absorb_slivers(points: &[Vector3], faces: &mut Vec<Face>) {
    for _ in 0..8 {
        let mut owner = HashMap::new();
        for (i, f) in faces.iter().enumerate() {
            for k in 0..f.len() {
                owner.insert((f[k], f[(k + 1) % f.len()]), i);
            }
        }
        let mut removed = HashSet::new();
        for i in 0..faces.len() {
            let f = &faces[i];
            if f.len() != 3 {
                continue;
            }
            let (mut longest, mut length) = (0, -1.);
            for k in 0..3 {
                let d = xz(points[f[k]] - points[f[(k + 1) % 3]]).length_squared();
                if d > length {
                    longest = k;
                    length = d
                }
            }
            let (a, b, c) = (f[longest], f[(longest + 1) % 3], f[(longest + 2) % 3]);
            let area = turn(points[a], points[b], points[c]);
            if area <= 0. && area.abs() >= 2e-3 * length {
                continue;
            }
            if let Some(&across) = owner.get(&(b, a)).filter(|&&v| v != i && !removed.contains(&v)) {
                let neighbour = &mut faces[across];
                let Some(at) =
                    (0..neighbour.len()).rfind(|&k| neighbour[k] == b && neighbour[(k + 1) % neighbour.len()] == a)
                else {
                    continue;
                };
                neighbour.insert(at + 1, c);
            }
            removed.insert(i);
        }
        if removed.is_empty() {
            break;
        }
        let mut i = 0;
        faces.retain(|_| {
            let keep = !removed.contains(&i);
            i += 1;
            keep
        });
    }
}

fn triangulate(points: &[Vector3], faces: Vec<Face>, only_triangles: bool) -> Vec<Face> {
    let mut result = Vec::with_capacity(faces.len());
    for face in faces {
        let corners: Polygon = face.iter().map(|&v| points[v]).collect();
        if convex(&corners) && (!only_triangles || corners.len() == 3) {
            result.push(face);
            continue;
        }
        let mut index = HashMap::new();
        for (&p, v) in corners.iter().zip(face) {
            index.entry(point_key(p)).or_insert(v);
        }
        for part in ear_clip(corners) {
            let indices: Face = part.into_iter().map(|q| index[&point_key(q)]).collect();
            if indices.iter().collect::<HashSet<_>>().len() == indices.len() {
                result.push(indices)
            }
        }
    }
    result
}

fn clockwise(points: &[Vector3], f: &Face) -> bool {
    let mut area = 0.;
    for (k, &v) in f.iter().enumerate() {
        let (a, b) = (points[v], points[f[(k + 1) % f.len()]]);
        area += a.x as f64 * b.z as f64 - b.x as f64 * a.z as f64;
    }
    area < 0.
}

pub(super) fn mesh(
    polygons: Vec<Polygon>,
    template: Option<&NavMesh>,
    only_triangles: bool,
) -> Result<(NavMesh, usize)> {
    let mut weld = Weld::default();
    let mut faces = Vec::with_capacity(polygons.len());
    for polygon in polygons {
        let mut corners = Vec::with_capacity(polygon.len());
        for q in polygon {
            let index = weld.insert(q)?;
            if corners.last() != Some(&index) {
                corners.push(index)
            }
        }
        if corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        if corners.len() >= 3 {
            faces.push(corners)
        }
    }
    let points = weld.points;
    fix_junctions(&points, &mut faces);
    merge_short_edges(&points, &mut faces);
    for _ in 0..3 {
        absorb_slivers(&points, &mut faces);
        faces = triangulate(&points, faces, only_triangles);
        check_count(faces.len())?;
    }
    let before = faces.len();
    faces.retain(|f| clockwise(&points, f));
    let dropped = before - faces.len();
    let w = template.map_or(1., |m| m.vertices.first().map_or(0., |v| v.w));
    let (lo, hi) = bounds(points.iter().copied());
    let mut mesh = NavMesh {
        face_data_striding: 1,
        edge_data_striding: 1,
        flags: template.map_or(0, |m| m.flags),
        user_data: template.map_or(0, |m| m.user_data),
        vertices: points.into_iter().map(|v| v.extend(w)).collect(),
        aabb: Aabb {
            min: lo.extend(template.map_or(1., |m| m.aabb.min.w)),
            max: hi.extend(template.map_or(1., |m| m.aabb.max.w)),
        },
        ..Default::default()
    };
    let mut by_side = HashMap::new();
    let mut owners = Vec::new();
    let original = template.and_then(|m| m.faces.first());
    for (i, corners) in faces.iter().enumerate() {
        let n = i16::try_from(corners.len()).map_err(|_| Error::invalid_data("Too many corners on generated face"))?;
        check_count(mesh.edges.len() + corners.len())?;
        mesh.faces.push(NavFace {
            start_edge_index: mesh.edges.len() as i32,
            num_edges: n,
            start_user_edge_index: -1,
            cluster_index: original.map_or(-1, |f| f.cluster_index),
            padding: original.map_or(0, |f| f.padding),
            ..Default::default()
        });
        mesh.face_data.push(0);
        for (k, &v) in corners.iter().enumerate() {
            let (a, b) = (v as i32, corners[(k + 1) % corners.len()] as i32);
            by_side.entry((a, b)).and_modify(|e| *e = None).or_insert(Some(mesh.edges.len()));
            mesh.edges.push(NavEdge {
                a,
                b,
                opposite_edge: NO_FACE,
                opposite_face: NO_FACE,
                flags: edge_flags::ORIGINAL,
                ..Default::default()
            });
            mesh.edge_data.push(0);
            owners.push(i);
        }
    }
    for (e, edge) in mesh.edges.iter_mut().enumerate() {
        let Some(&Some(other)) = by_side.get(&(edge.b, edge.a)) else { continue };
        if other != e && by_side[&(edge.a, edge.b)] == Some(e) {
            edge.opposite_edge = other as u32;
            edge.opposite_face = owners[other] as u32;
        }
    }
    Ok((mesh, dropped))
}
