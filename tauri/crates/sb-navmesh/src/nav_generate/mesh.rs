//! Making a navmesh of polygons, laid out as the game's are: corners that meet are one vertex, faces share whole edges, and
//! there are no slivers.

use std::collections::{HashMap, HashSet};

use sb_hkgeom::nav::{edge_flags, Aabb, NavEdge, NavFace, NavMesh};
use sb_io::Vector3;

use super::polygon::{clip_ears, flat, is_convex, place, turn, Polygon};
use crate::nav_model::{compare_floats, distinct, max, min, NO_FACE};

/// The corners of a face, as numbers of points.
type Corners = Vec<usize>;

/// Makes the mesh, with the values that say nothing about its shape from a template. Returns also how many faces had to be
/// left out.
pub(super) fn build(polygons: &[Polygon], template: Option<&NavMesh>, only_triangles: bool) -> (NavMesh, usize) {
    let (points, mut faces) = weld(polygons);
    insert_corners_on_edges(&points, &mut faces);
    collapse_short_edges(&points, &mut faces);
    faces.iter_mut().for_each(remove_spikes);
    faces.retain(|face| face.len() >= 3);
    // Each step can leave work for the other
    for _ in 0..3 {
        faces = dissolve_slivers(&points, faces);
        faces = faces.into_iter().flat_map(|face| cut_bent(&points, face, only_triangles)).collect();
    }
    let count = faces.len();
    // One that is still upside down is worse than a gap
    faces.retain(|face| {
        let edges = (0..face.len()).map(|k| [points[face[k]], points[face[(k + 1) % face.len()]]]);
        let area =
            edges.fold(0.0, |area, [a, b]| area + (f64::from(a.x) * f64::from(b.z) - f64::from(b.x) * f64::from(a.z)));
        // NaN stays
        area < 0.0 || area.is_nan()
    });
    let left_out = count - faces.len();
    (lay_out(&points, &faces, template), left_out)
}

/// Makes corners within a millimetre of each other one point.
fn weld(polygons: &[Polygon]) -> (Vec<Vector3>, Vec<Corners>) {
    const NEAR: f32 = 0.001;
    let mut points: Vec<Vector3> = Vec::new();
    let mut cells = HashMap::<[i64; 3], Vec<usize>>::new();
    let mut point = |at: Vector3| {
        // Two that meet can be in different cells
        let [cx, cy, cz] = [at.x, at.y, at.z].map(|value| (value / NEAR).floor() as i64);
        let around = |c: i64| c.saturating_sub(1)..=c.saturating_add(1);
        for cell in around(cx).flat_map(|x| around(cy).flat_map(move |y| around(cz).map(move |z| [x, y, z]))) {
            let near = cells.get(&cell).into_iter().flatten();
            if let Some(&known) = near.into_iter().find(|&&known| points[known].distance_squared(at) <= NEAR * NEAR) {
                return known;
            }
        }
        points.push(at);
        cells.entry([cx, cy, cz]).or_default().push(points.len() - 1);
        points.len() - 1
    };
    let mut faces = Vec::new();
    for polygon in polygons {
        let mut corners: Corners = polygon.iter().map(|&at| point(at)).collect();
        corners.dedup();
        if corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        if corners.len() >= 3 {
            faces.push(corners);
        }
    }
    (points, faces)
}

/// Puts the points on an edge of another face into that edge.
fn insert_corners_on_edges(points: &[Vector3], faces: &mut [Corners]) {
    const CELL: f32 = 2.0;
    let cell = |at: f32| (at / CELL).floor() as i32;
    let mut cells = HashMap::<[i32; 2], Vec<usize>>::new();
    for (v, point) in points.iter().enumerate() {
        cells.entry([cell(point.x), cell(point.z)]).or_default().push(v);
    }
    for face in faces {
        let mut k = 0;
        while k < face.len() {
            let (from, to) = (face[k], face[(k + 1) % face.len()]);
            k += 1;
            let (a, b) = (points[from], points[to]);
            let along = b - a;
            let length = along.length_squared();
            if length < 1e-8 {
                continue;
            }
            let mut between = Vec::new();
            for x in cell(min(a.x, b.x))..=cell(max(a.x, b.x)) {
                for z in cell(min(a.z, b.z))..=cell(max(a.z, b.z)) {
                    for &v in cells.get(&[x, z]).into_iter().flatten().filter(|&&v| v != from && v != to) {
                        let t = (points[v] - a).dot(along) / length;
                        if t > 1e-4 && t < 1.0 - 1e-4 && (a + along * t).distance_squared(points[v]) < 4e-6 {
                            between.push((t, v));
                        }
                    }
                }
            }
            between.sort_by(|a, b| compare_floats(a.0, b.0));
            let between = distinct(between.into_iter().map(|(_, v)| v));
            let count = between.len();
            face.splice(k..k, between);
            k += count;
        }
    }
}

/// Makes the ends of edges shorter than 9 mm one point, in all faces at once.
fn collapse_short_edges(points: &[Vector3], faces: &mut [Corners]) {
    fn find(parents: &mut [usize], mut v: usize) -> usize {
        while parents[v] != v {
            parents[v] = parents[parents[v]];
            v = parents[v];
        }
        v
    }
    let mut parents: Vec<_> = (0..points.len()).collect();
    for face in faces.iter() {
        for k in 0..face.len() {
            let [a, b] = [face[k], face[(k + 1) % face.len()]].map(|v| find(&mut parents, v));
            if a != b && points[a].distance_squared(points[b]) < 8.1e-5 {
                parents[a.max(b)] = a.min(b);
            }
        }
    }
    for v in faces.iter_mut().flatten() {
        *v = find(&mut parents, *v);
    }
}

/// Takes out repeated corners, and those that go out and straight back.
fn remove_spikes(face: &mut Corners) {
    let mut is_changed = true;
    while is_changed && face.len() >= 3 {
        is_changed = false;
        let mut k = 0;
        while k < face.len() && face.len() >= 3 {
            let (next, after) = ((k + 1) % face.len(), (k + 2) % face.len());
            if face[k] == face[next] {
                face.remove(next);
                is_changed = true;
            } else if face[k] == face[after] {
                face.remove(next.max(after));
                face.remove(next.min(after));
                is_changed = true;
            }
            k += 1;
        }
    }
}

/// Takes out triangles that are nearly flat or wound the wrong way. The far corner of one goes into the face across its
/// longest edge, so that the faces around it still meet.
fn dissolve_slivers(points: &[Vector3], mut faces: Vec<Corners>) -> Vec<Corners> {
    for _ in 0..8 {
        let mut owners = HashMap::new();
        for (i, face) in faces.iter().enumerate() {
            owners.extend((0..face.len()).map(|k| ((face[k], face[(k + 1) % face.len()]), i)));
        }
        let mut removed = HashSet::new();
        for i in 0..faces.len() {
            let &[a, b, c] = &faces[i][..] else { continue };
            if removed.contains(&i) {
                continue;
            }
            let length = |a: usize, b: usize| flat(points[a]).distance_squared(flat(points[b]));
            let mut longest = ([a, b, c], length(a, b));
            for corners @ [a, b, _] in [[b, c, a], [c, a, b]] {
                if length(a, b) > longest.1 {
                    longest = (corners, length(a, b));
                }
            }
            let ([a, b, c], length) = longest;
            let turn = turn(points[a], points[b], points[c]);
            let is_flat = turn.abs() < 2e-3 * length;
            if turn <= 0.0 && !is_flat {
                continue;
            }
            if let Some(&across) = owners.get(&(b, a)).filter(|&across| *across != i && !removed.contains(across)) {
                let face = &mut faces[across];
                let at = (0..face.len()).rev().find(|&k| face[k] == b && face[(k + 1) % face.len()] == a);
                let Some(at) = at else { continue };
                face.insert(at + 1, c);
            }
            removed.insert(i);
        }
        if removed.is_empty() {
            break;
        }
        let mut i = 0..;
        faces.retain(|_| !i.next().is_some_and(|i| removed.contains(&i)));
    }
    faces
}

/// Cuts a face that bends in, or that isn't a triangle if only those are wanted, into triangles. Its edges stay.
fn cut_bent(points: &[Vector3], face: Corners, only_triangles: bool) -> Vec<Corners> {
    let corners: Vec<_> = face.iter().map(|&v| points[v]).collect();
    if is_convex(&corners) && (!only_triangles || corners.len() == 3) {
        return vec![face];
    }
    let mut by_place = HashMap::new();
    for (&corner, &v) in corners.iter().zip(&face) {
        by_place.entry(place(corner)).or_insert(v);
    }
    let pieces = clip_ears(&corners).into_iter().map(|piece| piece.iter().map(|&at| by_place[&place(at)]).collect());
    pieces.filter(|piece: &Corners| piece.iter().collect::<HashSet<_>>().len() == piece.len()).collect()
}

fn lay_out(points: &[Vector3], faces: &[Corners], template: Option<&NavMesh>) -> NavMesh {
    let w = template.and_then(|template| template.vertices.first()).map_or(1.0, |vertex| vertex.w);
    let face_template = template.and_then(|template| template.faces.first());
    let mut mesh = NavMesh {
        face_data_striding: 1,
        edge_data_striding: 1,
        flags: template.map_or(0, |template| template.flags),
        user_data: template.map_or(0, |template| template.user_data),
        vertices: points.iter().map(|point| point.extend(w)).collect(),
        face_data: vec![0; faces.len()],
        ..NavMesh::default()
    };
    // An edge that two faces have the same way round can't have an opposite one
    let mut by_ends = HashMap::<_, Option<usize>>::new();
    let mut owners = Vec::new();
    for (f, corners) in faces.iter().enumerate() {
        mesh.faces.push(NavFace {
            start_edge_index: mesh.edges.len() as i32,
            start_user_edge_index: -1,
            num_edges: corners.len() as i16,
            num_user_edges: 0,
            cluster_index: face_template.map_or(-1, |face| face.cluster_index),
            padding: face_template.map_or(0, |face| face.padding),
        });
        for (k, &a) in corners.iter().enumerate() {
            let b = corners[(k + 1) % corners.len()];
            let e = mesh.edges.len();
            by_ends.entry((a, b)).and_modify(|edge| *edge = None).or_insert(Some(e));
            mesh.edges.push(NavEdge {
                a: a as i32,
                b: b as i32,
                opposite_edge: NO_FACE,
                opposite_face: NO_FACE,
                flags: edge_flags::ORIGINAL,
                ..NavEdge::default()
            });
            owners.push((f, a, b));
        }
    }
    mesh.edge_data = vec![0; mesh.edges.len()];
    let only = |a: usize, b: usize| by_ends.get(&(a, b)).copied().flatten();
    for (e, &(_, a, b)) in owners.iter().enumerate() {
        if let Some(other) = only(b, a).filter(|&other| other != e && only(a, b) == Some(e)) {
            mesh.edges[e].opposite_edge = other as u32;
            mesh.edges[e].opposite_face = owners[other].0 as u32;
        }
    }
    let [low, high] = template.map_or([1.0; 2], |template| [template.aabb.min.w, template.aabb.max.w]);
    mesh.aabb = bounds(points.iter().copied(), [low, high]);
    mesh
}

pub(super) fn bounds(points: impl IntoIterator<Item = Vector3>, [low_w, high_w]: [f32; 2]) -> Aabb {
    let none = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
    let (low, high) = points.into_iter().fold(none, |(low, high), point| (low.min(point), high.max(point)));
    Aabb { min: low.extend(low_w), max: high.extend(high_w) }
}
