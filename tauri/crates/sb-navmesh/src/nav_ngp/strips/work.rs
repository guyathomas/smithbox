//! Mutable local triangulation. A cut can try several edge recoveries before either committing or restoring a copy.
//! Face numbers remain stable throughout a cut. Packing discards removed faces and unused vertices.

use std::collections::HashMap;

use sb_io::{Error, Result, Vector2, Vector3};
use sb_nav::ngp::{Face, Mesh};

use super::super::{finite, indices, within_limits, MAX_ELEMENTS};

pub(super) const VERTEX_SNAP: f32 = 0.03;
pub(super) const CORNER_SNAP: f32 = 0.10;
const EDGE_SNAP: f32 = 0.01;

#[derive(Clone)]
pub(super) struct Work {
    pub vertices: Vec<Vector3>,
    pub faces: Vec<[usize; 3]>,
    pub flags: Vec<u32>,
    pub live: Vec<bool>,
    pub vertex_faces: Vec<Vec<usize>>,
    runtime_slot: i32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Location {
    pub face: usize,
    pub edge: Option<(usize, usize)>,
    pub point: Vector3,
}

pub(super) fn xz(p: Vector3) -> Vector2 {
    Vector2::new(p.x, p.z)
}
pub(super) fn orient(a: Vector2, b: Vector2, c: Vector2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}
pub(super) fn crosses(a: Vector2, b: Vector2, c: Vector2, d: Vector2) -> bool {
    let different = |x: f32, y: f32| (x > 1e-7 && y < -1e-7) || (x < -1e-7 && y > 1e-7);
    different(orient(a, b, c), orient(a, b, d)) && different(orient(c, d, a), orient(c, d, b))
}
pub(super) fn segment_distance(p: Vector2, a: Vector2, b: Vector2) -> (f32, f32) {
    let ab = b - a;
    let len = ab.length_squared();
    let t = if len < 1e-12 { 0. } else { ((p - a).dot(ab) / len).clamp(0., 1.) };
    (p.distance(a + ab * t), t)
}
pub(super) fn pairs([a, b, c]: [usize; 3]) -> [(usize, usize); 3] {
    [(a, b), (b, c), (c, a)]
}

impl Work {
    pub fn new(mesh: &Mesh) -> Result<Self> {
        if mesh.face_flags.len() != mesh.faces.len() {
            return Err(Error::invalid_data("NGP strip requires one flag per face"));
        }
        let work = Self::for_search(mesh)?;
        if work.faces.len() != mesh.faces.len() {
            return Err(Error::invalid_data("Invalid NGP face in strip input"));
        }
        Ok(work)
    }

    /// Malformed triangles elsewhere on the map cannot supply a landing. Only a complete mesh may be repacked.
    pub fn for_search(mesh: &Mesh) -> Result<Self> {
        if !mesh.vertices.iter().copied().all(finite) {
            return Err(Error::invalid_data("NGP strip requires finite vertices"));
        }
        let mut w = Self {
            vertices: mesh.vertices.clone(),
            vertex_faces: vec![Vec::new(); mesh.vertices.len()],
            runtime_slot: mesh.runtime_slot,
            faces: Vec::new(),
            flags: Vec::new(),
            live: Vec::new(),
        };
        for (i, f) in mesh.faces.iter().enumerate() {
            let v = indices(f).map(|v| v as usize);
            if pairs(v).iter().any(|&(a, b)| a == b || a >= mesh.vertices.len()) {
                continue;
            }
            w.add_face(v, mesh.face_flags.get(i).copied().unwrap_or(super::super::flags::DEFAULT_LEVEL));
        }
        Ok(w)
    }

    pub fn pack(self) -> Option<Mesh> {
        let mut mesh = Mesh { runtime_slot: self.runtime_slot, ..Default::default() };
        let mut index = HashMap::new();
        for f in self.active() {
            let [a, b, c] = self.faces[f].map(|v| {
                *index.entry(v).or_insert_with(|| {
                    let i = mesh.vertices.len();
                    mesh.vertices.push(self.vertices[v]);
                    i
                })
            });
            if mesh.vertices.len() > MAX_ELEMENTS || mesh.faces.len() >= MAX_ELEMENTS {
                return None;
            }
            mesh.faces.push(Face { v1: a as i16, v2: b as i16, v3: c as i16, ..Default::default() });
            mesh.face_flags.push(self.flags[f]);
        }
        within_limits(&mesh).then_some(mesh)
    }

    pub fn active(&self) -> impl Iterator<Item = usize> + '_ {
        self.live.iter().enumerate().filter_map(|(i, &b)| b.then_some(i))
    }

    pub fn add_vertex(&mut self, p: Vector3) -> usize {
        let i = self.vertices.len();
        self.vertices.push(p);
        self.vertex_faces.push(Vec::new());
        i
    }
    pub fn add_face(&mut self, vertices: [usize; 3], flags: u32) -> usize {
        let i = self.faces.len();
        self.faces.push(vertices);
        self.live.push(true);
        self.flags.push(flags);
        for v in vertices {
            self.vertex_faces[v].push(i)
        }
        i
    }
    pub fn set_face(&mut self, f: usize, vertices: [usize; 3]) {
        self.remove_face(f);
        self.live[f] = true;
        self.faces[f] = vertices;
        for v in vertices {
            self.vertex_faces[v].push(f)
        }
    }
    pub fn remove_face(&mut self, f: usize) {
        if self.live[f] {
            for v in self.faces[f] {
                self.vertex_faces[v].retain(|&i| i != f)
            }
            self.live[f] = false;
        }
    }

    pub fn edge_faces(&self, a: usize, b: usize) -> impl Iterator<Item = usize> + '_ {
        self.vertex_faces[a].iter().copied().filter(move |&i| self.faces[i].contains(&b))
    }
    pub fn has_edge(&self, a: usize, b: usize) -> bool {
        self.edge_faces(a, b).next().is_some()
    }
    pub fn third(&self, f: usize, a: usize, b: usize) -> Option<usize> {
        self.faces[f].into_iter().find(|&i| i != a && i != b)
    }
    pub fn directed(&self, f: usize, a: usize, b: usize) -> bool {
        pairs(self.faces[f]).contains(&(a, b))
    }
    pub fn points(&self, f: usize) -> [Vector3; 3] {
        self.faces[f].map(|i| self.vertices[i])
    }
    pub fn is_floor(&self, f: usize) -> bool {
        let [a, b, c] = self.points(f);
        let n = (b - a).cross(c - a);
        let len = n.length();
        len > 1e-6 && n.y.abs() / len > 0.5
    }
    pub fn height(&self, f: usize, p: Vector2) -> Option<f32> {
        let points = self.points(f);
        let [a, b, c] = points.map(xz);
        let d = orient(a, b, c);
        if d.abs() < 1e-9 {
            return None;
        }
        let wa = orient(b, c, p) / d;
        let wb = orient(c, a, p) / d;
        let wc = 1. - wa - wb;
        (wa >= -1e-4 && wb >= -1e-4 && wc >= -1e-4).then(|| wa * points[0].y + wb * points[1].y + wc * points[2].y)
    }

    pub fn locate(&self, p: Vector2, prefer: f32, accept: impl Fn(f32) -> bool, snap: f32) -> Option<Location> {
        let mut score = f32::MAX;
        let mut best = None;
        for f in self.active().filter(|&i| self.is_floor(i)) {
            let Some(y) = self.height(f, p) else { continue };
            if accept(y) && (y - prefer).abs() < score {
                score = (y - prefer).abs();
                best = Some(Location { face: f, edge: None, point: Vector3::new(p.x, y, p.y) });
            }
        }
        if best.is_some() || snap <= 0. {
            return best;
        }
        self.locate_open_edge(p, prefer, accept, snap)
    }

    pub fn locate_open_edge(
        &self,
        p: Vector2,
        prefer: f32,
        accept: impl Fn(f32) -> bool,
        snap: f32,
    ) -> Option<Location> {
        let mut best: Option<Location> = None;
        let mut distance = snap;
        for f in self.active() {
            for (a, b) in pairs(self.faces[f]) {
                if self.edge_faces(a, b).count() != 1 {
                    continue;
                }
                let (d, t) = segment_distance(p, xz(self.vertices[a]), xz(self.vertices[b]));
                let point = self.vertices[a].lerp(self.vertices[b], t);
                if !accept(point.y) {
                    continue;
                }
                if d < distance - 1e-4
                    || ((d - distance).abs() <= 1e-4
                        && best.is_some_and(|l| (point.y - prefer).abs() < (l.point.y - prefer).abs()))
                {
                    distance = d;
                    best = Some(Location { face: f, edge: Some((a, b)), point });
                }
            }
        }
        best
    }

    /// Snap to the nearest existing corner within the wider landing radius first, then try a local split.
    pub fn insert(&mut self, location: Location, snap: f32) -> usize {
        let p = location.point;
        let pt = xz(p);
        if snap > VERTEX_SNAP {
            let mut nearest = None;
            let mut distance = snap;
            for (v, &q) in self.vertices.iter().enumerate() {
                if self.vertex_faces[v].is_empty() || (q.y - p.y).abs() > 0.3 {
                    continue;
                }
                let d = xz(q).distance(pt);
                if d < distance {
                    distance = d;
                    nearest = Some(v)
                }
            }
            if let Some(i) = nearest {
                return i;
            }
        }
        if let Some((a, b)) = location.edge {
            for v in [a, b] {
                if xz(self.vertices[v]).distance(pt) < VERTEX_SNAP {
                    return v;
                }
            }
            return self.split_edge(a, b, p);
        }
        let face = self.faces[location.face];
        for v in face {
            if xz(self.vertices[v]).distance(pt) < VERTEX_SNAP {
                return v;
            }
        }
        for (a, b) in pairs(face) {
            let (d, t) = segment_distance(pt, xz(self.vertices[a]), xz(self.vertices[b]));
            if d < EDGE_SNAP {
                return self.split_edge(a, b, self.vertices[a].lerp(self.vertices[b], t));
            }
        }
        let f = location.face;
        let [a, b, c] = face;
        let x = self.add_vertex(p);
        self.set_face(f, [a, b, x]);
        self.add_face([b, c, x], self.flags[f]);
        self.add_face([c, a, x], self.flags[f]);
        x
    }

    pub fn split_edge(&mut self, a: usize, b: usize, p: Vector3) -> usize {
        let x = self.add_vertex(p);
        for f in self.edge_faces(a, b).collect::<Vec<_>>() {
            let (s, t) = if self.directed(f, a, b) { (a, b) } else { (b, a) };
            let Some(o) = self.third(f, a, b) else { continue };
            self.set_face(f, [s, x, o]);
            self.add_face([x, t, o], self.flags[f]);
        }
        x
    }
}
