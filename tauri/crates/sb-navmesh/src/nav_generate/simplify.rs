//! Fewer and larger triangles: short edges are taken out and slivers turned, as long as the faces stay on the collision and
//! the outline stays where it is.

use std::collections::HashSet;

use sb_io::{Vector2, Vector3};

use super::grid::Surface;
use super::polygon::{cross, flat_distance, min_angle, sign, Polygon};
use crate::nav_model::{compare_floats, distinct, max, min, Corners, NavGenParameters};

type Face = [usize; 3];

struct Simplifier<'a> {
    surface: &'a Surface<'a>,
    range: f32,
    error: f32,
    max_edge: f32,
    points: Vec<Vector3>,
    faces: Vec<Option<Face>>,
    /// Which way each face is wound
    signs: Vec<i32>,
    faces_of: Vec<Vec<usize>>,
}

/// Returns the triangles, and how many corners were taken out and edges turned.
pub(super) fn simplify(
    polygons: &[Polygon],
    surface: &Surface,
    parameters: &NavGenParameters,
) -> (Vec<Polygon>, [usize; 2]) {
    let mut corners = Corners::default();
    let mut faces = Vec::new();
    for polygon in polygons {
        let ids: Vec<_> = polygon.iter().map(|&at| corners.add(at)).collect();
        if let Some((&a, others)) = ids.split_first() {
            let triangles = others.windows(2).map(|pair| [a, pair[0], pair[1]]);
            faces.extend(triangles.filter(|&[a, b, c]| a != b && b != c && a != c));
        }
    }
    let points = corners.points;
    let mut faces_of = vec![Vec::new(); points.len()];
    for (f, face) in faces.iter().enumerate() {
        face.iter().for_each(|&v| faces_of[v].push(f));
    }
    let mut mesh = Simplifier {
        surface,
        range: parameters.surface_range(),
        error: max(0.01, parameters.simplify_error),
        max_edge: if parameters.max_edge_length > 0.0 { parameters.max_edge_length } else { 12.0 },
        signs: faces.iter().map(|&[a, b, c]| sign(cross(points[a], points[b], points[c]))).collect(),
        points,
        faces: faces.into_iter().map(Some).collect(),
        faces_of,
    };

    let mut removed = 0;
    for _ in 0..6 {
        let count = mesh.collapse_short_edges();
        removed += count;
        if count == 0 {
            break;
        }
    }
    let mut turned = 0;
    for _ in 0..4 {
        let count = mesh.turn_slivers();
        turned += count;
        if count == 0 {
            break;
        }
    }
    let triangles = mesh.faces.iter().flatten().map(|face| face.map(|v| mesh.points[v]).to_vec());
    (triangles.collect(), [removed, turned])
}

impl Simplifier<'_> {
    fn set_face(&mut self, f: usize, face: Option<Face>) {
        for v in self.faces[f].into_iter().flatten() {
            self.faces_of[v].retain(|&other| other != f);
        }
        for v in face.into_iter().flatten() {
            self.faces_of[v].push(f);
        }
        self.faces[f] = face;
    }

    fn faces_around(&self, v: usize) -> impl Iterator<Item = (usize, Face)> + '_ {
        self.faces_of[v].iter().filter_map(|&f| Some((f, self.faces[f]?)))
    }

    fn edge_faces(&self, a: usize, b: usize) -> Vec<(usize, Face)> {
        self.faces_around(a).filter(|(_, face)| face.contains(&b)).collect()
    }

    fn neighbours(&self, v: usize) -> Vec<usize> {
        distinct(self.faces_around(v).flat_map(|(_, face)| face).filter(|&other| other != v))
    }

    fn is_on_collision(&self, at: Vector3) -> bool {
        self.surface.nearest(at, self.range).is_some_and(|y| (y - at.y).abs() <= self.error)
    }

    fn fits([a, b, c]: [Vector3; 3], is_on_collision: impl Fn(Vector3) -> bool) -> bool {
        [(a + b + c) / 3.0, (a + b) / 2.0, (b + c) / 2.0, (c + a) / 2.0].into_iter().all(is_on_collision)
    }

    fn corners(&self, face: Face) -> [Vector3; 3] {
        face.map(|v| self.points[v])
    }

    /// Whether a face may take the place of another one.
    fn is_right(&self, sign_before: i32, corners @ [a, b, c]: [Vector3; 3]) -> bool {
        let area = cross(a, b, c);
        sign(area) == sign_before && area.abs() >= 1e-4 && Self::fits(corners, |at| self.is_on_collision(at))
    }

    fn collapse_short_edges(&mut self) -> usize {
        let mut seen = HashSet::new();
        let mut edges = Vec::new();
        for &[a, b, c] in self.faces.iter().flatten() {
            for [a, b] in [[a, b], [b, c], [c, a]].map(|[a, b]| [a.min(b), a.max(b)]) {
                if seen.insert([a, b]) {
                    edges.push((flat_distance(self.points[a], self.points[b]), [a, b]));
                }
            }
        }
        edges.sort_by(|a, b| compare_floats(a.0, b.0));
        let mut count = 0;
        for (_, [a, b]) in edges {
            // An earlier one can have taken it out
            if !self.edge_faces(a, b).is_empty() && (self.collapse(a, b) || self.collapse(b, a)) {
                count += 1;
            }
        }
        count
    }

    /// Moves a corner onto another one if that is possible.
    fn collapse(&mut self, from: usize, to: usize) -> bool {
        let shared = self.edge_faces(from, to);
        if !matches!(shared.len(), 1 | 2) {
            return false;
        }
        // Both may only have the far corners of the faces between them as common neighbours
        let far = shared.iter().flat_map(|(_, face)| *face).filter(|&v| v != from && v != to);
        let far: HashSet<_> = far.collect();
        let (around, around_to) = (self.neighbours(from), self.neighbours(to));
        if around.iter().copied().filter(|v| around_to.contains(v)).collect::<HashSet<_>>() != far {
            return false;
        }
        let border: Vec<_> = around.into_iter().filter(|&v| self.edge_faces(from, v).len() == 1).collect();
        if border.is_empty() {
            if shared.len() != 2 {
                return false;
            }
        } else {
            // One on the outline only moves along it, where it is straight
            let other = match border[..] {
                [first, second] if first == to => second,
                [first, second] if second == to => first,
                _ => return false,
            };
            if shared.len() != 1 || !self.is_straight(other, to, from) {
                return false;
            }
        }

        let removed = self.points[from];
        let target = self.points[to];
        let mut is_covered = false;
        let staying: Vec<_> = self.faces_around(from).filter(|face| !shared.contains(face)).collect();
        for &(f, before) in &staying {
            let face = before.map(|v| if v == from { to } else { v });
            let corners = self.corners(face);
            let is_long = |&v: &usize| v != to && flat_distance(target, self.points[v]) > self.max_edge;
            if min_angle(corners) < min(min_angle(self.corners(before)), 10.0)
                || face.iter().any(is_long)
                || !self.is_right(self.signs[f], corners)
            {
                return false;
            }
            if let Some(y) = height_in(corners, removed) {
                is_covered = true;
                if (y - removed.y).abs() > self.error {
                    return false;
                }
            }
        }
        // One inside must be under the new faces, or they are folded
        if border.is_empty() && !is_covered {
            return false;
        }
        for (f, _) in shared {
            self.set_face(f, None);
        }
        for (f, before) in staying {
            self.set_face(f, Some(before.map(|v| if v == from { to } else { v })));
        }
        true
    }

    /// Whether a corner is on the line between two others.
    fn is_straight(&self, a: usize, b: usize, corner: usize) -> bool {
        let [a, b, q] = self.corners([a, b, corner]);
        let along = Vector2::new(b.x - a.x, b.z - a.z);
        let length = along.length();
        if length < 1e-6 {
            return false;
        }
        let beside = (along.x * (q.z - a.z) - along.y * (q.x - a.x)).abs() / length;
        let t = (Vector2::new(q.x - a.x, q.z - a.z).dot(along) / (length * length)).clamp(0.0, 1.0);
        beside <= 0.03 && (a.y + (b.y - a.y) * t - q.y).abs() <= self.error
    }

    fn turn_slivers(&mut self) -> usize {
        let mut count = 0;
        for f1 in 0..self.faces.len() {
            for k in 0..3 {
                let Some(face) = self.faces[f1] else { break };
                let [s, t, c] = [0, 1, 2].map(|i| face[(k + i) % 3]);
                let &[first, second] = &self.edge_faces(s, t)[..] else { continue };
                let (f2, other) = if first.0 == f1 { second } else { first };
                let after_t = other.iter().position(|&v| v == t).map_or(0, |j| j + 1);
                let d = other[(after_t + 1) % 3];
                if other[after_t % 3] != s || c == d || !self.edge_faces(c, d).is_empty() {
                    continue;
                }
                let (new, new_other) = ([c, s, d], [d, t, c]);
                let narrowest = |faces: [Face; 2]| {
                    let [a, b] = faces.map(|face| min_angle(self.corners(face)));
                    min(a, b)
                };
                let is_better = narrowest([new, new_other]) > narrowest([[s, t, c], [t, s, d]]) + 1.0;
                let is_right = |face: Face| self.is_right(self.signs[f1], self.corners(face));
                if is_better
                    && flat_distance(self.points[c], self.points[d]) <= self.max_edge
                    && is_right(new)
                    && is_right(new_other)
                {
                    self.set_face(f1, Some(new));
                    self.set_face(f2, Some(new_other));
                    self.signs[f2] = self.signs[f1];
                    count += 1;
                }
            }
        }
        count
    }
}

/// The height of a triangle at a point inside of it, seen from above.
fn height_in([a, b, c]: [Vector3; 3], at: Vector3) -> Option<f32> {
    const NEAR: f32 = 1e-4;
    let area = cross(a, b, c);
    if area.abs() < 1e-9 {
        return None;
    }
    let (first, second) = (cross(b, c, at) / area, cross(c, a, at) / area);
    let third = 1.0 - first - second;
    let is_in = first >= -NEAR && second >= -NEAR && third >= -NEAR;
    is_in.then_some(first * a.y + second * b.y + third * c.y)
}
