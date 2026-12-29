//! Collapse short edges without closing a hole, moving a boundary corner or cutting through a step.

use super::{
    surface::Surface,
    triangles::{cross, improves, length, min_angle, xz, Faces},
    GenerateStats, Polygon,
};
use crate::nav_model::{compare_floats, NavGenParameters};
use indexmap::IndexSet;
use sb_io::Vector3;
use std::collections::HashSet;

type Face = [usize; 3];

struct Mesh<'a> {
    points: Vec<Vector3>,
    faces: Vec<Option<Face>>,
    signs: Vec<f32>,
    incident: Vec<Vec<usize>>,
    surface: &'a Surface<'a>,
    range: f32,
    error: f32,
    max_edge: f32,
}

fn height_in([a, b, c]: [Vector3; 3], q: Vector3) -> Option<f32> {
    let d = cross(a, b, c);
    if d.abs() < 1e-9 {
        return None;
    }
    let (u, v) = (cross(b, c, q) / d, cross(c, a, q) / d);
    let w = 1. - u - v;
    (u >= -1e-4 && v >= -1e-4 && w >= -1e-4).then_some(u * a.y + v * b.y + w * c.y)
}

impl Mesh<'_> {
    fn set(&mut self, f: usize, face: Option<Face>) {
        if let Some(old) = self.faces[f] {
            for v in old {
                self.incident[v].retain(|&j| j != f)
            }
        }
        self.faces[f] = face;
        if let Some(new) = face {
            for v in new {
                self.incident[v].push(f)
            }
        }
    }

    fn edge_faces(&self, a: usize, b: usize) -> Vec<usize> {
        self.incident[a].iter().copied().filter(|&f| self.faces[f].unwrap().contains(&b)).collect()
    }

    fn neighbours(&self, v: usize) -> HashSet<usize> {
        self.incident[v].iter().flat_map(|&f| self.faces[f].unwrap()).filter(|&w| w != v).collect()
    }

    fn fits(&self, [a, b, c]: [Vector3; 3]) -> bool {
        [(a + b + c) / 3., (a + b) / 2., (b + c) / 2., (c + a) / 2.]
            .into_iter()
            .all(|q| self.surface.nearest(q, self.range).is_some_and(|y| (y - q.y).abs() <= self.error))
    }

    /// Test moving u onto v. Read every affected face first so a rejected collapse leaves its one-ring intact.
    fn collapse(&mut self, u: usize, v: usize) -> bool {
        let shared = self.edge_faces(u, v);
        if !matches!(shared.len(), 1 | 2) {
            return false;
        }
        let thirds: HashSet<_> =
            shared.iter().flat_map(|&f| self.faces[f].unwrap()).filter(|&w| w != u && w != v).collect();
        let neighbours = self.neighbours(u);
        if !neighbours.intersection(&self.neighbours(v)).copied().collect::<HashSet<_>>().eq(&thirds) {
            return false;
        }
        let boundary: Vec<_> = neighbours.into_iter().filter(|&w| self.edge_faces(u, w).len() == 1).collect();
        let (target, q) = (self.points[v], self.points[u]);
        if !boundary.is_empty() {
            if boundary.len() != 2 || !boundary.contains(&v) || shared.len() != 1 {
                return false;
            }
            let w = *boundary.iter().find(|&&w| w != v).unwrap();
            let a = self.points[w];
            let ab = xz(target - a);
            let len = ab.length();
            if len < 1e-6 {
                return false;
            }
            let off = ab.cross(xz(q - a)).abs() / len;
            let t = (xz(q - a).dot(ab) / (len * len)).clamp(0., 1.);
            if off > 0.03 || (a.y + (target.y - a.y) * t - q.y).abs() > self.error {
                return false;
            }
        } else if shared.len() != 2 {
            return false;
        }

        let mut covered = false;
        let mut replacements = Vec::new();
        for &f in &self.incident[u] {
            if shared.contains(&f) {
                continue;
            }
            let old = self.faces[f].unwrap();
            let face = old.map(|x| if x == u { v } else { x });
            let corners = face.map(|x| self.points[x]);
            let [a, b, c] = corners;
            if cross(a, b, c) * self.signs[f] < 1e-4 {
                return false;
            }
            let before = min_angle(old.map(|x| self.points[x]));
            if min_angle(corners) < before.min(10.) {
                return false;
            }
            if corners.iter().any(|&x| length(target, x) > self.max_edge) || !self.fits(corners) {
                return false;
            }
            if let Some(y) = height_in(corners, q) {
                covered = true;
                if (y - q.y).abs() > self.error {
                    return false;
                }
            }
            replacements.push((f, face));
        }
        if boundary.is_empty() && !covered {
            return false;
        }
        for f in shared {
            self.set(f, None)
        }
        for (f, face) in replacements {
            self.set(f, Some(face))
        }
        true
    }

    fn collapse_pass(&mut self) -> usize {
        let mut edges = IndexSet::new();
        for f in self.faces.iter().flatten() {
            for k in 0..3 {
                let (a, b) = (f[k], f[(k + 1) % 3]);
                edges.insert((a.min(b), a.max(b)));
            }
        }
        // Stable ties matter on a regular grid. Earlier collapses can change the validity of later ones.
        let mut edges: Vec<_> = edges.into_iter().collect();
        let dist = |&(a, b): &(usize, usize)| length(self.points[a], self.points[b]);
        edges.sort_by(|a, b| compare_floats(dist(a), dist(b)));
        edges.into_iter().filter(|&(a, b)| self.collapse(a, b) || self.collapse(b, a)).count()
    }

    fn flip_pass(&mut self) -> usize {
        let mut count = 0;
        for f in 0..self.faces.len() {
            for k in 0..3 {
                let Some(face) = self.faces[f] else { break };
                let (s, t, c) = (face[k], face[(k + 1) % 3], face[(k + 2) % 3]);
                let pair = self.edge_faces(s, t);
                if pair.len() != 2 {
                    continue;
                }
                let other = if pair[0] == f { pair[1] } else { pair[0] };
                let h = self.faces[other].unwrap();
                let j = h.iter().position(|&v| v == t).unwrap();
                if h[(j + 1) % 3] != s {
                    continue;
                }
                let d = h[(j + 2) % 3];
                if d == c || !self.edge_faces(c, d).is_empty() {
                    continue;
                }
                let quad = [s, t, c, d].map(|v| self.points[v]);
                if !improves(quad, self.signs[f], self.max_edge) {
                    continue;
                }
                let [a, b, u, v] = quad;
                if !self.fits([u, a, v]) || !self.fits([v, b, u]) {
                    continue;
                }
                self.set(f, Some([c, s, d]));
                self.set(other, Some([d, t, c]));
                self.signs[other] = self.signs[f];
                count += 1;
            }
        }
        count
    }
}

pub(super) fn run(
    polygons: Vec<Polygon>,
    surface: &Surface,
    p: &NavGenParameters,
    stats: &mut GenerateStats,
) -> Vec<Polygon> {
    let Faces { points, faces, signs } = Faces::new(polygons);
    let mut incident = vec![Vec::new(); points.len()];
    for (i, &face) in faces.iter().enumerate() {
        for v in face {
            incident[v].push(i)
        }
    }
    let mut mesh = Mesh {
        points,
        faces: faces.into_iter().map(Some).collect(),
        signs,
        incident,
        surface,
        range: p.max_climb + 2. * p.cell_height,
        error: p.simplify_error.max(0.01),
        max_edge: if p.max_edge_length > 0. { p.max_edge_length } else { 12. },
    };
    for _ in 0..6 {
        let count = mesh.collapse_pass();
        if count == 0 {
            break;
        }
        stats.simplified_vertices += count;
    }
    for _ in 0..4 {
        let count = mesh.flip_pass();
        if count == 0 {
            break;
        }
        stats.flipped_edges += count;
    }
    mesh.faces.into_iter().flatten().map(|f| f.map(|v| mesh.points[v]).to_vec()).collect()
}
