//! Reducing the detail of a collision mesh while keeping its shape.
//!
//! Edges are collapsed cheapest first, each costed by the squared distance its merged vertex would move from the
//! planes of the faces around it (Garland and Heckbert's quadric error). Flat areas collapse almost entirely, while
//! creases, slopes and steps keep their vertices.
//!
//! The mesh must be welded, as only shared edges connect the triangles. Winding and each triangle's material are kept.
//! Open edges (the seams with neighbouring collision) and borders between materials are held in place, either exactly
//! (locked) or by a heavy penalty for moving off them.

use std::collections::HashMap;

use sb_io::{Result, Vector3};

use crate::{compare, corners, pack};

/// Moving off a border is this many times as costly as moving off a face, when borders aren't locked.
const BORDER_WEIGHT: f64 = 10.0;
/// A collapse that turns a triangle further than this (the cosine between its old and new normals) is refused.
const MIN_NORMAL_DOT: f64 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The share of the triangles to keep, from 0 to 1. Stops early if the error limit is reached.
    pub target_ratio: f32,
    /// How far, in metres, the surface may move from where it was. Collapses past it aren't made.
    pub max_error: f32,
    /// Whether vertices on open edges and material borders never move. Otherwise they may, but at a heavy cost for
    /// leaving the border's line.
    pub lock_borders: bool,
}

/// A simplified mesh, with a material for each triangle.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Simplified {
    /// Those that are still used, in the order of their first use.
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[i32; 3]>,
    pub materials: Vec<u32>,
}

/// Simplifies a mesh. Triangles past the end of the materials have material 0; those with a corner twice are left out.
pub fn simplify(
    vertices: &[Vector3],
    triangles: &[[i32; 3]],
    materials: &[u32],
    settings: &Settings,
) -> Result<Simplified> {
    let mut mesh = Mesh::new(vertices, triangles, materials)?;
    mesh.add_borders(settings.lock_borders);
    let target = (triangles.len() as f32 * settings.target_ratio.clamp(0.0, 1.0)).ceil() as usize;
    mesh.run(target.max(1), f64::from(settings.max_error) * f64::from(settings.max_error));
    Ok(mesh.build())
}

/// The summed squared distances to planes: a symmetric 4x4 matrix, stored as its 10 distinct entries.
#[derive(Clone, Copy, Default)]
struct Quadric {
    a00: f64,
    a01: f64,
    a02: f64,
    a03: f64,
    a11: f64,
    a12: f64,
    a13: f64,
    a22: f64,
    a23: f64,
    a33: f64,
}

impl Quadric {
    /// The plane through a point with the direction of a normal, or None if that is too short to have one.
    fn from_plane(normal: Vector3, point: Vector3, weight: f64) -> Option<Self> {
        if normal.length_squared() < 1e-20 {
            return None;
        }
        let normal = normal.normalize();
        let [a, b, c, d] = [normal.x, normal.y, normal.z, -normal.dot(point)].map(f64::from);
        Some(Self {
            a00: weight * a * a,
            a01: weight * a * b,
            a02: weight * a * c,
            a03: weight * a * d,
            a11: weight * b * b,
            a12: weight * b * c,
            a13: weight * b * d,
            a22: weight * c * c,
            a23: weight * c * d,
            a33: weight * d * d,
        })
    }

    fn sum(self, other: Self) -> Self {
        Self {
            a00: self.a00 + other.a00,
            a01: self.a01 + other.a01,
            a02: self.a02 + other.a02,
            a03: self.a03 + other.a03,
            a11: self.a11 + other.a11,
            a12: self.a12 + other.a12,
            a13: self.a13 + other.a13,
            a22: self.a22 + other.a22,
            a23: self.a23 + other.a23,
            a33: self.a33 + other.a33,
        }
    }

    fn error(&self, position: Vector3) -> f64 {
        let [x, y, z] = [position.x, position.y, position.z].map(f64::from);
        self.a00 * x * x
            + 2.0 * self.a01 * x * y
            + 2.0 * self.a02 * x * z
            + 2.0 * self.a03 * x
            + self.a11 * y * y
            + 2.0 * self.a12 * y * z
            + 2.0 * self.a13 * y
            + self.a22 * z * z
            + 2.0 * self.a23 * z
            + self.a33
    }

    /// The position of least error, if there is one (there isn't on a flat or straight patch).
    fn optimal(&self) -> Option<Vector3> {
        let Self { a00, a01, a02, a03, a11, a12, a13, a22, a23, .. } = *self;
        let det = a00 * (a11 * a22 - a12 * a12) - a01 * (a01 * a22 - a12 * a02) + a02 * (a01 * a12 - a11 * a02);
        // Relative to the matrix's own size, so the test doesn't depend on the mesh's scale or plane count
        let scale = (a00 + a11 + a22).max(1e-12);
        if det.abs() < 1e-9 * scale * scale * scale {
            return None;
        }

        let inv = 1.0 / det;
        let x = -inv * (a03 * (a11 * a22 - a12 * a12) - a13 * (a01 * a22 - a02 * a12) + a23 * (a01 * a12 - a02 * a11));
        let y = -inv * (a00 * (a13 * a22 - a23 * a12) - a01 * (a03 * a22 - a23 * a02) + a02 * (a03 * a12 - a13 * a02));
        let z = -inv * (a00 * (a11 * a23 - a12 * a13) - a01 * (a01 * a23 - a02 * a13) + a03 * (a01 * a12 - a11 * a02));
        let position = [x, y, z].map(|value| value as f32);
        position.iter().all(|value| value.is_finite()).then(|| Vector3::new(position[0], position[1], position[2]))
    }
}

#[derive(Clone)]
struct Vertex {
    position: Vector3,
    quadric: Quadric,
    /// Whether it is on a border that must stay where it is.
    is_locked: bool,
    is_removed: bool,
    /// Goes up with each change, which makes the collapses queued before it stale.
    version: u32,
    triangles: Vec<usize>,
}

struct Triangle {
    corners: [usize; 3],
    material: u32,
    is_deleted: bool,
}

/// An edge whose ends may be merged at a position.
#[derive(Clone, Copy)]
struct Collapse {
    ends: [usize; 2],
    versions: [u32; 2],
    position: Vector3,
}

struct Mesh {
    vertices: Vec<Vertex>,
    triangles: Vec<Triangle>,
    live_triangles: usize,
    queue: Queue,
    neighbours: Neighbours,
}

/// The vertices around a vertex, in the order they are found in.
#[derive(Default)]
struct Neighbours {
    list: Vec<usize>,
    /// For each vertex of the mesh, the last search that found it.
    found_by: Vec<u64>,
    search: u64,
}

impl Mesh {
    fn new(vertices: &[Vector3], triangles: &[[i32; 3]], materials: &[u32]) -> Result<Self> {
        let vertex = |&position: &Vector3| Vertex {
            position,
            quadric: Quadric::default(),
            is_locked: false,
            is_removed: false,
            version: 0,
            triangles: Vec::new(),
        };
        let mut mesh = Self {
            vertices: vertices.iter().map(vertex).collect(),
            triangles: Vec::with_capacity(triangles.len()),
            live_triangles: 0,
            queue: Queue::default(),
            neighbours: Neighbours { found_by: vec![0; vertices.len()], ..Neighbours::default() },
        };
        for (i, &triangle) in triangles.iter().enumerate() {
            // A triangle that is already a line or point is dropped
            if triangle[0] == triangle[1] || triangle[1] == triangle[2] || triangle[2] == triangle[0] {
                continue;
            }
            let corners = corners(triangle, vertices.len())?;
            let material = materials.get(i).copied().unwrap_or(0);

            // Each face's plane, unweighted, so a vertex's error is the summed squared distance to its faces
            let plane = Quadric::from_plane(mesh.normal(corners), mesh.vertices[corners[0]].position, 1.0);
            for corner in corners {
                mesh.vertices[corner].triangles.push(mesh.triangles.len());
                mesh.add_plane(corner, plane);
            }
            mesh.triangles.push(Triangle { corners, material, is_deleted: false });
        }
        mesh.live_triangles = mesh.triangles.len();
        Ok(mesh)
    }

    fn normal(&self, corners: [usize; 3]) -> Vector3 {
        normal(corners.map(|i| self.vertices[i].position))
    }

    fn add_plane(&mut self, vertex: usize, plane: Option<Quadric>) {
        let quadric = &mut self.vertices[vertex].quadric;
        *quadric = plane.map_or(*quadric, |plane| quadric.sum(plane));
    }

    /// Finds the edges with a triangle on one side only (open edges) or with different materials on each side, and
    /// locks their vertices or adds the planes that hold them to the border's line.
    fn add_borders(&mut self, lock: bool) {
        /// An edge, the first triangle it was seen on, and how many share it.
        struct Edge {
            ends: [usize; 2],
            triangle: usize,
            count: usize,
            is_material_border: bool,
        }
        let mut edges: Vec<Edge> = Vec::new();
        let mut places = HashMap::new();
        for (t, triangle) in self.triangles.iter().enumerate() {
            for [a, b] in edges_of(triangle.corners) {
                let ends = [a.min(b), a.max(b)];
                let place = *places.entry(ends).or_insert(edges.len());
                if let Some(edge) = edges.get_mut(place) {
                    edge.count += 1;
                    edge.is_material_border |= self.triangles[edge.triangle].material != triangle.material;
                } else {
                    edges.push(Edge { ends, triangle: t, count: 1, is_material_border: false });
                }
            }
        }

        // An edge shared by more than two triangles is a seam of another kind, held in the same way
        for edge in edges.iter().filter(|edge| edge.count != 2 || edge.is_material_border) {
            if lock {
                edge.ends.iter().for_each(|&end| self.vertices[end].is_locked = true);
                continue;
            }
            // A plane through the edge, upright to its face: moving along the edge is free, moving off it is not
            let [a, b] = edge.ends.map(|end| self.vertices[end].position);
            let normal = (b - a).cross(self.normal(self.triangles[edge.triangle].corners));
            let plane = Quadric::from_plane(normal, a, BORDER_WEIGHT);
            edge.ends.iter().for_each(|&end| self.add_plane(end, plane));
        }
    }

    /// Collapses edges until there are no more triangles than the target, or none can be at the cost allowed.
    fn run(&mut self, target: usize, max_cost: f64) {
        if self.live_triangles <= target {
            return;
        }
        for t in 0..self.triangles.len() {
            for [a, b] in edges_of(self.triangles[t].corners) {
                // Each edge once (an open edge's only triangle may have it either way round, so it is pushed then)
                if a < b || self.triangles_of_edge(a, b) == 1 {
                    self.push_edge(a, b);
                }
            }
        }

        while self.live_triangles > target {
            let Some((cost, Collapse { ends: [a, b], versions, position })) = self.queue.pop() else { break };
            // Everything left costs more than allowed
            if cost > max_cost {
                break;
            }
            // Stale: an end has been collapsed or moved since this was costed
            let (from, into) = (&self.vertices[b], &self.vertices[a]);
            if into.is_removed || from.is_removed || versions != [into.version, from.version] {
                continue;
            }
            if self.can_collapse(a, b, position) {
                self.collapse(a, b, position);
            }
        }
    }

    fn triangles_of_edge(&self, a: usize, b: usize) -> usize {
        self.vertices[a].triangles.iter().filter(|&&t| self.triangles[t].is_live_at(b)).count()
    }

    /// Costs the collapse of an edge and queues it, if its ends may be merged.
    fn push_edge(&mut self, a: usize, b: usize) {
        let ends = [&self.vertices[a], &self.vertices[b]];
        if a == b || ends.iter().any(|end| end.is_removed) || ends.iter().all(|end| end.is_locked) {
            return;
        }

        let quadric = ends[0].quadric.sum(ends[1].quadric);
        let versions = ends.map(|end| end.version);
        let costed = |position| (quadric.error(position), position);
        let [pa, pb] = ends.map(|end| end.position);
        let (cost, position) = if ends[0].is_locked {
            costed(pa)
        } else if ends[1].is_locked {
            costed(pb)
        } else {
            // The best point, unless it lies far from the edge (a near-flat quadric can put it anywhere), else the
            // better of the ends and the middle
            let middle = (pa + pb) * 0.5;
            let reach = pa.distance(pb).max(1e-4) * 2.0;
            match quadric.optimal() {
                Some(optimal) if optimal.distance(middle) <= reach => costed(optimal),
                _ => {
                    let cheaper =
                        |best: (f64, Vector3), other: (f64, Vector3)| if other.0 < best.0 { other } else { best };
                    cheaper(cheaper(costed(middle), costed(pa)), costed(pb))
                }
            }
        };
        let cost = if cost < 0.0 { 0.0 } else { cost };
        self.queue.push(cost, Collapse { ends: [a, b], versions, position });
    }

    fn find_neighbours(&mut self, vertex: usize) {
        let Neighbours { list, found_by, search } = &mut self.neighbours;
        list.clear();
        *search += 1;
        for &t in &self.vertices[vertex].triangles {
            let triangle = &self.triangles[t];
            if triangle.is_deleted {
                continue;
            }
            for v in triangle.corners {
                if v != vertex && found_by[v] != *search {
                    found_by[v] = *search;
                    list.push(v);
                }
            }
        }
    }

    /// Whether merging a and b at the position keeps the mesh sound: the edge still exists, no fold or pinch is made
    /// (the ends share only the vertices across the edge's own triangles), and no triangle around them flips or is
    /// crushed flat.
    fn can_collapse(&mut self, a: usize, b: usize, position: Vector3) -> bool {
        let edge_triangles = self.triangles_of_edge(a, b);
        // The edge went away with an earlier collapse
        if edge_triangles == 0 {
            return false;
        }

        // The link condition: a shared neighbour that isn't the third corner of one of the edge's own triangles would
        // be pinched into a non-manifold fan
        self.find_neighbours(a);
        let neighbours_of_a = std::mem::take(&mut self.neighbours.list);
        self.find_neighbours(b);
        let Neighbours { found_by, search, .. } = &self.neighbours;
        let shared = neighbours_of_a.iter().filter(|&&v| found_by[v] == *search).count();
        shared == edge_triangles && !self.flips(a, b, position) && !self.flips(b, a, position)
    }

    /// Whether moving the vertex to the position flips or crushes a triangle of it that survives.
    fn flips(&self, vertex: usize, other: usize, position: Vector3) -> bool {
        self.vertices[vertex].triangles.iter().map(|&t| &self.triangles[t]).any(|triangle| {
            if triangle.is_deleted || triangle.corners.contains(&other) {
                return false;
            }
            let before = self.normal(triangle.corners);
            let moved = |i: usize| if i == vertex { position } else { self.vertices[i].position };
            let after = normal(triangle.corners.map(moved));
            let (before_length, after_length) = (before.length(), after.length());
            after_length < 1e-10
                || before_length < 1e-10
                || f64::from(before.dot(after)) < MIN_NORMAL_DOT * f64::from(before_length) * f64::from(after_length)
        })
    }

    /// Merges b into a at the position: the edge's triangles go, b's others turn to a.
    fn collapse(&mut self, a: usize, b: usize, position: Vector3) {
        let from = &mut self.vertices[b];
        from.is_removed = true;
        let (quadric, is_locked, moved) = (from.quadric, from.is_locked, std::mem::take(&mut from.triangles));
        let into = &mut self.vertices[a];
        for t in moved {
            let triangle = &mut self.triangles[t];
            if triangle.is_live_at(a) {
                triangle.is_deleted = true;
                self.live_triangles -= 1;
            } else if !triangle.is_deleted {
                triangle.corners = triangle.corners.map(|corner| if corner == b { a } else { corner });
                into.triangles.push(t);
            }
        }
        into.triangles.retain(|&t| !self.triangles[t].is_deleted);
        into.position = position;
        into.quadric = into.quadric.sum(quadric);
        into.is_locked |= is_locked;
        into.version += 1;

        // Every edge of a is costed again, as its place and quadric have changed
        self.find_neighbours(a);
        for i in 0..self.neighbours.list.len() {
            self.push_edge(a, self.neighbours.list[i]);
        }
    }

    /// The surviving triangles, with only the vertices they use.
    fn build(self) -> Simplified {
        let live = self.triangles.iter().filter(|triangle| !triangle.is_deleted);
        let position = |vertex: usize| self.vertices[vertex].position;
        let (vertices, triangles) = pack(live.clone().map(|triangle| triangle.corners), self.vertices.len(), position);
        Simplified { vertices, triangles, materials: live.map(|triangle| triangle.material).collect() }
    }
}

impl Triangle {
    /// Whether it still exists and has the vertex as a corner.
    fn is_live_at(&self, vertex: usize) -> bool {
        !self.is_deleted && self.corners.contains(&vertex)
    }
}

/// The normal of a triangle, as long as twice its area.
fn normal([a, b, c]: [Vector3; 3]) -> Vector3 {
    (b - a).cross(c - a)
}

fn edges_of([a, b, c]: [usize; 3]) -> [[usize; 2]; 3] {
    [[a, b], [b, c], [c, a]]
}

/// .NET's `PriorityQueue`: a heap with four children to a node, cheapest first. Which of several entries of the same
/// cost comes first depends on where they are in the heap, so it has to work just as .NET's does.
#[derive(Default)]
struct Queue(Vec<(f64, Collapse)>);

impl Queue {
    const CHILDREN: usize = 4;

    fn push(&mut self, cost: f64, collapse: Collapse) {
        let mut i = self.0.len();
        self.0.push((cost, collapse));
        while i > 0 {
            let parent = (i - 1) / Self::CHILDREN;
            if compare(cost, self.0[parent].0).is_ge() {
                break;
            }
            self.0.swap(i, parent);
            i = parent;
        }
    }

    fn pop(&mut self) -> Option<(f64, Collapse)> {
        if self.0.is_empty() {
            return None;
        }
        // The last entry takes the first one's place, and sinks to where it belongs
        let first = self.0.swap_remove(0);
        let mut i = 0;
        loop {
            let children = i * Self::CHILDREN + 1..(i * Self::CHILDREN + 1 + Self::CHILDREN).min(self.0.len());
            // The first of the cheapest
            let Some(child) = children.min_by(|&a, &b| compare(self.0[a].0, self.0[b].0)) else { break };
            if compare(self.0[i].0, self.0[child].0).is_le() {
                break;
            }
            self.0.swap(i, child);
            i = child;
        }
        Some(first)
    }
}
