//! The initial clearance caches of a Havok navmesh. Only the neighbourhood of the moved edges is refreshed.
//! Distances are measured in X/Z, but a boundary is eligible only if it can be reached across the mesh.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use sb_hkgeom::nav::{ClearanceCache, NavMesh};
use sb_io::{Error, Result, Vector3};

use crate::nav_model::mesh::{edge, edges_of, user_edges_of};
use crate::nav_model::{max, min, NavMeshExt, NO_FACE};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClearanceResult {
    pub caches: usize,
    pub vertices: usize,
    pub edges: usize,
    pub pairs: usize,
    /// The cache had an unexpected layout, so it is unchanged.
    pub skipped: usize,
}

type Segment = (Vector3, Vector3);

/// Refresh all initial caches after moving vertices from `before` to their positions in `mesh`.
pub fn recalculate(
    mesh: &NavMesh,
    caches: &mut [ClearanceCache],
    before: &[Vector3],
    moved: &HashSet<i32>,
) -> Result<ClearanceResult> {
    let mut result = ClearanceResult::default();
    if caches.is_empty() || moved.is_empty() || mesh.faces.is_empty() {
        return Ok(result);
    }
    let geo = Geometry::new(mesh)?;
    let mut changed = Vec::new();
    for &k in &geo.original {
        let e = &mesh.edges[k];
        if !moved.contains(&e.a) && !moved.contains(&e.b) {
            continue;
        }
        let old =
            |v: i32| before.get(v as usize).copied().ok_or_else(|| Error::invalid_data("Missing old vertex position"));
        changed.push((old(e.a)?, old(e.b)?));
        changed.push(geo.segment(k));
    }
    for cache in caches {
        let ceiling = cache.clearance_ceiling;
        if cache.vertex_clearances.len() != mesh.vertices.len()
            || cache.mcp_data.len() != mesh.edges.len()
            || cache.face_offsets.len() != mesh.faces.len()
            || ceiling <= 0.0
            || !ceiling.is_finite()
        {
            result.skipped += 1;
            continue;
        }
        let near = SegmentGrid::new(&changed, ceiling);
        let scale = cache.clearance_real_to_int_multiplier;
        let quantize = |d: f32| if d >= ceiling { 254 } else { ((d * scale) as i32).clamp(0, 254) as u8 };
        for (i, v) in cache.vertex_clearances.iter_mut().enumerate() {
            if geo.user.contains(&(i as i32)) || *v == 255 {
                continue;
            }
            let p = geo.vertices[i];
            if !moved.contains(&(i as i32)) && !near.within(p, p) {
                continue;
            }
            let reach = geo.reach(geo.faces[i].iter().copied(), |a, b| point_segment(p, a, b), ceiling);
            let value = quantize(nearest(&reach, p, ceiling));
            if value != *v {
                *v = value;
                result.vertices += 1;
            }
        }
        let mut changed_edges = HashSet::new();
        let mut changed_faces = BTreeSet::new();
        for &k in &geo.original {
            let e = &mesh.edges[k];
            if e.opposite_face == NO_FACE {
                continue;
            }
            let (a, b) = geo.segment(k);
            if !moved.contains(&e.a) && !moved.contains(&e.b) && !near.within(a, b) {
                continue;
            }
            let starts = std::iter::once(geo.owner[k]).chain(mesh.opposite_face(e.opposite_face));
            let reach = geo.reach(starts, |x, y| segment_segment(a, b, x, y), ceiling);
            let (clearance, interpolant) = maximum_point(&reach, a, b, ceiling, quantize);
            let mcp = &mut cache.mcp_data[k];
            if mcp.clearance != clearance || mcp.interpolant != interpolant {
                if mcp.clearance != clearance {
                    changed_edges.insert(k);
                    changed_faces.insert(geo.owner[k]);
                }
                mcp.clearance = clearance;
                mcp.interpolant = interpolant;
                result.edges += 1;
            }
        }
        for f in changed_faces {
            result.pairs += rewrite_pairs(mesh, cache, f, &changed_edges);
        }
        result.caches += 1;
    }
    Ok(result)
}

fn nearest(segments: &[Segment], point: Vector3, ceiling: f32) -> f32 {
    segments.iter().fold(ceiling, |d, &(a, b)| min(d, point_segment(point, a, b)))
}

/// Sample 254 points, then refine between the neighbours of the best. A capped plateau prefers middle, start, end.
fn maximum_point(segments: &[Segment], a: Vector3, b: Vector3, ceiling: f32, quantize: impl Fn(f32) -> u8) -> (u8, u8) {
    let at = |t| nearest(segments, a.lerp(b, t), ceiling);
    let mut best = -1.0;
    let mut index = 0i32;
    for i in 0..254 {
        let d = at(i as f32 / 253.0);
        if d > best + 1e-6 {
            best = d;
            index = i;
        }
    }
    if quantize(best) == 254 {
        for (t, result) in [(0.5, 127), (0.0, 0), (1.0, 253)] {
            if quantize(at(t)) == 254 {
                return (254, result);
            }
        }
        return (254, index as u8);
    }
    let mut lo = (index - 1).max(0) as f32 / 253.0;
    let mut hi = (index + 1).min(253) as f32 / 253.0;
    for _ in 0..40 {
        let t = (hi - lo) / 3.0;
        let (left, right) = (lo + t, hi - t);
        if at(left) < at(right) {
            lo = left
        } else {
            hi = right
        }
    }
    let middle = (lo + hi) * 0.5;
    let d = at(middle);
    if d > best {
        (quantize(d), (middle * 253.0).round_ties_even().clamp(0.0, 253.0) as u8)
    } else {
        (quantize(best), index as u8)
    }
}

/// A lower triangular matrix over linked edges, original then user, followed by a 0xff terminator.
fn rewrite_pairs(mesh: &NavMesh, cache: &mut ClearanceCache, f: usize, changed: &HashSet<usize>) -> usize {
    let face = &mesh.faces[f];
    let linked: Vec<_> = edges_of(face)
        .chain(user_edges_of(face))
        .map(|k| k as usize)
        .filter(|&k| mesh.edges[k].opposite_face != NO_FACE)
        .collect();
    let count = linked.len() * linked.len().saturating_sub(1) / 2;
    let mut at = cache.face_offsets[f] as usize;
    if cache.edge_pair_clearances.get(at.saturating_add(count)) != Some(&255) {
        return 0;
    }
    let mut written = 0;
    for (j, &second) in linked.iter().enumerate() {
        for &first in &linked[..j] {
            if changed.contains(&first) || changed.contains(&second) {
                let value = cache.mcp_data[first].clearance.min(cache.mcp_data[second].clearance);
                if value != cache.edge_pair_clearances[at] {
                    cache.edge_pair_clearances[at] = value;
                    written += 1;
                }
            }
            at += 1;
        }
    }
    written
}

struct Geometry<'a> {
    mesh: &'a NavMesh,
    vertices: Vec<Vector3>,
    owner: Vec<usize>,
    original: Vec<usize>,
    user: HashSet<i32>,
    faces: Vec<Vec<usize>>,
}

impl<'a> Geometry<'a> {
    fn new(mesh: &'a NavMesh) -> Result<Self> {
        let mut geo = Self {
            mesh,
            vertices: mesh.vertices.iter().map(|v| Vector3::new(v.x, v.y, v.z)).collect(),
            owner: vec![0; mesh.edges.len()],
            original: Vec::new(),
            user: HashSet::new(),
            faces: vec![vec![]; mesh.vertices.len()],
        };
        for (f, face) in mesh.faces.iter().enumerate() {
            for k in edges_of(face) {
                let e = edge(mesh, k)?;
                mesh.vertex(e.a)?;
                mesh.vertex(e.b)?;
                geo.owner[k as usize] = f;
                geo.original.push(k as usize);
                geo.faces[e.a as usize].push(f);
            }
            for k in user_edges_of(face) {
                let e = edge(mesh, k)?;
                geo.user.extend([e.a, e.b]);
            }
        }
        Ok(geo)
    }

    fn segment(&self, k: usize) -> Segment {
        let edge = &self.mesh.edges[k];
        (self.vertices[edge.a as usize], self.vertices[edge.b as usize])
    }

    fn reach(
        &self,
        starts: impl Iterator<Item = usize>,
        distance: impl Fn(Vector3, Vector3) -> f32,
        ceiling: f32,
    ) -> Vec<Segment> {
        let mut seen = HashSet::new();
        let mut queue: VecDeque<_> = starts.filter(|&f| seen.insert(f)).collect();
        let mut found = Vec::new();
        while let Some(f) = queue.pop_front() {
            for k in edges_of(&self.mesh.faces[f]) {
                let edge = &self.mesh.edges[k as usize];
                let (a, b) = self.segment(k as usize);
                if edge.opposite_face == NO_FACE {
                    found.push((a, b));
                    continue;
                }
                // The walking search masks off all section bits. Only its initial faces require local links.
                let next = (edge.opposite_face & 0x3f_ffff) as usize;
                if next >= self.mesh.faces.len() || seen.contains(&next) || distance(a, b) > ceiling {
                    continue;
                }
                seen.insert(next);
                queue.push_back(next);
            }
        }
        found
    }
}

type Cell = (i32, i32);

struct SegmentGrid<'a> {
    segments: &'a [Segment],
    cells: HashMap<Cell, Vec<usize>>,
    oversized: Vec<usize>,
    size: f32,
}

impl<'a> SegmentGrid<'a> {
    fn new(segments: &'a [Segment], size: f32) -> Self {
        let mut grid = Self { segments, cells: HashMap::new(), oversized: Vec::new(), size };
        for (i, &(a, b)) in segments.iter().enumerate() {
            if let Some(cells) = cells(a, b, 0.0, size) {
                for cell in cells {
                    grid.cells.entry(cell).or_default().push(i);
                }
            } else {
                grid.oversized.push(i);
            }
        }
        grid
    }

    fn within(&self, a: Vector3, b: Vector3) -> bool {
        let test = |&(c, d): &Segment| segment_segment(a, b, c, d) <= self.size + 1e-4;
        let Some(cells) = cells(a, b, self.size, self.size) else { return self.segments.iter().any(test) };
        let mut tested = HashSet::new();
        let candidates = cells.flat_map(|cell| self.cells.get(&cell).into_iter().flatten());
        self.oversized.iter().chain(candidates).any(|&i| tested.insert(i) && test(&self.segments[i]))
    }
}

/// Use a linear fallback for pathological coordinates or tiny ceilings, instead of allocating billions of cells.
fn cells(a: Vector3, b: Vector3, pad: f32, size: f32) -> Option<impl Iterator<Item = Cell>> {
    let index = |c: f32| (c / size).floor() as i32;
    let (x0, x1) = (index(min(a.x, b.x) - pad), index(max(a.x, b.x) + pad));
    let (z0, z1) = (index(min(a.z, b.z) - pad), index(max(a.z, b.z) + pad));
    let count = (u64::from(x1.abs_diff(x0)) + 1).saturating_mul(u64::from(z1.abs_diff(z0)) + 1);
    (count <= 4096).then(|| (x0..=x1).flat_map(move |x| (z0..=z1).map(move |z| (x, z))))
}

fn point_segment(p: Vector3, a: Vector3, b: Vector3) -> f32 {
    let (px, pz, x, z) = (p.x - a.x, p.z - a.z, b.x - a.x, b.z - a.z);
    let length = x * x + z * z;
    let t = if length < 1e-12 { 0.0 } else { ((px * x + pz * z) / length).clamp(0.0, 1.0) };
    let (dx, dz) = (px - x * t, pz - z * t);
    (dx * dx + dz * dz).sqrt()
}

fn segment_segment(a: Vector3, b: Vector3, c: Vector3, d: Vector3) -> f32 {
    let cross = |o: Vector3, p: Vector3, q: Vector3| (p.x - o.x) * (q.z - o.z) - (p.z - o.z) * (q.x - o.x);
    if cross(a, b, c) * cross(a, b, d) < 0.0 && cross(c, d, a) * cross(c, d, b) < 0.0 {
        return 0.0;
    }
    min(min(point_segment(a, c, d), point_segment(b, c, d)), min(point_segment(c, a, b), point_segment(d, a, b)))
}
