//! Works out the clearances of a navmesh again where vertices moved: how large a character may be to pass.
//!
//! As the game's files have them:
//!
//! - A clearance is the distance on X and Z to the nearest border, an edge without an opposite face, up to the ceiling of the
//!   cache. It is kept in steps, 254 at most. Only borders that can be walked to count: the way there crosses edges within the
//!   ceiling, so that a floor above doesn't count.
//! - The entry of an edge is the largest clearance along it, and where that is, from 0 at the start to 253 at the end.
//! - The block of a face has the smaller clearance of every two of its linked edges.
//!
//! What is further from every moved edge than the ceiling keeps the game's values, and so do user edges.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use sb_hkgeom::nav::{ClearanceCache, NavMesh};
use sb_io::{Result, Vector3};

use super::user_edges::{linked_edges, triangle};
use crate::nav_model::mesh::{edge, edges_of, user_edges_of};
use crate::nav_model::{max, min, NavMeshExt, NO_FACE};

/// How many entries were written anew.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClearanceResult {
    pub caches: usize,
    pub vertices: usize,
    pub edges: usize,
    pub pairs: usize,
    /// Caches that don't fit the mesh, which stay as they were
    pub skipped: usize,
}

/// How many points along an edge are tried first.
const SAMPLES: i32 = 254;

type Segment = [Vector3; 2];

/// Corrects the caches of a mesh whose vertices moved. `before` is the mesh as it was, with the same faces.
pub fn recalculate(
    mesh: &NavMesh,
    caches: &mut [ClearanceCache],
    before: &NavMesh,
    moved: &HashSet<i32>,
) -> Result<ClearanceResult> {
    let mut result = ClearanceResult::default();
    if caches.is_empty() || moved.is_empty() || mesh.faces.is_empty() {
        return Ok(result);
    }
    let geometry = Geometry::new(mesh)?;
    let mut changed = Vec::new();
    for &(k, _) in &geometry.edges {
        let edge = &mesh.edges[k];
        if moved.contains(&edge.a) || moved.contains(&edge.b) {
            changed.push([before.vertex(edge.a)?, before.vertex(edge.b)?]);
            changed.push(geometry.segment(k));
        }
    }
    for cache in caches {
        let fits = cache.vertex_clearances.len() == mesh.vertices.len()
            && cache.mcp_data.len() == mesh.edges.len()
            && cache.face_offsets.len() == mesh.faces.len()
            && cache.clearance_ceiling > 0.0;
        if fits {
            geometry.recalculate(cache, &changed, moved, &mut result)?;
            result.caches += 1;
        } else {
            result.skipped += 1;
        }
    }
    Ok(result)
}

/// The largest clearance along an edge, and where it is.
fn maximum_point(reach: &[Segment], [a, b]: Segment, ceiling: f32, quantize: impl Fn(f32) -> u8) -> (u8, u8) {
    let at = |t: f32| nearest(reach, a.lerp(b, t), ceiling);
    let part = |i: i32| i as f32 / (SAMPLES - 1) as f32;
    let interpolant = |t: f32| ((t * 253.0).round_ties_even() as i32).clamp(0, 253) as u8;
    let (mut best, mut best_at) = (-1.0, 0);
    for i in 0..SAMPLES {
        let distance = at(part(i));
        if distance > best + 1e-6 {
            (best, best_at) = (distance, i);
        }
    }
    if quantize(best) >= 254 {
        // Where the game puts it: the middle, the start or the end, if it is as high there
        let common = [(0.5, 127), (0.0, 0), (1.0, 253)].into_iter().find(|&(t, _)| quantize(at(t)) >= 254);
        return (254, common.map_or_else(|| interpolant(part(best_at)), |(_, interpolant)| interpolant));
    }

    let (mut low, mut high) = (part((best_at - 1).max(0)), part((best_at + 1).min(SAMPLES - 1)));
    for _ in 0..40 {
        let (first, second) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if at(first) < at(second) {
            low = first;
        } else {
            high = second;
        }
    }
    let middle = (low + high) / 2.0;
    let distance = at(middle);
    let (best, t) = if distance > best { (distance, middle) } else { (best, part(best_at)) };
    (quantize(best), interpolant(t))
}

fn nearest(segments: &[Segment], point: Vector3, ceiling: f32) -> f32 {
    segments.iter().fold(ceiling, |best, &segment| min(best, point_segment(point, segment)))
}

/// A mesh with what is asked of it over and over.
struct Geometry<'a> {
    mesh: &'a NavMesh,
    vertices: Vec<Vector3>,
    /// Each edge that isn't a user edge, with its face
    edges: Vec<(usize, usize)>,
    user_vertices: HashSet<i32>,
    faces_of_vertex: HashMap<i32, Vec<usize>>,
}

impl<'a> Geometry<'a> {
    /// Fails if a face or an edge leads out of the mesh.
    fn new(mesh: &'a NavMesh) -> Result<Self> {
        let mut geometry = Self {
            mesh,
            vertices: mesh.vertices.iter().map(|vertex| vertex.xyz()).collect(),
            edges: Vec::new(),
            user_vertices: HashSet::new(),
            faces_of_vertex: HashMap::new(),
        };
        for (f, face) in mesh.faces.iter().enumerate() {
            for k in edges_of(face) {
                let edge = edge(mesh, k)?;
                mesh.vertex(edge.a)?;
                mesh.vertex(edge.b)?;
                geometry.edges.push((k as usize, f));
                geometry.faces_of_vertex.entry(edge.a).or_default().push(f);
            }
            for k in user_edges_of(face) {
                let edge = edge(mesh, k)?;
                geometry.user_vertices.extend([edge.a, edge.b]);
            }
        }
        Ok(geometry)
    }

    fn segment(&self, edge: usize) -> Segment {
        let edge = &self.mesh.edges[edge];
        [edge.a, edge.b].map(|vertex| self.vertices[vertex as usize])
    }

    /// The borders of the faces that can be reached from some, over edges within the ceiling.
    fn reach(&self, start: &[usize], distance_to: impl Fn(Segment) -> f32, ceiling: f32) -> Vec<Segment> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut queue: VecDeque<_> = start.iter().copied().filter(|&face| seen.insert(face)).collect();
        while let Some(face) = queue.pop_front() {
            for k in edges_of(&self.mesh.faces[face]) {
                let segment = self.segment(k as usize);
                let opposite = self.mesh.edges[k as usize].opposite_face;
                if opposite == NO_FACE {
                    found.push(segment);
                    continue;
                }
                let other = (opposite & 0x3F_FFFF) as usize;
                // A distance that isn't a number counts as near, as in C#
                let is_far = distance_to(segment) > ceiling;
                if other < self.mesh.faces.len() && !is_far && seen.insert(other) {
                    queue.push_back(other);
                }
            }
        }
        found
    }

    fn recalculate(
        &self,
        cache: &mut ClearanceCache,
        changed: &[Segment],
        moved: &HashSet<i32>,
        result: &mut ClearanceResult,
    ) -> Result<()> {
        let ceiling = cache.clearance_ceiling;
        let to_int = cache.clearance_real_to_int_multiplier;
        let near = SegmentGrid::new(changed, ceiling);
        let quantize =
            |distance: f32| if distance >= ceiling { 254 } else { ((distance * to_int) as i32).clamp(0, 254) as u8 };

        for (v, &point) in self.vertices.iter().enumerate() {
            let index = v as i32;
            if self.user_vertices.contains(&index)
                || cache.vertex_clearances[v] == 0xFF
                || !(moved.contains(&index) || near.is_within([point; 2], ceiling))
            {
                continue;
            }
            let start = self.faces_of_vertex.get(&index).map_or(&[][..], Vec::as_slice);
            let reach = self.reach(start, |segment| point_segment(point, segment), ceiling);
            let value = quantize(nearest(&reach, point, ceiling));
            if cache.vertex_clearances[v] != value {
                cache.vertex_clearances[v] = value;
                result.vertices += 1;
            }
        }

        let mut changed_edges = HashSet::new();
        let mut changed_faces = BTreeSet::new();
        for &(k, face) in &self.edges {
            let edge = &self.mesh.edges[k];
            let segment = self.segment(k);
            if edge.opposite_face == NO_FACE
                || !(moved.contains(&edge.a) || moved.contains(&edge.b) || near.is_within(segment, ceiling))
            {
                continue;
            }
            let start = Vec::from_iter([Some(face), self.mesh.opposite_face(edge.opposite_face)].into_iter().flatten());
            let reach = self.reach(&start, |other| segment_segment(segment, other), ceiling);
            let (clearance, interpolant) = maximum_point(&reach, segment, ceiling, quantize);
            let mcp = &mut cache.mcp_data[k];
            if mcp.clearance != clearance {
                changed_edges.insert(k as i32);
                changed_faces.insert(face);
            }
            if (mcp.clearance, mcp.interpolant) != (clearance, interpolant) {
                (mcp.clearance, mcp.interpolant) = (clearance, interpolant);
                result.edges += 1;
            }
        }
        for face in changed_faces {
            result.pairs += rewrite_pairs(self.mesh, cache, face, &changed_edges)?;
        }
        Ok(())
    }
}

/// Writes the pairs of a face that have a changed edge.
fn rewrite_pairs(mesh: &NavMesh, cache: &mut ClearanceCache, face: usize, changed: &HashSet<i32>) -> Result<usize> {
    let linked = linked_edges(mesh, face)?;
    let start = cache.face_offsets[face] as usize;
    let count = triangle(linked.len());
    if cache.edge_pair_clearances.get(start.saturating_add(count)) != Some(&0xFF) {
        return Ok(0);
    }
    let mut written = 0;
    let pairs = (1..linked.len()).flat_map(|j| (0..j).map(move |i| (i, j)));
    for ((i, j), pair) in pairs.zip(&mut cache.edge_pair_clearances[start..start + count]) {
        let edges = [linked[i], linked[j]];
        if edges.iter().any(|edge| changed.contains(edge)) {
            let [a, b] = edges.map(|edge| cache.mcp_data[edge as usize].clearance);
            written += usize::from(*pair != a.min(b));
            *pair = a.min(b);
        }
    }
    Ok(written)
}

/// Finds out quickly whether one of some lines is near.
struct SegmentGrid<'a> {
    segments: &'a [Segment],
    cells: HashMap<(i32, i32), Vec<usize>>,
    size: f32,
}

impl<'a> SegmentGrid<'a> {
    fn new(segments: &'a [Segment], size: f32) -> Self {
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for (i, &segment) in segments.iter().enumerate() {
            for cell in cells_of(segment, 0.0, size) {
                cells.entry(cell).or_default().push(i);
            }
        }
        Self { segments, cells, size }
    }

    fn is_within(&self, segment: Segment, distance: f32) -> bool {
        let near = cells_of(segment, distance, self.size).filter_map(|cell| self.cells.get(&cell)).flatten();
        let near: BTreeSet<_> = near.copied().collect();
        near.into_iter().any(|i| segment_segment(segment, self.segments[i]) <= distance + 1e-4)
    }
}

fn cells_of([a, b]: Segment, pad: f32, size: f32) -> impl Iterator<Item = (i32, i32)> {
    let cells =
        |a: f32, b: f32| (((min(a, b) - pad) / size).floor() as i32)..=(((max(a, b) + pad) / size).floor() as i32);
    let (x, z) = (cells(a.x, b.x), cells(a.z, b.z));
    x.flat_map(move |x| z.clone().map(move |z| (x, z)))
}

/// The distance of a point to a line, seen from above.
fn point_segment(point: Vector3, [a, b]: Segment) -> f32 {
    let (px, pz, x, z) = (point.x - a.x, point.z - a.z, b.x - a.x, b.z - a.z);
    let length = x * x + z * z;
    let t = if length < 1e-12 { 0.0 } else { ((px * x + pz * z) / length).clamp(0.0, 1.0) };
    let (dx, dz) = (px - x * t, pz - z * t);
    (dx * dx + dz * dz).sqrt()
}

/// The distance of two lines, seen from above.
fn segment_segment([a, b]: Segment, [c, d]: Segment) -> f32 {
    let cross = |o: Vector3, p: Vector3, q: Vector3| (p.x - o.x) * (q.z - o.z) - (p.z - o.z) * (q.x - o.x);
    if cross(a, b, c) * cross(a, b, d) < 0.0 && cross(c, d, a) * cross(c, d, b) < 0.0 {
        return 0.0;
    }
    min(
        min(point_segment(a, [c, d]), point_segment(b, [c, d])),
        min(point_segment(c, [a, b]), point_segment(d, [a, b])),
    )
}
