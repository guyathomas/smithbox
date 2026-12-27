//! A mesh of an NGP while strips are being cut into it. Removed faces leave a gap, so that numbers stay.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use sb_io::{Vector2, Vector3};
use sb_nav::ngp::{Face, Mesh};

use super::flags::DEFAULT_LEVEL;
use super::geometry::{corners, vertices_of};
use crate::nav_model::distinct;

/// A point this near to a vertex is on it.
pub const VERTEX_SNAP: f32 = 0.03;
/// A point this near to an edge is on it.
const EDGE_SNAP: f32 = 0.01;
/// How near the corners of a cut are to the vertices they are put on.
pub const CORNER_SNAP: f32 = 0.10;

#[derive(Debug, Clone)]
pub struct WorkMesh {
    pub vertices: Vec<Vector3>,
    pub faces: Vec<Option<[usize; 3]>>,
    pub flags: Vec<u32>,
    faces_of: Vec<Vec<usize>>,
    runtime_slot: i32,
}

/// A place on a mesh, with the edge it is on if it's at the border.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Location {
    pub face: usize,
    pub edge: Option<[usize; 2]>,
    pub point: Vector3,
}

/// A polygon that was cut into a mesh.
pub struct Cut {
    /// The vertices at its corners
    pub corners: Vec<usize>,
    /// All vertices around it
    pub around: Vec<usize>,
    pub faces: Vec<usize>,
}

/// A point seen from above.
pub fn flat(v: Vector3) -> Vector2 {
    Vector2::new(v.x, v.z)
}

fn orient(a: Vector2, b: Vector2, c: Vector2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Whether two lines cross between their ends.
fn cross(a: Vector2, b: Vector2, c: Vector2, d: Vector2) -> bool {
    const NEAR: f32 = 1e-7;
    let is_split = |first: f32, second: f32| (first > NEAR && second < -NEAR) || (first < -NEAR && second > NEAR);
    is_split(orient(a, b, c), orient(a, b, d)) && is_split(orient(c, d, a), orient(c, d, b))
}

/// How far a point is from a line, and where along it the nearest place is, from 0 to 1.
fn segment_distance(p: Vector2, a: Vector2, b: Vector2) -> (f32, f32) {
    let along = b - a;
    let length = along.length_squared();
    let t = if length < 1e-12 { 0.0 } else { ((p - a).dot(along) / length).clamp(0.0, 1.0) };
    (p.distance(a + along * t), t)
}

fn sides([a, b, c]: [usize; 3]) -> [[usize; 2]; 3] {
    [[a, b], [b, c], [c, a]]
}

impl WorkMesh {
    /// The mesh without faces that have a vertex that isn't there.
    pub fn new(mesh: &Mesh) -> Self {
        let mut work = Self {
            vertices: mesh.vertices.clone(),
            faces: Vec::new(),
            flags: Vec::new(),
            faces_of: vec![Vec::new(); mesh.vertices.len()],
            runtime_slot: mesh.runtime_slot,
        };
        for (f, face) in mesh.faces.iter().enumerate() {
            if corners(face, &mesh.vertices).is_some() {
                let flags = mesh.face_flags.get(f).copied().unwrap_or(DEFAULT_LEVEL);
                work.add_face(vertices_of(face).map(|v| v as usize), flags);
            }
        }
        work
    }

    /// The mesh with only the vertices that faces have, in the order they have them.
    pub fn finish(&self) -> Mesh {
        let mut mesh = Mesh { runtime_slot: self.runtime_slot, ..Mesh::default() };
        let mut numbers = HashMap::new();
        for (face, &flags) in self.faces.iter().zip(&self.flags) {
            let Some(face) = face else { continue };
            let [v1, v2, v3] = face.map(|v| {
                *numbers.entry(v).or_insert_with(|| {
                    mesh.vertices.push(self.vertices[v]);
                    mesh.vertices.len() as i16 - 1
                })
            });
            mesh.faces.push(Face { v1, v2, v3, ..Face::default() });
            mesh.face_flags.push(flags);
        }
        mesh
    }

    pub fn add_vertex(&mut self, at: Vector3) -> usize {
        self.vertices.push(at);
        self.faces_of.push(Vec::new());
        self.vertices.len() - 1
    }

    pub fn add_face(&mut self, face: [usize; 3], flags: u32) -> usize {
        let f = self.faces.len();
        self.faces.push(None);
        self.flags.push(flags);
        self.set_face(f, face);
        f
    }

    fn set_face(&mut self, f: usize, face: [usize; 3]) {
        self.remove_face(f);
        self.faces[f] = Some(face);
        face.into_iter().for_each(|v| self.faces_of[v].push(f));
    }

    pub fn remove_face(&mut self, f: usize) {
        for v in self.faces[f].take().into_iter().flatten() {
            if let Some(i) = self.faces_of[v].iter().position(|&other| other == f) {
                self.faces_of[v].remove(i);
            }
        }
    }

    /// A face that isn't removed.
    fn face(&self, f: usize) -> [usize; 3] {
        self.faces[f].unwrap_or_default()
    }

    fn live_faces(&self) -> impl Iterator<Item = (usize, [usize; 3])> + '_ {
        self.faces.iter().enumerate().filter_map(|(f, face)| Some((f, (*face)?)))
    }

    /// The faces on an edge.
    pub fn edge_faces(&self, [a, b]: [usize; 2]) -> Vec<usize> {
        self.faces_of[a].iter().copied().filter(|&f| self.face(f).contains(&b)).collect()
    }

    fn has_edge(&self, a: usize, b: usize) -> bool {
        self.faces_of[a].iter().any(|&f| self.face(f).contains(&b))
    }

    /// The corner of a face that isn't on an edge of it.
    fn third(&self, f: usize, a: usize, b: usize) -> usize {
        self.face(f).into_iter().find(|&v| v != a && v != b).unwrap_or(a)
    }

    /// Whether a face goes from one vertex to another, and not the other way.
    pub fn has_directed(&self, f: usize, a: usize, b: usize) -> bool {
        sides(self.face(f)).contains(&[a, b])
    }

    pub fn corners(&self, f: usize) -> [Vector3; 3] {
        self.face(f).map(|v| self.vertices[v])
    }

    fn flat(&self, v: usize) -> Vector2 {
        flat(self.vertices[v])
    }

    fn is_floor(&self, f: usize) -> bool {
        let [a, b, c] = self.corners(f);
        let normal = (b - a).cross(c - a);
        let length = normal.length();
        length > 1e-6 && normal.y.abs() / length > 0.5
    }

    /// How high a face is at a point seen from above. `None` beside the face.
    fn height_in(&self, f: usize, p: Vector2) -> Option<f32> {
        const NEAR: f32 = 1e-4;
        let corners = self.corners(f);
        let [a, b, c] = corners.map(flat);
        let area = orient(a, b, c);
        if area.abs() < 1e-9 {
            return None;
        }
        let (first, second) = (orient(b, c, p) / area, orient(c, a, p) / area);
        let third = 1.0 - first - second;
        let is_in = first >= -NEAR && second >= -NEAR && third >= -NEAR;
        is_in.then(|| first * corners[0].y + second * corners[1].y + third * corners[2].y)
    }

    /// The floor above or below a point, of the heights that are accepted the nearest to one, or else an open edge that is no
    /// farther away than `snap`.
    pub fn locate(&self, p: Vector2, near: f32, accept: &dyn Fn(f32) -> bool, snap: f32) -> Option<Location> {
        let mut best = (None, f32::MAX);
        for (face, _) in self.live_faces().filter(|&(f, _)| self.is_floor(f)) {
            let Some(y) = self.height_in(face, p).filter(|&y| accept(y)) else { continue };
            let score = (y - near).abs();
            if score < best.1 {
                best = (Some(Location { face, edge: None, point: Vector3::new(p.x, y, p.y) }), score);
            }
        }
        best.0.or_else(|| self.locate_open_edge(p, near, accept, snap).filter(|_| snap > 0.0))
    }

    /// The nearest open edge that is nearer than `snap`. Of two at the same distance it is the one with the better height.
    pub fn locate_open_edge(&self, p: Vector2, near: f32, accept: &dyn Fn(f32) -> bool, snap: f32) -> Option<Location> {
        const SAME: f32 = 1e-4;
        let mut best: (Option<Location>, f32) = (None, snap);
        for (f, face) in self.live_faces() {
            for edge in sides(face) {
                if self.edge_faces(edge).len() != 1 {
                    continue;
                }
                let [a, b] = edge.map(|v| self.vertices[v]);
                let (distance, t) = segment_distance(p, flat(a), flat(b));
                let point = a.lerp(b, t);
                if !accept(point.y) {
                    continue;
                }
                let is_better = || {
                    best.0.is_some_and(|best| (point.y - near).abs() < (best.point.y - near).abs())
                        && (distance - best.1).abs() <= SAME
                };
                if distance < best.1 - SAME || is_better() {
                    best = (Some(Location { face: f, edge: Some(edge), point }), distance);
                }
            }
        }
        best.0
    }

    /// Puts a vertex at a place, or takes the one that is there already.
    pub fn insert(&mut self, location: Location, vertex_snap: f32) -> usize {
        let Location { face, edge, point } = location;
        let p = flat(point);
        if vertex_snap > VERTEX_SNAP {
            let mut nearest = (None, vertex_snap);
            for (v, vertex) in self.vertices.iter().enumerate() {
                let distance = flat(*vertex).distance(p);
                if !self.faces_of[v].is_empty() && (vertex.y - point.y).abs() <= 0.3 && distance < nearest.1 {
                    nearest = (Some(v), distance);
                }
            }
            if let Some(vertex) = nearest.0 {
                return vertex;
            }
        }
        let is_on = |v: &usize| self.flat(*v).distance(p) < VERTEX_SNAP;
        if let Some(edge) = edge {
            return edge.into_iter().find(is_on).unwrap_or_else(|| self.split_edge(edge, point));
        }
        let corners = self.face(face);
        if let Some(vertex) = corners.into_iter().find(is_on) {
            return vertex;
        }
        for edge in sides(corners) {
            let [a, b] = edge.map(|v| self.vertices[v]);
            let (distance, t) = segment_distance(p, flat(a), flat(b));
            if distance < EDGE_SNAP {
                return self.split_edge(edge, a.lerp(b, t));
            }
        }
        self.split_face(face, point)
    }

    fn split_edge(&mut self, [a, b]: [usize; 2], at: Vector3) -> usize {
        let vertex = self.add_vertex(at);
        for f in self.edge_faces([a, b]) {
            let (start, end) = if self.has_directed(f, a, b) { (a, b) } else { (b, a) };
            let other = self.third(f, a, b);
            self.set_face(f, [start, vertex, other]);
            self.add_face([vertex, end, other], self.flags[f]);
        }
        vertex
    }

    fn split_face(&mut self, f: usize, at: Vector3) -> usize {
        let vertex = self.add_vertex(at);
        let [a, b, c] = self.face(f);
        self.set_face(f, [a, b, vertex]);
        self.add_face([b, c, vertex], self.flags[f]);
        self.add_face([c, a, vertex], self.flags[f]);
        vertex
    }

    /// The edges that a line between two vertices crosses on its way. `None` if it leaves the mesh.
    fn crossed(&self, a: usize, b: usize) -> Option<Vec<[usize; 2]>> {
        let (from, to) = (self.flat(a), self.flat(b));
        let is_crossed = |u: usize, w: usize| cross(from, to, self.flat(u), self.flat(w));
        let mut previous = None;
        let mut crossed = Vec::new();
        for &f in &self.faces_of[a] {
            let others: Vec<_> = self.face(f).into_iter().filter(|&v| v != a).collect();
            if let [u, w] = others[..] {
                if is_crossed(u, w) {
                    (previous, crossed) = (Some(f), vec![[u, w]]);
                    break;
                }
            }
        }
        let mut previous = previous?;
        for _ in 0..100_000 {
            let [u, w] = *crossed.last()?;
            let [next] = self.edge_faces([u, w]).into_iter().filter(|&f| f != previous).collect::<Vec<_>>()[..] else {
                return None;
            };
            let other = self.third(next, u, w);
            if other == b {
                return Some(crossed);
            }
            let edge = [[u, other], [w, other]].into_iter().find(|&[u, w]| is_crossed(u, w))?;
            crossed.push(edge);
            previous = next;
        }
        None
    }

    /// The other two corners of the faces on an edge, if the edge can go between those instead.
    fn flipped(&self, u: usize, w: usize) -> Option<[usize; 2]> {
        let [first, second] = self.edge_faces([u, w])[..] else { return None };
        if self.has_directed(first, u, w) == self.has_directed(second, u, w) {
            return None;
        }
        let [c, d] = [first, second].map(|f| self.third(f, u, w));
        let can = c != d && !self.has_edge(c, d) && cross(self.flat(c), self.flat(d), self.flat(u), self.flat(w));
        can.then_some([c, d])
    }

    fn flip(&mut self, [u, w]: [usize; 2]) {
        let [first, second] = self.edge_faces([u, w])[..] else { return };
        let (start, end) = if self.has_directed(first, u, w) { (u, w) } else { (w, u) };
        let [c, d] = [first, second].map(|f| self.third(f, u, w));
        self.set_face(first, [c, start, d]);
        self.set_face(second, [d, end, c]);
    }

    /// Turns edges until there is one between two vertices. The mesh is changed even if that fails.
    pub fn recover(&mut self, a: usize, b: usize) -> bool {
        if a == b {
            return false;
        }
        let (from, to) = (self.flat(a), self.flat(b));
        for turn in 0..1000 {
            if self.has_edge(a, b) {
                return true;
            }
            let Some(crossed) = self.crossed(a, b) else { return false };
            let can_flip: Vec<_> = crossed.iter().filter_map(|&[u, w]| Some(([u, w], self.flipped(u, w)?))).collect();
            // One that is out of the way after it, or else any, in turn, so that it doesn't go in circles
            let is_away = |&&(_, [c, d]): &&([usize; 2], [usize; 2])| {
                [c, d].iter().any(|&v| v == a || v == b) || !cross(from, to, self.flat(c), self.flat(d))
            };
            let any = || can_flip.get(turn % can_flip.len().max(1));
            let Some(&(edge, _)) = can_flip.iter().find(is_away).or_else(any) else { return false };
            self.flip(edge);
        }
        self.has_edge(a, b)
    }

    /// The faces inside a loop of edges. `None` if they don't fill it.
    pub fn faces_inside(&self, around: &[usize]) -> Option<Vec<usize>> {
        let edges: Vec<_> = (0..around.len()).map(|i| [around[i], around[(i + 1) % around.len()]]).collect();
        let points = edges.iter().map(|edge| edge.map(|v| self.flat(v)));
        let area = points.fold(0.0, |area, [p, q]| area + (p.x * q.y - q.x * p.y));
        let sign = if area > 0.0 { 1.0 } else { -1.0 };
        let area = area.abs() / 2.0;
        if area < 1e-4 {
            return None;
        }
        let key = |[a, b]: [usize; 2]| [a.min(b), a.max(b)];
        let walls: HashSet<_> = edges.iter().copied().map(key).collect();
        let mut seen = HashSet::new();
        let mut inside = Vec::new();
        for &[a, b] in &edges {
            for f in self.edge_faces([a, b]) {
                let other = self.third(f, a, b);
                if orient(self.flat(a), self.flat(b), self.flat(other)) * sign > 0.0 && seen.insert(f) {
                    inside.push(f);
                }
            }
        }
        let mut found = 0.0;
        let mut open = VecDeque::from(inside.clone());
        while let Some(f) = open.pop_front() {
            let [a, b, c] = self.corners(f).map(flat);
            found += orient(a, b, c).abs() / 2.0;
            if found > area * 1.1 + 0.01 {
                return None;
            }
            for edge in sides(self.face(f)).into_iter().filter(|&edge| !walls.contains(&key(edge))) {
                let new: Vec<_> = self.edge_faces(edge).into_iter().filter(|&g| seen.insert(g)).collect();
                inside.extend(&new);
                open.extend(new);
            }
        }
        (!inside.is_empty() && found > area * 0.9 - 0.01).then_some(inside)
    }

    /// The shortest way between two vertices along open edges, if it isn't much longer than the straight one.
    pub fn open_path(&self, a: usize, b: usize) -> Option<Vec<usize>> {
        let mut known = HashMap::from([(a, (None, 0.0))]);
        let mut frontier = vec![a];
        for _ in 0..12 {
            if frontier.is_empty() || known.contains_key(&b) {
                break;
            }
            let mut next = Vec::new();
            for v in frontier {
                for w in self.faces_of[v].iter().flat_map(|&f| self.face(f)) {
                    if w == v || self.edge_faces([v, w]).len() != 1 {
                        continue;
                    }
                    let length = known[&v].1 + self.vertices[v].distance(self.vertices[w]);
                    if known.get(&w).is_none_or(|&(_, known)| length < known) {
                        known.insert(w, (Some(v), length));
                        next.push(w);
                    }
                }
            }
            frontier = distinct(next);
        }
        let &(_, length) = known.get(&b)?;
        if length > self.vertices[a].distance(self.vertices[b]) * 1.5 + 0.5 {
            return None;
        }
        let mut path = vec![b];
        while let Some(before) = path.last().and_then(|v| known[v].0) {
            path.push(before);
        }
        path.reverse();
        Some(path)
    }

    /// The first open edge ahead of a point, seen from above, at about its height.
    fn ray_open_edge(&self, p: Vector3, direction: Vector2, reach: f32, tolerance: f32) -> Option<Location> {
        let from = flat(p);
        let ray = from + direction * reach - from;
        let mut best = (None, f32::MAX);
        for (f, face) in self.live_faces() {
            for edge in sides(face) {
                let [a, b] = edge.map(|v| self.vertices[v]);
                let along = flat(b) - flat(a);
                let area = orient(Vector2::ZERO, ray, along);
                if area.abs() < 1e-9 {
                    continue;
                }
                let t = orient(Vector2::ZERO, flat(a) - from, along) / area;
                let s = orient(Vector2::ZERO, flat(a) - from, ray) / area;
                let is_hit = (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) && t < best.1;
                if !is_hit || self.edge_faces(edge).len() != 1 {
                    continue;
                }
                let point = a.lerp(b, s);
                if (point.y - p.y).abs() <= tolerance {
                    best = (Some(Location { face: f, edge: Some(edge), point }), t);
                }
            }
        }
        best.0
    }

    /// The open edges ahead of a line that isn't over a floor, from one end to the other, and the face on the first one.
    pub fn open_edge_ahead(
        &mut self,
        ends: [Vector3; 2],
        direction: Vector2,
        reach: f32,
        tolerance: f32,
    ) -> Option<(Vec<usize>, usize)> {
        let is_over = |p: &Vector3| self.locate(flat(*p), p.y, &|y| (y - p.y).abs() <= tolerance, 0.0).is_some();
        if ends.iter().any(is_over) {
            return None;
        }
        let before = self.clone();
        let mut path = || {
            let first = self.ray_open_edge(ends[0], direction, reach, tolerance)?;
            let first = self.insert(first, CORNER_SNAP);
            // Only now, as the first one can have split the edge that this one is on
            let second = self.ray_open_edge(ends[1], direction, reach, tolerance)?;
            let second = self.insert(second, CORNER_SNAP);
            let path = self.open_path(first, second).filter(|path| path.len() >= 2)?;
            let [face] = self.edge_faces([path[0], path[1]])[..] else { return None };
            Some((path, face))
        };
        let path = path();
        if path.is_none() {
            *self = before;
        }
        path
    }

    /// Cuts a polygon into the floor at about its height. Where a side can't be straight, it follows the open edges. If it
    /// fails, the mesh stays as it was, and the error says why, for the notes of an edit.
    pub fn cut(
        &mut self,
        corners: &[Vector3],
        tolerance: f32,
        snap: f32,
        is_first_straight: bool,
        corner_snap: f32,
    ) -> Result<Cut, String> {
        let before = self.clone();
        let cut = self.try_cut(corners, tolerance, snap, is_first_straight, corner_snap);
        if cut.is_err() {
            *self = before;
        }
        cut
    }

    fn try_cut(
        &mut self,
        points: &[Vector3],
        tolerance: f32,
        snap: f32,
        is_first_straight: bool,
        corner_snap: f32,
    ) -> Result<Cut, String> {
        let mut corners = Vec::new();
        for (i, corner) in points.iter().enumerate() {
            let accept = |y: f32| (y - corner.y).abs() <= tolerance;
            let location = self.locate(flat(*corner), corner.y, &accept, snap);
            let location = location.ok_or_else(|| format!("corner {i} not on a floor"))?;
            corners.push(self.insert(location, corner_snap));
        }
        let is_distinct = |vertices: &[usize]| vertices.iter().collect::<BTreeSet<_>>().len() == vertices.len();
        if !is_distinct(&corners) {
            return Err("corners merged".to_owned());
        }
        let mut around = Vec::new();
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let before = self.clone();
            if self.recover(a, b) {
                around.push(a);
                continue;
            }
            *self = before;
            let path = self.open_path(a, b).filter(|_| i > 0 || !is_first_straight);
            let path = path.ok_or_else(|| format!("side {i} not made"))?;
            around.extend(&path[..path.len() - 1]);
        }
        if !is_distinct(&around) {
            return Err("sides cross".to_owned());
        }
        let faces = self.faces_inside(&around).ok_or("inside not closed")?;
        Ok(Cut { corners, around, faces })
    }

    /// Removes the floor behind an edge, seen from the side to keep: as deep as wanted, or all of it if it's a sliver.
    /// Returns whether nothing is left there.
    pub fn clear_behind(&mut self, [a, b]: [usize; 2], keep: Vector2, depth: f32) -> bool {
        let middle = (self.flat(a) + self.flat(b)) / 2.0;
        let behind = |mesh: &Self| {
            let mut faces = mesh.edge_faces([a, b]);
            faces.retain(|&f| (mesh.flat(mesh.third(f, a, b)) - middle).dot(keep) < 0.0);
            faces
        };
        let faces = behind(self);
        if faces.is_empty() {
            return true;
        }
        let back = Vector3::new(-keep.x, 0.0, -keep.y) * depth;
        let [at, bt] = [a, b].map(|v| self.vertices[v]);
        if let Ok(cut) = self.cut(&[at, bt, bt + back, at + back], 0.5, 0.1, false, VERTEX_SNAP) {
            cut.faces.into_iter().for_each(|f| self.remove_face(f));
            return behind(self).is_empty();
        }
        let area = |&f: &usize| {
            let [a, b, c] = self.corners(f).map(flat);
            orient(a, b, c).abs() / 2.0
        };
        if faces.iter().map(area).sum::<f32>() > 0.25 {
            return false;
        }
        faces.into_iter().for_each(|f| self.remove_face(f));
        true
    }
}
